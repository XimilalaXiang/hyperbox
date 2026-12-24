//! `apply` and `attachment`: finding a Message by its `remote_id` and changing it.
//!
//! A `remote_id` names its mailbox (`"<mailbox>/<uidvalidity>:<uid>"`, module `cursor`), so
//! each action opens that mailbox and checks its UIDVALIDITY.

use std::collections::HashSet;

use crate::gmail;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use hyperbox_core::contract::model::{FlagChanges, FolderRole};
use hyperbox_core::contract::source::{Action, Applied, Change};
use hyperbox_core::contract::{Error, Result};
use imap_proto::{BodyStructure, ContentEncoding};

use crate::cursor::{parse_remote_id, remote_id_of};
use crate::session::{Budget, Session, says_nonexistent};
use crate::sync::copies_in;
use crate::uidset::UidSet;
use hyperbox_mime::headers;

/// Does the action and says what became of the Message's `remote_id` (see [`move_message`]).
/// A flag change and a Gmail label change keep the id.
pub(crate) async fn apply(session: &mut Session, action: &Action) -> Result<Applied> {
    match action {
        Action::SetFlags { remote_id, changes } => set_flags(session, remote_id, changes)
            .await
            .map(|()| Applied::Unchanged),
        Action::Move {
            remote_id,
            add,
            remove,
        } => match gmail::id(remote_id) {
            Some(id) if session.gmail() => gmail::move_labels(session, id, add, remove)
                .await
                .map(|()| Applied::Unchanged),
            _ => already_moved(move_message(session, remote_id, add, remove).await),
        },
        Action::Trash { remote_id } => {
            let folders = session.list().await?;
            let trash = folders
                .iter()
                .find(|f| f.role == Some(FolderRole::Trash))
                .ok_or_else(|| Error::Rejected("the account has no trash folder".into()))?;
            if session.gmail()
                && let Some(id) = gmail::id(remote_id)
            {
                return gmail::move_labels(
                    session,
                    id,
                    std::slice::from_ref(&trash.remote_id),
                    &[],
                )
                .await
                .map(|()| Applied::Unchanged);
            }
            // Every real mailbox loses its copy. Removing from a virtual mailbox can delete
            // the Message for good on some servers.
            let remove: Vec<String> = folders
                .iter()
                .filter(|f| f.remote_id != trash.remote_id && !is_virtual(f.role))
                .map(|f| f.remote_id.clone())
                .collect();
            let add = [trash.remote_id.clone()];
            already_moved(move_message(session, remote_id, &add, &remove).await)
        }
    }
}

/// A move or trash of a mailbox UID that is gone (its mailbox, or its UIDVALIDITY): the
/// Message may have moved already, by this app before a restart or by another client. Its id
/// now is unknown, so the engine holds the Message with its Message-ID header and finds it
/// again in the next sync. The error would drop the move and the actions after it.
fn already_moved(result: Result<Applied>) -> Result<Applied> {
    match result {
        Err(Error::NotFound(_)) => Ok(Applied::Unknown),
        result => result,
    }
}

/// Re-read a legacy action's target even when it predates the sync window. The canonical
/// UID owns the flags. Reuse the normal exact Message-ID copy search to confirm membership.
pub(crate) async fn recheck(session: &mut Session, ids: &[String]) -> Result<Vec<Change>> {
    let mailboxes = session.list().await?;
    let mut changes = Vec::new();
    for remote in ids {
        if session.gmail()
            && let Some(id) = gmail::id(remote)
        {
            changes.extend(gmail::recheck(session, id).await?);
            continue;
        }
        let (home, uid) = match open(session, remote, false).await {
            Ok(location) => location,
            // A lost canonical UID may still have copies. Let account sync resolve it.
            Err(Error::NotFound(_)) => continue,
            Err(error) => return Err(error),
        };
        let answer = session
            .uid_fetch(
                &uid.to_string(),
                "(UID FLAGS BODY.PEEK[HEADER.FIELDS (MESSAGE-ID)])",
                None,
                Budget::Listing,
            )
            .await?;
        let Some(message) = answer.messages.iter().find(|message| message.uid == uid) else {
            continue;
        };
        if let Some(flags) = message.flags {
            changes.push(Change::Flags {
                remote_id: remote.clone(),
                flags,
            });
        }
        let mut paths = vec![home.clone()];
        let mut complete = true;
        if let Some(header) = message
            .header
            .as_deref()
            .and_then(headers::message_id)
            .filter(|id| id.bytes().all(|b| (0x20..0x7f).contains(&b)))
        {
            for folder in mailboxes.iter().filter(|f| f.remote_id != home) {
                match copies_in(session, &folder.remote_id, &[&header]).await? {
                    Some(copies) if !copies.is_empty() => paths.push(folder.remote_id.clone()),
                    Some(_) => {}
                    None => {
                        complete = false;
                        break;
                    }
                }
            }
        } else {
            complete = false;
        }
        if complete {
            changes.push(Change::Folders {
                remote_id: remote.clone(),
                folders: paths,
            });
        }
    }
    Ok(changes)
}

