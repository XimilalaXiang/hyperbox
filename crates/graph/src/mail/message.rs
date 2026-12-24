//! A Graph message without its body as a [`RemoteSummary`]: Graph gives the header fields as
//! JSON, and this makes an RFC 5322 header section from them, so the engine parses it like
//! any message.
//!
//! The delta page asks for named fields only. The section holds From, Sender, Reply-To, To,
//! Cc, Bcc, Subject, Date and Message-ID from them; `conversationId` is the provider thread.
//! The engine runs the automated-mail rule on these headers only (a body download does not
//! run it again), so the fields the rule reads (`hyperbox_mime::automated_header`: List-Id,
//! Auto-Submitted, …) and In-Reply-To and References come from `internetMessageHeaders`, as
//! Gmail's metadata headers give them. Graph gives that list only on `$select` and not on
//! sent items. ASSUMPTION (for the real-account probe): `messages/delta` accepts and gives
//! it, as Microsoft says delta takes `$select` "as in any GET request". When Graph refuses it,
//! the sync goes on without it (`sync.rs`).
//!
//! Every value is untrusted. Control characters become spaces, so a value cannot add a header
//! or start the body; a text that is not ASCII is an RFC 2047 encoded word; an address with a
//! character that would end it (`<`, `>`, `,`, `;`, space, …) is left out, so it cannot add a
//! second address.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hyperbox_core::contract::model::Flags;
use hyperbox_core::contract::source::RemoteSummary;
use jiff::Timestamp;
use serde::Deserialize;

/// The fields a delta page asks for.
pub(crate) const SELECT: &str = "id,parentFolderId,conversationId,internetMessageId,subject,\
from,sender,replyTo,toRecipients,ccRecipients,bccRecipients,sentDateTime,receivedDateTime,\
isRead,isDraft,flag,bodyPreview";
/// The header list, asked for with [`SELECT`] unless Graph refused it.
pub(crate) const HEADERS: &str = "internetMessageHeaders";

/// The most characters of a snippet, as `hyperbox-mime` makes them.
const SNIPPET_CHARS: usize = 200;
/// The most fields copied from `internetMessageHeaders`, and the most bytes of each value
/// (RFC 5322's line limit).
const MAX_COPIED: usize = 32;
const MAX_VALUE: usize = 998;

/// One message of a delta page, as Graph sends it. Every field but `id` can be missing or
/// `null` (see [`Message::is_whole`]).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Message {
    pub id: String,
    #[serde(default)]
    pub parent_folder_id: Option<String>,
    #[serde(default)]
    conversation_id: Option<String>,
    #[serde(default)]
    internet_message_id: Option<String>,
    #[serde(default)]
    subject: Option<String>,
    #[serde(default)]
    from: Option<Recipient>,
    #[serde(default)]
    sender: Option<Recipient>,
    #[serde(default)]
    reply_to: Option<Vec<Recipient>>,
    #[serde(default)]
    to_recipients: Option<Vec<Recipient>>,
    #[serde(default)]
    cc_recipients: Option<Vec<Recipient>>,
    #[serde(default)]
    bcc_recipients: Option<Vec<Recipient>>,
    #[serde(default)]
    sent_date_time: Option<String>,
    #[serde(default)]
    received_date_time: Option<String>,
    #[serde(default)]
    is_read: Option<bool>,
    #[serde(default)]
    is_draft: Option<bool>,
    #[serde(default)]
    flag: Option<Flag>,
    #[serde(default)]
    body_preview: Option<String>,
    #[serde(default)]
    internet_message_headers: Option<Vec<Header>>,
}

#[derive(Debug, Deserialize)]
struct Header {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    value: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Recipient {
    #[serde(default)]
    email_address: Option<EmailAddress>,
}

#[derive(Debug, Deserialize)]
struct EmailAddress {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    address: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Flag {
    #[serde(default)]
    flag_status: Option<String>,
}

impl Message {
    /// Whether the entry holds the whole message, and not only what changed. Every message has
    /// a value in these fields, also a draft with no sender or subject.
    pub(crate) fn is_whole(&self) -> bool {
        self.parent_folder_id.is_some()
            && self.conversation_id.is_some()
            && self.received_date_time.is_some()
            && self.is_read.is_some()
            && self.is_draft.is_some()
            && self.flag.is_some()
            && self.to_recipients.is_some()
            && self.body_preview.is_some()
    }

    /// The server's received time in Unix seconds.
    pub(crate) fn received(&self) -> Option<i64> {
        time(self.received_date_time.as_deref())
    }

    pub(crate) fn flags(&self) -> Flags {
        Flags {
            seen: self.is_read.unwrap_or(false),
            starred: self
                .flag
                .as_ref()
                .and_then(|f| f.flag_status.as_deref())
                .is_some_and(|s| s.eq_ignore_ascii_case("flagged")),
            answered: false,
            draft: self.is_draft.unwrap_or(false),
        }
    }

    pub(crate) fn summary(self, arrived: bool) -> RemoteSummary {
        RemoteSummary {
            arrived,
            provider_thread: self.conversation_id.clone().filter(|c| !c.is_empty()),
            folders: self.parent_folder_id.clone().into_iter().collect(),
            flags: self.flags(),
            received: self.received(),
            headers: self.header_section(),
            snippet: snippet(self.body_preview.as_deref().unwrap_or_default()),
            // Graph v1.0 names no size without an extended property; 0 is "not known".
            size: 0,
            remote_id: self.id,
        }
    }

    fn header_section(&self) -> Vec<u8> {
        let mut out = String::new();
        let mut line = |name: &str, value: String| {
            if !value.is_empty() {
                out.push_str(name);
                out.push_str(": ");
                out.push_str(&value);
                out.push_str("\r\n");
            }
        };
        let from = self.from.as_ref().or(self.sender.as_ref());
        line("From", addresses(from.into_iter()));
        if let (Some(from), Some(sender)) = (&self.from, &self.sender)
            && address_of(from) != address_of(sender)
        {
            line("Sender", addresses(std::iter::once(sender)));
        }
        line("Reply-To", list(&self.reply_to));
        line("To", list(&self.to_recipients));
        line("Cc", list(&self.cc_recipients));
        line("Bcc", list(&self.bcc_recipients));
        line("Subject", text(self.subject.as_deref().unwrap_or_default()));
        let date = time(self.sent_date_time.as_deref()).or(self.received());
        if let Some(seconds) = date.and_then(|s| Timestamp::from_second(s).ok()) {
            let printer = jiff::fmt::rfc2822::DateTimePrinter::new();
            line(
                "Date",
                printer.timestamp_to_string(&seconds).unwrap_or_default(),
            );
        }
        line(
            "Message-ID",
            message_id(self.internet_message_id.as_deref().unwrap_or_default()),
        );
        for (name, value) in self.copied() {
            line(name, value);
        }
        out.push_str("\r\n");
        out.into_bytes()
    }