/// STORE only the flags that changed, so a change made elsewhere stays.
async fn set_flags(session: &mut Session, remote_id: &str, changes: &FlagChanges) -> Result<()> {
    let mut add = Vec::new();
    let mut remove = Vec::new();
    for (change, flag) in [
        (changes.seen, "\\Seen"),
        (changes.starred, "\\Flagged"),
        (changes.answered, "\\Answered"),
    ] {
        match change {
            Some(true) => add.push(flag),
            Some(false) => remove.push(flag),
            None => {}
        }
    }
    if add.is_empty() && remove.is_empty() {
        return Ok(());
    }
    let (_, uid) = open(session, remote_id, true).await?;
    let set = UidSet::from_iter([uid]);
    if !add.is_empty() {
        session.uid_store(&set, "+FLAGS.SILENT", &add).await?;
    }
    if !remove.is_empty() {
        session.uid_store(&set, "-FLAGS.SILENT", &remove).await?;
    }
    Ok(())
}

/// Puts the Message in the `add` mailboxes and takes its copies out of the `remove` ones. A
/// copy that leaves a mailbox moves to a new one when it can (UID MOVE), so the server keeps
/// one copy; other new mailboxes get a UID COPY of the Message's own copy.
///
/// The source never picks a destination and never deletes a Message: a move that would leave
/// the Message in no mailbox is `Rejected` before any change.
///
/// Says what became of the Message's `remote_id`: `Unchanged` when its own copy stays;
/// `Renamed` when its own copy moved to the one new mailbox, the server gave its UID (COPYUID,
/// UIDPLUS) and no other copy is left. `Unknown` when the source cannot tell which copy names
/// the Message now: no COPYUID, more than one new mailbox, or another copy left.
async fn move_message(
    session: &mut Session,
    remote_id: &str,
    add: &[String],
    remove: &[String],
) -> Result<Applied> {
    let (home, uid) = open(session, remote_id, true).await?;
    let targets = unique(add.iter().filter(|p| **p != home && !remove.contains(p)));
    let leaving = unique(remove.iter().filter(|p| !add.contains(p)));
    if targets.is_empty() && leaving.is_empty() {
        return Ok(Applied::Unchanged);
    }

    let message_id = message_id_of(session, uid).await?;
    let mut copies: Vec<(String, u32)> = Vec::new();
    if leaving.contains(&&home) {
        copies.push((home.clone(), uid));
    }
    if let Some(id) = &message_id {
        for path in leaving.iter().filter(|p| ***p != home) {
            let found = copies_in(session, path, &[id.as_str()])
                .await?
                .unwrap_or_default();
            copies.extend(found.into_iter().map(|c| ((*path).clone(), c.uid)));
        }
    }

    // The Message must stay somewhere: in a new mailbox, in its own mailbox, or in a copy
    // outside the mailboxes it leaves (virtual mailboxes do not count).
    let stays = !targets.is_empty()
        || !leaving.contains(&&home)
        || match &message_id {
            Some(id) => copy_outside(session, id, &leaving, None, false).await?,
            None => false,
        };
    if !stays {
        return Err(Error::Rejected(
            "the move has no destination: the message would be in no mailbox".into(),
        ));
    }

    let moves = copies.len().min(targets.len());
    let deletes = copies.len() - moves;
    // A plain EXPUNGE also removes other messages marked \Deleted in the mailbox, so a copy
    // leaves a mailbox only by MOVE or by UID EXPUNGE (UIDPLUS). Check before any change.
    let uidplus = session.has("UIDPLUS");
    if (deletes > 0 && !uidplus) || (moves > 0 && !uidplus && !session.has("MOVE")) {
        return Err(Error::Rejected(
            "the server cannot take one message out of a mailbox (no MOVE or UIDPLUS)".into(),
        ));
    }
    let one = |uid: u32| UidSet::from_iter([uid]);
    // Extra mailboxes first, from the Message's own copy, while it is still there.
    if targets.len() > moves {
        session.select(&home).await?;
        for target in &targets[moves..] {
            session.uid_copy(&one(uid), target).await?;
        }
    }
    let mut moved_home = None;
    for ((path, copy), target) in copies.iter().zip(&targets[..moves]) {
        session.select(path).await?;
        let moved = session.uid_move(&one(*copy), target).await?;
        if *path == home && *copy == uid {
            moved_home = moved.map(|(uidvalidity, new)| (*target, uidvalidity, new));
        }
    }
    for (path, copy) in &copies[moves..] {
        session.select(path).await?;
        session.delete(&one(*copy)).await?;
    }

    if !leaving.contains(&&home) {
        return Ok(Applied::Unchanged);
    }
    // The new remote_id, by the rule of the sync: the old copy is gone, and the moved copy
    // names the Message when no other copy is left (else the first other copy would). With
    // more than one new mailbox, or no COPYUID, the source cannot tell.
    let Some((target, uidvalidity, new)) = moved_home.filter(|_| targets.len() == 1) else {
        return Ok(Applied::Unknown);
    };
    if let Some(id) = &message_id
        && copy_outside(session, id, &leaving, Some((target, new)), true).await?
    {
        return Ok(Applied::Unknown);
    }
    Ok(Applied::Renamed(remote_id_of(target, uidvalidity, new)))
}