    /// The fields of `internetMessageHeaders` that the JSON fields do not give and the engine
    /// reads, at most [`MAX_COPIED`].
    fn copied(&self) -> impl Iterator<Item = (&str, String)> {
        self.internet_message_headers
            .iter()
            .flatten()
            .filter_map(|h| Some((h.name.as_deref()?.trim(), h.value.as_deref()?)))
            .filter(|(name, _)| copied_name(name))
            .take(MAX_COPIED)
            .map(|(name, value)| {
                if name.eq_ignore_ascii_case("References") {
                    (name, references(value))
                } else {
                    (name, header_value(value))
                }
            })
    }
}

/// A field name the engine reads that the JSON fields do not give; only letters, digits and
/// `-`, so it cannot end the field or the section.
fn copied_name(name: &str) -> bool {
    let token = !name.is_empty()
        && name.len() <= 64
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    token
        && (hyperbox_mime::automated_header(name)
            || name.eq_ignore_ascii_case("In-Reply-To")
            || name.eq_ignore_ascii_case("References"))
}

/// One line: control characters to spaces, at most [`MAX_VALUE`] bytes, cut between
/// characters. Text that is not ASCII stays UTF-8 (RFC 6532), so a `List-Post` address keeps
/// its form.
fn header_value(value: &str) -> String {
    let value = clean(value);
    let value = value.trim();
    let mut end = value.len().min(MAX_VALUE);
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    value[..end].trim_end().to_owned()
}

/// `References` as whole message ids, at most [`MAX_VALUE`] bytes: the oldest ids go first, so
/// the newest stay.
fn references(value: &str) -> String {
    let value = clean(value);
    let mut kept = Vec::new();
    let mut len = 0;
    for id in value.split_whitespace().rev() {
        len += id.len() + usize::from(!kept.is_empty());
        if len > MAX_VALUE {
            break;
        }
        kept.push(id);
    }
    kept.reverse();
    kept.join(" ")
}

fn time(value: Option<&str>) -> Option<i64> {
    value?.parse::<Timestamp>().ok().map(|t| t.as_second())
}

fn address_of(recipient: &Recipient) -> Option<&str> {
    recipient.email_address.as_ref()?.address.as_deref()
}

fn list(recipients: &Option<Vec<Recipient>>) -> String {
    addresses(recipients.iter().flatten())
}

/// `Name <address>, …`; a recipient without a safe address is left out.
fn addresses<'a>(recipients: impl Iterator<Item = &'a Recipient>) -> String {
    let mut out = Vec::new();
    for recipient in recipients {
        let Some(email) = &recipient.email_address else {
            continue;
        };
        let Some(address) = email.address.as_deref().map(str::trim).filter(|a| safe(a)) else {
            continue;
        };
        let name = clean(email.name.as_deref().unwrap_or_default());
        let name = name.trim();
        if name.is_empty() || name == address {
            out.push(format!("<{address}>"));
        } else if name.is_ascii() {
            let quoted = name.replace('\\', "\\\\").replace('"', "\\\"");
            out.push(format!("\"{quoted}\" <{address}>"));
        } else {
            out.push(format!("{} <{address}>", encoded(name)));
        }
    }
    out.join(", ")
}

/// An address that stays one address in a header: `local@domain`, nothing that ends it.
fn safe(address: &str) -> bool {
    let Some((local, domain)) = address.rsplit_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && address.len() <= 320
        && address.chars().all(|c| {
            !c.is_control() && !c.is_whitespace() && !"<>()[],;:\\\"".contains(c) && c != '\u{7f}'
        })
}

/// `<id>`, or nothing when the id would not stay one token.
pub(super) fn message_id(id: &str) -> String {
    let id = id.trim();
    let inner = id
        .strip_prefix('<')
        .and_then(|i| i.strip_suffix('>'))
        .unwrap_or(id);
    let ok = !inner.is_empty()
        && inner.len() <= 998
        && inner
            .chars()
            .all(|c| c.is_ascii_graphic() && c != '<' && c != '>');
    if ok {
        format!("<{inner}>")
    } else {
        String::new()
    }
}

/// A text value: ASCII as it is, else encoded words.
fn text(value: &str) -> String {
    let value = clean(value);
    let value = value.trim();
    if value.is_ascii() {
        value.to_owned()
    } else {
        encoded(value)
    }
}

/// Control characters (line breaks, NUL, DEL, …) to spaces.
fn clean(value: &str) -> String {
    value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// RFC 2047 `=?UTF-8?B?…?=` words of at most 75 characters, split between characters.
fn encoded(value: &str) -> String {
    // 45 bytes of UTF-8 are 60 characters of base64; with `=?UTF-8?B?` and `?=` that is 72.
    const CHUNK: usize = 45;
    let mut words = Vec::new();
    let mut start = 0;
    let mut end = 0;
    for (i, c) in value.char_indices() {
        if i + c.len_utf8() - start > CHUNK {
            words.push(&value[start..end]);
            start = i;
        }
        end = i + c.len_utf8();
    }
    if start < value.len() {
        words.push(&value[start..]);
    }
    words
        .iter()
        .map(|w| format!("=?UTF-8?B?{}?=", STANDARD.encode(w)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Graph's preview as one line of plain text, at most [`SNIPPET_CHARS`].
fn snippet(preview: &str) -> String {
    let mut out = String::new();
    for word in preview.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    match out.char_indices().nth(SNIPPET_CHARS) {
        Some((end, _)) => out[..end].to_owned(),
        None => out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn message(value: serde_json::Value) -> Message {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn a_message_gives_its_header_section_flags_and_thread() {
        let m = message(json!({
            "id": "AAMk1",
            "parentFolderId": "inbox-id",
            "conversationId": "conv-1",
            "internetMessageId": "<a1@example.com>",
            "subject": "Plan for Friday",
            "from": { "emailAddress": { "name": "Sam Lee", "address": "sam@example.com" } },
            "toRecipients": [
                { "emailAddress": { "name": "Lina", "address": "lina@example.com" } },
                { "emailAddress": { "address": "omar@example.com" } }
            ],
            "sentDateTime": "2026-11-20T09:00:00Z",
            "receivedDateTime": "2026-11-20T09:00:05Z",
            "isRead": true,
            "isDraft": false,
            "flag": { "flagStatus": "flagged" },
            "bodyPreview": "Hi all,\r\n  see   you"
        }));
        let s = m.summary(false);
        let headers = String::from_utf8(s.headers).unwrap();
        assert_eq!(
            headers,
            "From: \"Sam Lee\" <sam@example.com>\r\n\
             To: \"Lina\" <lina@example.com>, <omar@example.com>\r\n\
             Subject: Plan for Friday\r\n\
             Date: Fri, 20 Nov 2026 09:00:00 -0000\r\n\
             Message-ID: <a1@example.com>\r\n\r\n"
        );
        assert_eq!(s.remote_id, "AAMk1");
        assert_eq!(s.folders, ["inbox-id"]);
        assert_eq!(s.provider_thread.as_deref(), Some("conv-1"));
        assert_eq!(s.received, Some(1_795_165_205));
        assert!(s.flags.seen && s.flags.starred && !s.flags.draft);
        assert_eq!(s.snippet, "Hi all, see you");
    }

    #[test]
    fn a_value_cannot_add_a_header_or_an_address() {
        let m = message(json!({
            "id": "x",
            "subject": "Hi\r\nBcc: evil@example.com\r\n\r\nbody",
            "from": { "emailAddress": {
                "name": "Sam\"\r\nX-Evil: 1",
                "address": "sam@example.com"
            } },
            "toRecipients": [
                { "emailAddress": { "address": "a@example.com>, evil@example.com" } },
                { "emailAddress": { "address": "b@example.com\r\nX-Evil: 2" } },
                { "emailAddress": { "address": "no-at-sign" } },
                { "emailAddress": null },
                {}
            ],
            "internetMessageId": "<a@b>\r\nX-Evil: 3"
        }));
        let headers = String::from_utf8(m.summary(false).headers).unwrap();
        let lines: Vec<&str> = headers.split("\r\n").collect();
        assert_eq!(
            lines,
            [
                "From: \"Sam\\\"  X-Evil: 1\" <sam@example.com>",
                "Subject: Hi  Bcc: evil@example.com    body",
                "",
                ""
            ],
            "{headers}"
        );
    }

    #[test]
    fn text_that_is_not_ascii_is_encoded_in_short_words() {
        let subject = "Grüße aus München — ".repeat(5);
        let m = message(json!({
            "id": "x",
            "subject": subject,
            "from": { "emailAddress": { "name": "Zoë", "address": "zoe@example.com" } }
        }));
        let headers = String::from_utf8(m.summary(false).headers).unwrap();
        assert!(headers.starts_with("From: =?UTF-8?B?Wm/Dqw==?= <zoe@example.com>\r\n"));
        let subject_line = headers.lines().find(|l| l.starts_with("Subject:")).unwrap();
        let mut decoded = String::new();
        for word in subject_line["Subject: ".len()..].split(' ') {
            assert!(word.len() <= 75, "{word}");
            let b64 = word
                .strip_prefix("=?UTF-8?B?")
                .unwrap()
                .strip_suffix("?=")
                .unwrap();
            decoded.push_str(&String::from_utf8(STANDARD.decode(b64).unwrap()).unwrap());
        }
        assert_eq!(decoded, subject.trim());
        assert!(headers.is_ascii());
    }

    fn automated(m: Message) -> bool {
        let headers = m.summary(false).headers;
        let (meta, _) = hyperbox_mime::parse(
            &headers,
            hyperbox_core::contract::model::AccountId(1),
            "x",
            None,
        )
        .unwrap();
        meta.automated
    }

    fn with_headers(from: &str, headers: serde_json::Value) -> Message {
        message(json!({
            "id": "x",
            "subject": "News",
            "from": { "emailAddress": { "name": "Team", "address": from } },
            "internetMessageHeaders": headers
        }))
    }

    /// The engine's automated-mail rule sees the list and bulk headers, as with Gmail's
    /// metadata headers; a person's mail and a person's post to a list stay personal.
    #[test]
    fn the_automated_rule_reads_the_copied_headers() {
        let list = json!([
            { "name": "Received", "value": "from a by b" },
            { "name": "List-Id", "value": "<news.example.com>" },
            { "name": "List-Unsubscribe", "value": "<mailto:leave@example.com>" }
        ]);
        assert!(automated(with_headers("news@example.com", list)));
        let bulk = json!([{ "name": "Feedback-ID", "value": "1:2:3" }]);
        assert!(automated(with_headers("shop@example.com", bulk)));
        let auto = json!([{ "name": "auto-submitted", "value": "auto-generated" }]);
        assert!(automated(with_headers("sam@example.com", auto)));
        let person = json!([
            { "name": "Received", "value": "from a by b" },
            { "name": "X-Mailer", "value": "Outlook" }
        ]);
        assert!(!automated(with_headers("sam@example.com", person)));
        let post = json!([
            { "name": "List-Id", "value": "<team.example.com>" },
            { "name": "List-Post", "value": "<mailto:team@example.com>" }
        ]);
        assert!(!automated(with_headers("lina@example.com", post)));
        assert!(!automated(with_headers("lina@example.com", json!(null))));
    }

    #[test]
    fn only_the_fields_the_engine_reads_are_copied() {
        let m = with_headers(
            "news@example.com",
            json!([
                { "name": "Received", "value": "from a by b" },
                { "name": "Subject", "value": "Another subject" },
                { "name": "From", "value": "evil@example.com" },
                { "name": "In-Reply-To", "value": "<p@example.com>" },
                { "name": "References", "value": "<o@example.com> <p@example.com>" },
                { "name": "Precedence", "value": "bulk" },
                { "value": "no name" },
                { "name": "List-Id" },
                {}
            ]),
        );
        let headers = String::from_utf8(m.summary(false).headers).unwrap();
        assert_eq!(
            headers,
            "From: \"Team\" <news@example.com>\r\n\
             Subject: News\r\n\
             In-Reply-To: <p@example.com>\r\n\
             References: <o@example.com> <p@example.com>\r\n\
             Precedence: bulk\r\n\r\n"
        );
    }

    #[test]
    fn a_copied_field_cannot_add_a_header_and_is_bounded() {
        // `X-Mailgun-` names pass the rule's prefix: only the name check refuses these.
        let mut list = vec![
            json!({ "name": "X-Mailgun-Sid: 1\r\nBcc", "value": "evil@example.com" }),
            json!({ "name": "X-Mailgun-Sid\nBcc", "value": "evil@example.com" }),
            json!({ "name": "List-Id\r\nBcc", "value": "x" }),
            json!({ "name": "List-Id: x\r\nBcc", "value": "x" }),
            json!({ "name": "List-Id", "value": "<a>\r\nBcc: evil@example.com\r\n\r\nbody" }),
            json!({ "name": "List-Unsubscribe", "value": format!("<{}>", "é".repeat(800)) }),
        ];
        list.extend((0..100).map(|n| json!({ "name": "X-Mailgun-Sid", "value": n.to_string() })));
        let headers = with_headers("news@example.com", json!(list))
            .summary(false)
            .headers;
        let text = String::from_utf8(headers).unwrap();
        let lines: Vec<&str> = text.split("\r\n").collect();
        assert_eq!(lines[2], "List-Id: <a>  Bcc: evil@example.com    body");
        assert!(lines[3].starts_with("List-Unsubscribe: <éé"));
        assert!(lines[3].len() <= "List-Unsubscribe: ".len() + MAX_VALUE);
        assert_eq!(lines.len(), 2 + MAX_COPIED + 2, "{text}");
        assert!(text.ends_with("\r\n\r\n"));
        assert!(!text.contains("\nBcc"));
    }

    /// A long `References` keeps whole message ids, the newest; the oldest go first.
    #[test]
    fn references_are_cut_at_whole_ids_newest_kept() {
        let ids: Vec<String> = (0..60)
            .map(|n| format!("<message-{n:02}.thread@mail.example.com>"))
            .collect();
        let m = with_headers(
            "lina@example.com",
            json!([{ "name": "References", "value": ids.join("\r\n ") }]),
        );
        let headers = String::from_utf8(m.summary(false).headers).unwrap();
        let line = headers
            .lines()
            .find_map(|l| l.strip_prefix("References: "))
            .unwrap();
        assert!(line.len() <= MAX_VALUE);
        let kept: Vec<&str> = line.split_whitespace().collect();
        assert!(kept.len() > 20, "{line}");
        assert_eq!(kept, ids[ids.len() - kept.len()..], "{line}");
    }

    #[test]
    fn missing_fields_give_an_empty_section() {
        let s = message(json!({ "id": "x", "from": null, "toRecipients": null })).summary(true);
        assert_eq!(s.headers, b"\r\n");
        assert!(s.arrived);
        assert!(s.folders.is_empty() && s.provider_thread.is_none());
        assert_eq!(s.received, None);
    }
}