/// The items in their first order, without repeats.
fn unique<'a>(items: impl Iterator<Item = &'a String>) -> Vec<&'a String> {
    let mut seen = HashSet::new();
    items.filter(|item| seen.insert(*item)).collect()
}

/// The Message-ID of a message in the selected mailbox.
async fn message_id_of(session: &mut Session, uid: u32) -> Result<Option<String>> {
    let answer = session
        .uid_fetch(
            &uid.to_string(),
            "(UID BODY.PEEK[HEADER.FIELDS (MESSAGE-ID)])",
            None,
            Budget::Listing,
        )
        .await?;
    Ok(answer
        .messages
        .first()
        .and_then(|m| m.header.as_deref())
        .and_then(headers::message_id))
}

/// A copy of the Message in a mailbox that it does not leave, other than `skip`. Virtual
/// mailboxes count only with `virtual_too`.
async fn copy_outside(
    session: &mut Session,
    id: &str,
    leaving: &[&String],
    skip: Option<(&String, u32)>,
    virtual_too: bool,
) -> Result<bool> {
    for folder in session.list().await? {
        if leaving.contains(&&folder.remote_id) || (!virtual_too && is_virtual(folder.role)) {
            continue;
        }
        let copies = copies_in(session, &folder.remote_id, &[id])
            .await?
            .unwrap_or_default();
        let other = |c: &crate::sync::Copy| skip != Some((&folder.remote_id, c.uid));
        if copies.iter().any(other) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Virtual mailboxes only show mail that is somewhere else.
fn is_virtual(role: Option<FolderRole>) -> bool {
    matches!(
        role,
        Some(FolderRole::All | FolderRole::Starred | FolderRole::Important)
    )
}
/// Read one complete message without marking it as seen.
pub(crate) async fn body(session: &mut Session, remote_id: &str) -> Result<Vec<u8>> {
    let (_, uid) = open(session, remote_id, false).await?;
    session
        .uid_fetch(&uid.to_string(), "(UID BODY.PEEK[])", None, Budget::Bodies)
        .await?
        .messages
        .into_iter()
        .find(|f| f.uid == uid)
        .and_then(|f| f.body)
        .ok_or_else(|| Error::NotFound("the message is gone".into()))
}

/// The bytes of one body part, decoded from its transfer encoding.
pub(crate) async fn attachment(
    session: &mut Session,
    remote_id: &str,
    part: &str,
) -> Result<Vec<u8>> {
    let not_found = || Error::NotFound(format!("the message has no part {part}"));
    let path: Vec<u32> = part
        .split('.')
        .map(|n| n.parse().ok().filter(|&n| n > 0))
        .collect::<Option<_>>()
        .ok_or_else(not_found)?;
    let (_, uid) = open(session, remote_id, false).await?;
    let items = format!("(UID BODYSTRUCTURE BODY.PEEK[{part}])");
    let answer = session
        .uid_fetch(&uid.to_string(), &items, None, Budget::Bodies)
        .await?;
    let fetched = answer.messages.into_iter().next().ok_or_else(not_found)?;
    let structure = fetched.structure.as_ref().ok_or_else(not_found)?;
    let encoding =
        encoding(find_part(structure, &path).ok_or_else(not_found)?).ok_or_else(not_found)?;
    let data = fetched.part.ok_or_else(not_found)?;
    decode(encoding, data).map_err(|e| Error::Parse(format!("part {part}: {e}")))
}

/// The part at an IMAP section path (RFC 3501 6.4.5): in a multipart, `n` is the nth child; a
/// single part is its own part 1; numbers after a `message/rfc822` part go into its message.
fn find_part<'a>(body: &'a BodyStructure<'a>, path: &[u32]) -> Option<&'a BodyStructure<'a>> {
    let (&n, rest) = path.split_first()?;
    let child = match body {
        BodyStructure::Multipart { bodies, .. } => bodies.get(usize::try_from(n - 1).ok()?)?,
        _ if n == 1 => body,
        _ => return None,
    };
    if rest.is_empty() {
        return Some(child);
    }
    match child {
        BodyStructure::Message { body, .. } => find_part(body, rest),
        BodyStructure::Multipart { .. } => find_part(child, rest),
        _ => None,
    }
}

fn encoding<'a>(part: &'a BodyStructure<'a>) -> Option<&'a ContentEncoding<'a>> {
    match part {
        BodyStructure::Basic { other, .. }
        | BodyStructure::Text { other, .. }
        | BodyStructure::Message { other, .. } => Some(&other.transfer_encoding),
        BodyStructure::Multipart { .. } => None,
    }
}

fn decode(encoding: &ContentEncoding<'_>, data: Vec<u8>) -> std::result::Result<Vec<u8>, String> {
    match encoding {
        ContentEncoding::Base64 => {
            let clean: Vec<u8> = data
                .into_iter()
                .filter(|b| !b.is_ascii_whitespace())
                .collect();
            BASE64.decode(clean).map_err(|e| e.to_string())
        }
        ContentEncoding::QuotedPrintable => Ok(quoted_printable(&data)),
        _ => Ok(data),
    }
}

/// RFC 2045 6.7: `=XX` is a byte, `=` at a line end joins lines. Bad escapes stay as they are.
fn quoted_printable(data: &[u8]) -> Vec<u8> {
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        if data[i] == b'=' {
            match (data.get(i + 1), data.get(i + 2)) {
                (Some(b'\r'), Some(b'\n')) => {
                    i += 3;
                    continue;
                }
                (Some(b'\n'), _) => {
                    i += 2;
                    continue;
                }
                (Some(&a), Some(&b)) => {
                    if let (Some(a), Some(b)) = (hex(a), hex(b)) {
                        out.push(a << 4 | b);
                        i += 3;
                        continue;
                    }
                }
                _ => {}
            }
        }
        out.push(data[i]);
        i += 1;
    }
    out
}

/// Opens the mailbox that `remote_id` names (SELECT to change it, else EXAMINE). Returns its
/// path and the UID. A gone mailbox or a changed UIDVALIDITY is `NotFound`.
async fn open(session: &mut Session, remote_id: &str, write: bool) -> Result<(String, u32)> {
    let not_found = || Error::NotFound("no mailbox holds the message".into());
    if session.gmail()
        && let Some(id) = gmail::id(remote_id)
    {
        return gmail::locate(session, id, write)
            .await?
            .ok_or_else(not_found);
    }
    let (path, uidvalidity, uid) = parse_remote_id(remote_id).ok_or_else(not_found)?;
    let opened = if write {
        session.select(path).await
    } else {
        session.examine(path).await
    };
    // An answer too large is the server's fault.
    let mailbox = match opened {
        Err(Error::Rejected(refused)) if session.usable() => {
            return Err(if write && !is_gone(session, path, &refused).await? {
                Error::Server {
                    message: refused,
                    retry_after: None,
                }
            } else {
                not_found()
            });
        }
        other => other?,
    };
    if mailbox.uidvalidity != uidvalidity {
        return Err(not_found());
    }
    Ok((path.to_owned(), uid))
}

/// Whether the mailbox that the server did not open is gone. Only NONEXISTENT (RFC 5530) or a
/// LIST without the mailbox says so: a server with a passing problem refuses it too, and its
/// messages are still there.
async fn is_gone(session: &mut Session, path: &str, refused: &str) -> Result<bool> {
    if says_nonexistent(refused) {
        return Ok(true);
    }
    let listed = session.list().await?;
    Ok(!listed.is_empty() && listed.iter().all(|f| f.remote_id != path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_garbage_parts() {
        for input in crate::fuzz::inputs(b"=\r\n09AFaz+/ \t", 5000) {
            let _ = quoted_printable(&input);
            let _ = decode(&ContentEncoding::Base64, input);
        }
    }

    #[test]
    fn decodes_quoted_printable() {
        assert_eq!(
            quoted_printable(b"caf=C3=A9 =\r\nau lait=3D"),
            "café au lait=".as_bytes()
        );
        assert_eq!(quoted_printable(b"a=zz=\nb="), b"a=zzb=");
    }

    #[test]
    fn decodes_base64_with_line_breaks() {
        let data = b"aGVs\r\nbG8=\r\n".to_vec();
        assert_eq!(decode(&ContentEncoding::Base64, data).unwrap(), b"hello");
    }
}
