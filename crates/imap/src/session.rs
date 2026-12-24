//! One IMAP connection: framing, tags, literals, sign-in and the few commands the source uses.
//! Responses are parsed with `imap-proto`.
//!
//! Errors: a tagged NO or BAD is [`Error::Rejected`], or [`Error::Server`] when the server says
//! it is busy (`UNAVAILABLE`, `INUSE`, `LIMIT`, `SERVERBUG`); a NO to the sign-in is
//! [`Error::Auth`]; a greeting BYE is [`Error::Server`]; a lost connection is [`Error::Offline`].
//! `[THROTTLED]` (a tagged NO, an untagged BYE or the greeting) is [`Error::Server`] with a
//! `retry_after`, and holds every connection of the account (module `limits`).
//!
//! Every command passes the account's limits first, and every answer line counts its bytes.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Instant;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use hyperbox_core::contract::model::Flags;
use hyperbox_core::contract::source::{DeltaKind, MailCapabilities, PushKind};
use hyperbox_core::contract::{Error, Result};
use hyperbox_net::Lane;
use imap_proto::rfc4315::UidSetMember;
use imap_proto::{
    AttributeValue, BodyStructure, Capability, MailboxDatum, NameAttribute, Outcome, Response,
    ResponseCode, SectionPath, Status, StatusAttribute,
};
use rustls::ClientConfig;

use crate::limits::{Limits, THROTTLE_SECS};
use crate::net::Conn;
use crate::settings::{Secret, Security, Server, bearer_failure, plain};
use crate::uidset::UidSet;

/// How many bytes the client reads for one command, its untagged answers included. A server
/// that sends more (a stream of unsolicited lines, a huge literal) gets a [`Error::Server`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Budget {
    /// Commands with short answers: sign-in, SELECT, STORE, MOVE, APPEND…
    Small = 1 << 20,
    /// LIST, SEARCH, and FETCH of flags, dates, sizes and headers.
    Listing = 128 << 20,
    /// FETCH of whole messages and body parts.
    Bodies = 512 << 20,
}

/// A command line built from atoms and strings. Strings that cannot be quoted go as literals.
pub(crate) struct Command {
    /// The command name, for error messages. Arguments are never shown: they can hold secrets.
    name: &'static str,
    parts: Vec<Part>,
    budget: Budget,
    /// A NO to this command is a refused sign-in.
    sign_in: bool,
}

enum Part {
    Text(String),
    Literal(Vec<u8>),
}

impl Command {
    pub(crate) fn new(name: &'static str) -> Self {
        Self {
            name,
            parts: vec![Part::Text(name.to_owned())],
            budget: Budget::Small,
            sign_in: false,
        }
    }

    /// `UID SEARCH`; add the criteria, then run it with [`Session::uid_search`].
    pub(crate) fn search() -> Self {
        Self::new("UID SEARCH").budget(Budget::Listing)
    }

    pub(crate) fn budget(mut self, budget: Budget) -> Self {
        self.budget = budget;
        self
    }

    /// Adds IMAP syntax as it is: a sequence set, a parenthesized list, a keyword.
    pub(crate) fn raw(mut self, text: impl AsRef<str>) -> Self {
        self.text(" ").text(text.as_ref());
        self
    }

    /// Adds a string: quoted when it is plain 7-bit text, else a literal.
    pub(crate) fn string(mut self, value: &str) -> Self {
        let quotable = value
            .bytes()
            .all(|b| (0x01..0x80).contains(&b) && b != b'\r' && b != b'\n');
        if !quotable {
            return self.literal(value.as_bytes());
        }
        let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
        self.text(" \"").text(&escaped).text("\"");
        self
    }

    /// Adds bytes as a literal (`{n}`, then the bytes after the server's go-ahead).
    pub(crate) fn literal(mut self, bytes: &[u8]) -> Self {
        self.text(&format!(" {{{}}}\r\n", bytes.len()));
        self.parts.push(Part::Literal(bytes.to_vec()));
        self
    }

    fn text(&mut self, text: &str) -> &mut Self {
        match self.parts.last_mut() {
            Some(Part::Text(t)) => t.push_str(text),
            _ => self.parts.push(Part::Text(text.to_owned())),
        }
        self
    }
}

/// What EXAMINE or SELECT says about a mailbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Mailbox {
    pub(crate) uidvalidity: u32,
    pub(crate) uidnext: u32,
    pub(crate) exists: u32,
    /// `None` when the server or this mailbox has no CONDSTORE (`NOMODSEQ`).
    pub(crate) highest_modseq: Option<u64>,
}

/// A mailbox in the LIST answer.
#[derive(Debug, Clone)]
pub(crate) struct Listed {
    pub(crate) path: String,
    pub(crate) delimiter: Option<String>,
    pub(crate) attributes: Vec<NameAttribute<'static>>,
}

/// One message in a FETCH answer. Only messages with a UID are kept.
#[derive(Debug, Default)]
pub(crate) struct Fetched {
    pub(crate) uid: u32,
    pub(crate) flags: Option<Flags>,
    pub(crate) internal_date: Option<i64>,
    pub(crate) size: Option<u32>,
    pub(crate) gmail_id: Option<u64>,
    pub(crate) gmail_thread: Option<u64>,
    pub(crate) gmail_labels: Option<Vec<String>>,
    /// `BODY[]`: the whole message.
    pub(crate) body: Option<Vec<u8>>,
    /// `BODY[HEADER.FIELDS (…)]`.
    pub(crate) header: Option<Vec<u8>>,
    /// `BODY[<part>]`.
    pub(crate) part: Option<Vec<u8>>,
    pub(crate) structure: Option<BodyStructure<'static>>,
}

/// A FETCH answer: the messages, and the UIDs a QRESYNC server reports as gone (`VANISHED`).
#[derive(Debug, Default)]
pub(crate) struct FetchAnswer {
    pub(crate) messages: Vec<Fetched>,
    pub(crate) vanished: Vec<u32>,
}

pub(crate) struct Session {
    conn: Conn,
    next_tag: u32,
    capabilities: Vec<String>,
    pub(crate) use_gmail: bool,
    gmail_folders: Option<Vec<hyperbox_core::contract::source::RemoteFolder>>,
    qresync: bool,
    /// The mailbox of the last successful SELECT or EXAMINE. STATUS is not used on it
    /// (RFC 3501 §6.3.10).
    selected: Option<String>,
    pub(crate) last_used: Instant,
    /// When the pool last handed it out, on the wall clock (seconds) and the monotonic one:
    /// a suspend stops only the monotonic clock (`ImapSource::went_quiet`).
    pub(crate) handed_out: Option<(u64, Instant)>,
    limits: Arc<Limits>,
    /// Who waits for this connection's commands now.
    pub(crate) lane: Lane,
}

impl Session {
    /// False after an answer that was too large: its connection gives no more answers.
    pub(crate) fn usable(&self) -> bool {
        self.conn.usable()
    }

    /// Connects, starts TLS, signs in, and turns on QRESYNC when the server has it.
    pub(crate) async fn open(
        server: &Server,
        user: &str,
        secret: Secret,
        tls: Arc<ClientConfig>,
        limits: Arc<Limits>,
    ) -> Result<Self> {
        let (mut session, preauth) = Self::reach(server, tls, limits).await?;
        if !preauth {
            session.sign_in(server, user, secret).await?;
            session.capability().await?;
        }
        if session.has("COMPRESS=DEFLATE") {
            session = session.compress().await?;
        }
        if session.has("QRESYNC") && session.has("ENABLE") {
            let enable = Command::new("ENABLE").raw("QRESYNC");
            let answer = session.run(enable, is_capabilities).await?;
            session.qresync = answer.iter().any(|r| {
                matches!(r, Response::Capabilities(c)
                    if c.iter().any(|c| matches!(c, Capability::Atom(a) if a.eq_ignore_ascii_case("QRESYNC"))))
            });
        }
        Ok(session)
    }

    /// RFC 4978, after the sign-in. A NO or BAD (a server that offers it and then refuses)
    /// keeps the plain connection.
    async fn compress(mut self) -> Result<Self> {
        match self
            .run(Command::new("COMPRESS").raw("DEFLATE"), |_| false)
            .await
        {
            Ok(_) => {
                self.conn = self.conn.compress();
                Ok(self)
            }
            Err(Error::Rejected(_)) if self.usable() => Ok(self),
            Err(e) => Err(e),
        }
    }

    /// Connects and starts TLS, with no sign-in (setup's look at a server's certificate).
    /// `true` when the server greeted with PREAUTH.
    pub(crate) async fn reach(
        server: &Server,
        tls: Arc<ClientConfig>,
        limits: Arc<Limits>,
    ) -> Result<(Self, bool)> {
        let mut session = Self {
            conn: Conn::open(server, tls, Some(b"imap")).await?,
            next_tag: 1,
            capabilities: Vec::new(),
            use_gmail: false,
            gmail_folders: None,
            qresync: false,
            selected: None,
            last_used: Instant::now(),
            handed_out: None,
            limits,
            lane: Lane::Sync,
        };
        let preauth = session.greeting().await?;
        if server.security == Security::StartTls {
            session.capability().await?;
            if !session.has("STARTTLS") {
                return Err(Error::Rejected(format!(
                    "{}: the server does not offer STARTTLS",
                    server.host
                )));
            }
            session.run(Command::new("STARTTLS"), |_| false).await?;
            let Self {
                conn,
                next_tag,
                last_used,
                handed_out,
                limits,
                lane,
                ..
            } = session;
            session = Self {
                conn: conn.start_tls().await?,
                next_tag,
                capabilities: Vec::new(),
                qresync: false,
                use_gmail: false,
                gmail_folders: None,
                selected: None,
                last_used,
                handed_out,
                limits,
                lane,
            };
        }
        session.capability().await?;
        Ok((session, preauth))
    }

    pub(crate) fn gmail(&self) -> bool {
        self.use_gmail && self.has("X-GM-EXT-1")
    }

    pub(crate) fn has(&self, capability: &str) -> bool {
        self.capabilities
            .iter()
            .any(|c| c.eq_ignore_ascii_case(capability))
    }

    /// QRESYNC is on: CHANGEDSINCE fetches can ask for `VANISHED`.
    pub(crate) fn qresync(&self) -> bool {
        self.qresync
    }

    pub(crate) fn condstore(&self) -> bool {
        self.qresync || self.has("CONDSTORE")
    }

    /// What this signed-in connection offers (contract v14b). Without CONDSTORE the source can
    /// only diff each mailbox, and it checks STATUS first (`sync::scan`).
    pub(crate) fn mail_capabilities(&self) -> MailCapabilities {
        let delta = if self.qresync {
            DeltaKind::Qresync
        } else if self.condstore() {
            DeltaKind::Modseq
        } else {
            DeltaKind::FullDiff
        };
        MailCapabilities {
            moves: self.has("MOVE") || self.has("UIDPLUS"),
            // OBJECTID would allow it, but outside Gmail mode a remote id is a mailbox UID.
            object_ids: self.gmail(),
            delta,
            // The connection cap of the profile limits how many; NOTIFY needs one.
            push: if self.has("IDLE") {
                PushKind::Idle { many: true }
            } else {
                PushKind::None
            },
            server_search: true,
            draft_mirror: true,
            body_on_demand: true,
        }
    }

    /// Reads the greeting. Returns true for PREAUTH.
    async fn greeting(&mut self) -> Result<bool> {
        self.conn.set_budget(Budget::Small as usize);
        let line = self.read().await?;
        match Response::parse(&line) {
            Ok((_, Response::Data { status, outcome })) => match status {
                Status::Ok => Ok(false),
                Status::PreAuth => Ok(true),
                _ => {
                    let text = info(&outcome);
                    let throttled = is_throttled(text);
                    if throttled {
                        let pass = self.limits.admit(self.lane).await;
                        self.limits.throttled(pass).await;
                    }
                    Err(Error::Server {
                        message: format!("the server refused the connection: {text}"),
                        retry_after: throttled.then_some(THROTTLE_SECS),
                    })
                }
            },
            _ => Err(unexpected(&line)),
        }
    }

    async fn capability(&mut self) -> Result<()> {
        let answer = self
            .run(Command::new("CAPABILITY"), is_capabilities)
            .await?;
        for response in answer {
            if let Response::Capabilities(list) = response {
                self.capabilities = list
                    .iter()
                    .map(|c| match c {
                        Capability::Imap4rev1 => "IMAP4rev1".to_owned(),
                        Capability::Auth(m) => format!("AUTH={m}"),
                        Capability::Atom(a) => a.to_string(),
                    })
                    .collect();
            }
        }
        Ok(())
    }

    async fn sign_in(&mut self, server: &Server, user: &str, secret: Secret) -> Result<()> {
        match secret {
            Secret::Token(token, sasl) => {
                let (mechanism, response) = sasl.initial_response(user, server, &token);
                self.authenticate(mechanism, &[&response], sasl.abort())
                    .await
            }
            Secret::Password(password) if self.has("AUTH=PLAIN") && !self.limits.login_only() => {
                let plain = plain(user, &password);
                let refused = match self.authenticate("PLAIN", &[&plain], "").await {
                    Err(e @ (Error::Auth(_) | Error::Rejected(_))) if self.takes_login() => e,
                    result => return result,
                };
                // A server can offer PLAIN, refuse a correct password there and take it with
                // LOGIN. When LOGIN fails too (or the server hung up), the refusal stands.
                match self.login(user, &password).await {
                    Ok(()) => {
                        log::info!("IMAP: the server refused PLAIN and took LOGIN");
                        self.limits.set_login_only();
                        Ok(())
                    }
                    Err(Error::Auth(login)) => Err(Error::Auth(match refused {
                        Error::Auth(plain) | Error::Rejected(plain) => format!("{plain}; {login}"),
                        _ => login,
                    })),
                    Err(_) => Err(refused),
                }
            }
            Secret::Password(_) if !self.takes_login() => Err(Error::Rejected(
                "the server allows no password sign-in on this connection".into(),
            )),
            Secret::Password(password) => self.login(user, &password).await,
        }
    }

    fn takes_login(&self) -> bool {
        self.has("AUTH=LOGIN") || !self.has("LOGINDISABLED")
    }

    /// SASL LOGIN when the server offers it, else the LOGIN command: Dovecot handles that
    /// command as PLAIN, so it cannot help after a refused PLAIN. Only one of them, because
    /// each refused try can count toward a lock of the account.
    async fn login(&mut self, user: &str, password: &str) -> Result<()> {
        if self.has("AUTH=LOGIN") {
            return self.authenticate("LOGIN", &[user, password], "").await;
        }
        let mut login = Command::new("LOGIN").string(user).string(password);
        login.sign_in = true;
        self.run(login, |_| false).await.map(drop)
    }

    /// SASL with the client's responses in order. A single one goes with the command when the
    /// server takes an initial response; LOGIN has two, one for each challenge. A server that
    /// answers a failure with a challenge (as XOAUTH2 and OAUTHBEARER do) gets `abort`, then
    /// says NO; an OAUTHBEARER challenge's status is in the error.
    async fn authenticate(
        &mut self,
        mechanism: &'static str,
        responses: &[&str],
        abort: &str,
    ) -> Result<()> {
        let tag = self.tag();
        self.conn.set_budget(Budget::Small as usize);
        let pass = self.limits.admit(self.lane).await;
        let mut failure = None;
        let (initial, mut pending) = match responses {
            [only] if self.has("SASL-IR") => (format!(" {}", BASE64.encode(only)), [].iter()),
            _ => (String::new(), responses.iter()),
        };
        self.write(format!("{tag} AUTHENTICATE {mechanism}{initial}\r\n"))
            .await?;
        loop {
            let line = self.read().await?;
            match Response::parse(&line) {
                Ok((_, Response::Continue(Outcome { information, .. }))) => {
                    let reply = match pending.next() {
                        Some(response) => BASE64.encode(response),
                        None => {
                            failure = information.as_deref().and_then(bearer_failure);
                            abort.to_owned()
                        }
                    };
                    self.write(format!("{reply}\r\n")).await?;
                }
                Ok((
                    _,
                    Response::Done {
                        tag: t,
                        status,
                        outcome,
                    },
                )) if t.0 == tag => {
                    if is_throttled(info(&outcome)) {
                        self.limits.throttled(pass).await;
                    }
                    return check("AUTHENTICATE", status, &outcome, true).map_err(|e| {
                        match (e, failure) {
                            (Error::Auth(m), Some(f)) => Error::Auth(format!("{m} ({f})")),
                            (e, _) => e,
                        }
                    });
                }
                Ok(_) => {}
                Err(_) if line.starts_with(tag.as_bytes()) => return Err(unexpected(&line)),
                Err(_) => {}
            }
        }
    }

    pub(crate) async fn list(
        &mut self,
    ) -> Result<Vec<hyperbox_core::contract::source::RemoteFolder>> {
        let list = Command::new("LIST")
            .string("")
            .string("*")
            .budget(Budget::Listing);
        let answer = self
            .run(list, |r| {
                matches!(r, Response::MailboxData(MailboxDatum::List(_)))
            })
            .await?;
        let listed: Vec<_> = answer
            .into_iter()
            .filter_map(|r| match r {
                Response::MailboxData(MailboxDatum::List(l)) => Some(Listed {
                    path: unquote(&l.name),
                    delimiter: l.delimiter.map(Cow::into_owned),
                    attributes: l.name_attributes,
                }),
                _ => None,
            })
            .collect();
        if self.gmail() {
            let folders = crate::folders::server_folders(listed);
            self.gmail_folders = Some(folders.clone());
            Ok(folders)
        } else {
            Ok(crate::folders::folders(listed))
        }
    }

    pub(crate) async fn gmail_folders(
        &mut self,
    ) -> Result<&[hyperbox_core::contract::source::RemoteFolder]> {
        if self.gmail_folders.is_none() {
            self.list().await?;
        }
        Ok(self.gmail_folders.as_deref().unwrap_or_default())
    }

    /// Opens a mailbox read-only.
    pub(crate) async fn examine(&mut self, path: &str) -> Result<Mailbox> {
        self.open_mailbox("EXAMINE", path).await
    }

    /// Opens a mailbox to change it.
    pub(crate) async fn select(&mut self, path: &str) -> Result<Mailbox> {
        self.open_mailbox("SELECT", path).await
    }

    /// `STATUS <path> (MESSAGES UIDNEXT UIDVALIDITY)` without opening the mailbox. `None` when
    /// the server refuses it or leaves out an item: then only EXAMINE can tell. A
    /// HIGHESTMODSEQ that the server adds unasked is kept, so a change in it is seen. `None`
    /// for the selected mailbox too: STATUS must not check it for new mail (RFC 3501
    /// §6.3.10), and its answer can come from this connection's old view.
    pub(crate) async fn status(&mut self, path: &str) -> Result<Option<Mailbox>> {
        if self
            .selected
            .as_deref()
            .is_some_and(|s| same_mailbox(s, path))
        {
            return Ok(None);
        }
        let command = Command::new("STATUS")
            .string(path)
            .raw("(MESSAGES UIDNEXT UIDVALIDITY)");
        let answer = match self
            .run(command, |r| {
                matches!(r, Response::MailboxData(MailboxDatum::Status { .. }))
            })
            .await
        {
            Ok(answer) => answer,
            Err(Error::Rejected(_)) if self.usable() => return Ok(None),
            Err(e) => return Err(e),
        };
        let same = |name: &str| same_mailbox(&unquote(name), path);
        let Some(items) = answer.iter().find_map(|r| match r {
            Response::MailboxData(MailboxDatum::Status { mailbox, status }) if same(mailbox) => {
                Some(status)
            }
            _ => None,
        }) else {
            return Ok(None);
        };
        let (mut uidvalidity, mut uidnext, mut exists, mut highest_modseq) =
            (None, None, None, None);
        for item in items {
            match *item {
                StatusAttribute::UidValidity(v) => uidvalidity = Some(v),
                StatusAttribute::UidNext(n) => uidnext = Some(n),
                StatusAttribute::Messages(n) => exists = Some(n),
                StatusAttribute::HighestModSeq(m) => highest_modseq = Some(m),
                _ => {}
            }
        }
        Ok(match (uidvalidity, uidnext, exists) {
            (Some(uidvalidity), Some(uidnext), Some(exists)) if uidvalidity != 0 => Some(Mailbox {
                uidvalidity,
                uidnext,
                exists,
                highest_modseq,
            }),
            _ => None,
        })
    }

    async fn open_mailbox(&mut self, verb: &'static str, path: &str) -> Result<Mailbox> {
        // A failed SELECT or EXAMINE leaves no mailbox selected (RFC 3501 §6.3.1).
        self.selected = None;
        let mut command = Command::new(verb).string(path);
        if self.condstore() {
            command = command.raw("(CONDSTORE)");
        }
        let answer = self
            .run(command, |r| {
                matches!(
                    r,
                    Response::MailboxData(MailboxDatum::Exists(_)) | Response::Data { .. }
                )
            })
            .await?;
        self.selected = Some(path.to_owned());
        let mut mailbox = Mailbox {
            uidvalidity: 0,
            uidnext: 0,
            exists: 0,
            highest_modseq: None,
        };
        let mut has_count = false;
        for response in &answer {
            match response {
                Response::MailboxData(MailboxDatum::Exists(n)) => {
                    mailbox.exists = *n;
                    has_count = true;
                }
                Response::Data { outcome, .. } => match outcome.code {
                    Some(ResponseCode::UidValidity(v)) => mailbox.uidvalidity = v,
                    Some(ResponseCode::UidNext(n)) => mailbox.uidnext = n,
                    Some(ResponseCode::HighestModSeq(m)) => mailbox.highest_modseq = Some(m),
                    _ => {}
                },
                _ => {}
            }
        }
        if !has_count {
            return Err(Error::Server {
                message: "the server did not return the mailbox message count".into(),
                retry_after: None,
            });
        }
        if mailbox.uidvalidity == 0 {
            return Err(Error::Server {
                message: format!("{verb} {path}: the server gave no UIDVALIDITY"),
                retry_after: None,
            });
        }
        Ok(mailbox)
    }

    /// `UID FETCH <set> <items> [<modifiers>]`. Answers for UIDs outside `set` (unsolicited
    /// ones, or the highest UID that `n:*` matches when no UID is `n` or above) are dropped.
    pub(crate) async fn uid_fetch(
        &mut self,
        set: &str,
        items: &str,
        modifiers: Option<&str>,
        budget: Budget,
    ) -> Result<FetchAnswer> {
        let mut command = Command::new("UID FETCH").raw(set).raw(items).budget(budget);
        if let Some(m) = modifiers {
            command = command.raw(m);
        }
        let wanted = Wanted::parse(set);
        let keep = |r: &Response<'_>| match r {
            Response::Fetch(_, attributes) => attributes
                .iter()
                .any(|a| matches!(a, AttributeValue::Uid(uid) if wanted.contains(*uid))),
            Response::Vanished { .. } => true,
            _ => false,
        };
        let mut answer = FetchAnswer::default();
        for response in self.run(command, keep).await? {
            match response {
                Response::Fetch(_, attributes) => {
                    if let Some(f) = fetched(attributes).filter(|f| wanted.contains(f.uid)) {
                        answer.messages.push(f);
                    }
                }
                Response::Vanished { uids, .. } => {
                    answer
                        .vanished
                        .extend(uids.into_iter().flatten().filter(|&u| wanted.contains(u)));
                }
                _ => {}
            }
        }
        Ok(answer)
    }

    /// Runs a search made with [`Command::search`] and returns the UIDs. A completed search
    /// without a `* SEARCH` line found nothing: iCloud leaves the empty line out.
    pub(crate) async fn uid_search(&mut self, search: Command) -> Result<Vec<u32>> {
        Ok(self.search_lines(search).await?.unwrap_or_default())
    }

    /// The UIDs of `set` that still exist. A search without its result line is checked with a
    /// FETCH, whose answer names each message, so a lost line never reads as an expunge.
    pub(crate) async fn uid_present(&mut self, set: &str) -> Result<BTreeSet<u32>> {
        let search = Command::search().raw(format!("UID {set}"));
        if let Some(uids) = self.search_lines(search).await? {
            return Ok(uids.into_iter().collect());
        }
        let answer = self.uid_fetch(set, "(UID)", None, Budget::Listing).await?;
        Ok(answer.messages.iter().map(|f| f.uid).collect())
    }

    /// The UIDs of the `* SEARCH` lines, or `None` when the server sent none.
    async fn search_lines(&mut self, search: Command) -> Result<Option<Vec<u32>>> {
        let answer = self
            .run(search, |r| {
                matches!(r, Response::MailboxData(MailboxDatum::Search(_)))
            })
            .await?;
        let mut results = answer
            .into_iter()
            .filter_map(|r| match r {
                Response::MailboxData(MailboxDatum::Search(uids)) => Some(uids),
                _ => None,
            })
            .peekable();
        Ok(results
            .peek()
            .is_some()
            .then(|| results.flatten().collect()))
    }

    /// `UID STORE <set> <+FLAGS.SILENT|-FLAGS.SILENT> (<flags>)`.
    pub(crate) async fn uid_store(
        &mut self,
        set: &UidSet,
        change: &str,
        flags: &[&str],
    ) -> Result<()> {
        let list = format!("({})", flags.join(" "));
        let command = Command::new("UID STORE")
            .raw(set.to_string())
            .raw(change)
            .raw(list);
        self.run(command, |_| false).await.map(drop)
    }

    /// Gmail labels are untrusted modified UTF-7 mailbox names. Quote each name.
    pub(crate) async fn store_labels(
        &mut self,
        uid: u32,
        change: &str,
        names: &[String],
    ) -> Result<()> {
        let mut labels = Vec::with_capacity(names.len());
        for name in names {
            if !name.bytes().all(|b| (0x20..0x7f).contains(&b)) {
                return Err(Error::Rejected("Invalid Gmail label name".into()));
            }
            let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
            labels.push(format!(r#""{escaped}""#));
        }
        let command = Command::new("UID STORE")
            .raw(uid.to_string())
            .raw(change)
            .raw(format!("({})", labels.join(" ")));
        self.run(command, |_| false).await.map(drop)
    }

    /// UID COPY. Returns the copy's UIDVALIDITY and UID from COPYUID (UIDPLUS), when the
    /// server gives it and `set` is one message.
    pub(crate) async fn uid_copy(&mut self, set: &UidSet, to: &str) -> Result<Option<(u32, u32)>> {
        let command = Command::new("UID COPY").raw(set.to_string()).string(to);
        self.run(command, is_copyuid).await.map(|a| copyuid(&a))
    }

    /// Moves with MOVE (RFC 6851), or COPY, `\Deleted` and expunge. Returns what
    /// [`Session::uid_copy`] returns.
    pub(crate) async fn uid_move(&mut self, set: &UidSet, to: &str) -> Result<Option<(u32, u32)>> {
        if self.has("MOVE") {
            let command = Command::new("UID MOVE").raw(set.to_string()).string(to);
            return self.run(command, is_copyuid).await.map(|a| copyuid(&a));
        }
        let copied = self.uid_copy(set, to).await?;
        self.delete(set).await?;
        Ok(copied)
    }

    /// Removes messages from the selected mailbox: `\Deleted`, then UID EXPUNGE (UIDPLUS).
    /// Never a plain EXPUNGE: it also removes other messages marked `\Deleted`.
    pub(crate) async fn delete(&mut self, set: &UidSet) -> Result<()> {
        if !self.has("UIDPLUS") {
            return Err(Error::Rejected(
                "the server cannot expunge one message (no UIDPLUS)".into(),
            ));
        }
        self.uid_store(set, "+FLAGS.SILENT", &["\\Deleted"]).await?;
        let command = Command::new("UID EXPUNGE").raw(set.to_string());
        self.run(command, |_| false).await.map(drop)
    }

    /// A plain EXPUNGE of the selected mailbox: it removes every message marked `\Deleted`
    /// there, also another client's. Only for the Drafts folder of a server without UIDPLUS.
    pub(crate) async fn expunge_marked(&mut self) -> Result<()> {
        self.run(Command::new("EXPUNGE"), |_| false).await.map(drop)
    }

    /// `APPEND <mailbox> (<flags>) {n}` with the message as the literal.
    pub(crate) async fn append(&mut self, path: &str, raw: &[u8], flags: Flags) -> Result<()> {
        self.append_uid(path, raw, flags).await.map(drop)
    }
    pub(crate) async fn append_uid(
        &mut self,
        path: &str,
        raw: &[u8],
        flags: Flags,
    ) -> Result<Option<(u32, u32)>> {
        let names = [
            (flags.seen, "\\Seen"),
            (flags.starred, "\\Flagged"),
            (flags.answered, "\\Answered"),
            (flags.draft, "\\Draft"),
        ];
        let list: Vec<&str> = names
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, n)| *n)
            .collect();
        let command = Command::new("APPEND")
            .string(path)
            .raw(format!("({})", list.join(" ")))
            .literal(raw);
        fn location(response: &Response<'_>) -> Option<(u32, u32)> {
            if let Response::Data {
                outcome:
                    Outcome {
                        code: Some(ResponseCode::AppendUid(epoch, uids)),
                        ..
                    },
                ..
            } = response
                && let [UidSetMember::Uid(uid)] = uids.as_slice()
                && *uid > 0
                && *epoch > 0
            {
                return Some((*epoch, *uid));
            }
            None
        }
        let answer = self.run(command, |r| location(r).is_some()).await?;
        Ok(answer.iter().find_map(location))
    }

    /// RFC 5465 with IDLE: this connection reports a change in any folder.
    pub(crate) fn notifies(&self) -> bool {
        self.has("NOTIFY") && self.has("IDLE")
    }

    /// A dedicated read-only session, dropped when the user leaves the folder.
    pub(crate) async fn watch(
        &mut self,
        folder: &str,
        changed: &(dyn Fn() + Send + Sync),
    ) -> Result<()> {
        if !self.has("IDLE") {
            return Ok(());
        }
        self.examine(folder).await?;
        // Close the gap between the caller's first header read and this EXAMINE.
        changed();
        loop {
            self.idle(&mut |_| {
                changed();
                false
            })
            .await?;
        }
    }

    /// One session for every personal folder (RFC 5465), with no folder selected: a change
    /// comes as `STATUS <folder>`. A change that the client cannot map to a folder reports
    /// every watched one, so the engine syncs; it is never lost. A NO or BAD to NOTIFY SET is
    /// [`Error::Rejected`]: the caller watches with IDLE per folder.
    pub(crate) async fn notify(
        &mut self,
        folders: &[String],
        changed: &(dyn Fn(&str) + Send + Sync),
    ) -> Result<()> {
        let all = || folders.iter().for_each(|folder| changed(folder));
        loop {
            let set = Command::new("NOTIFY")
                .raw("SET (personal (MessageNew MessageExpunge FlagChange MailboxName))");
            self.run(set, |_| false).await?;
            // Close the gap to the caller's last read, and to the events an overflow dropped.
            all();
            let mut overflow = false;
            while !overflow {
                self.idle(&mut |event| {
                    match event {
                        Event::Folder(name) => {
                            match folders.iter().find(|f| same_mailbox(f, &name)) {
                                Some(folder) => changed(folder),
                                // Not watched: the engine syncs the account.
                                None => changed(&name),
                            }
                        }
                        Event::Overflow => overflow = true,
                        Event::Selected | Event::Unknown => all(),
                    }
                    overflow
                })
                .await?;
            }
            // After an overflow the server sends no more events until a new NOTIFY SET.
        }
    }

    /// One IDLE command until its renewal after 25 minutes, or until `event` returns true.
    async fn idle(&mut self, event: &mut (dyn FnMut(Event) -> bool + Send)) -> Result<()> {
        let tag = self.tag();
        self.conn.set_budget(Budget::Small as usize);
        self.limits.admit(self.lane).await;
        self.send(&tag, Command::new("IDLE")).await?;
        let renewal = tokio::time::Instant::now() + std::time::Duration::from_secs(25 * 60);
        let mut active = false;
        let mut ending = false;
        loop {
            if active && !ending {
                match tokio::time::timeout_at(renewal, self.conn.readable()).await {
                    Ok(result) => result?,
                    Err(_) => {
                        self.conn.write(b"DONE\r\n").await?;
                        ending = true;
                    }
                }
            }
            let line = self.read().await?;
            let stop = match Response::parse(&line) {
                Ok((_, Response::Continue(_))) if !active => {
                    active = true;
                    false
                }
                Ok((
                    _,
                    Response::Expunge(_)
                    | Response::Vanished { .. }
                    | Response::Fetch(_, _)
                    | Response::MailboxData(MailboxDatum::Exists(_)),
                )) => event(Event::Selected),
                Ok((_, Response::MailboxData(MailboxDatum::Status { mailbox, .. }))) => {
                    event(Event::Folder(unquote(&mailbox)))
                }
                // NOTIFY MailboxName: a folder was made, renamed or deleted.
                Ok((_, Response::MailboxData(MailboxDatum::List { .. }))) => event(Event::Unknown),
                Ok((
                    _,
                    Response::Data {
                        status: Status::Bye,
                        ..
                    },
                )) => {
                    return Err(Error::Offline(
                        "The server closed the folder connection.".into(),
                    ));
                }
                Ok((
                    _,
                    Response::Done {
                        tag: t,
                        status,
                        outcome,
                    },
                )) if t.0 == tag => {
                    check("IDLE", status, &outcome, false)?;
                    if !ending {
                        return Err(Error::Offline(
                            "The server ended folder notifications.".into(),
                        ));
                    }
                    return Ok(());
                }
                Ok((_, Response::Data { outcome, .. }))
                    if code(info(&outcome)) == Some("NOTIFICATIONOVERFLOW") =>
                {
                    event(Event::Overflow)
                }
                Ok((_, Response::Data { .. } | Response::MailboxData(_))) => false,
                Err(_) if line.starts_with(b"* ") => event(Event::Unknown),
                _ => return Err(unexpected(&line)),
            };
            if stop && !ending {
                self.conn.write(b"DONE\r\n").await?;
                ending = true;
            }
        }
    }

    pub(crate) async fn noop(&mut self) -> Result<()> {
        self.run(Command::new("NOOP"), |_| false).await.map(drop)
    }

    /// Sends a command and collects the untagged answers that `keep` wants until its tagged
    /// end. Other untagged answers (unsolicited EXISTS, EXPUNGE, FETCH…) are dropped.
    async fn run(
        &mut self,
        command: Command,
        keep: impl Fn(&Response<'_>) -> bool,
    ) -> Result<Vec<Response<'static>>> {
        let tag = self.tag();
        let (name, sign_in) = (command.name, command.sign_in);
        self.conn.set_budget(command.budget as usize);
        let pass = self.limits.admit(self.lane).await;
        self.send(&tag, command).await?;
        let mut answer = Vec::new();
        loop {
            let line = self.read().await?;
            match Response::parse(&line) {
                Ok((
                    _,
                    Response::Done {
                        tag: t,
                        status,
                        outcome,
                    },
                )) if t.0 == tag => {
                    if is_throttled(info(&outcome)) {
                        self.limits.throttled(pass).await;
                    }
                    check(name, status, &outcome, sign_in)?;
                    self.last_used = Instant::now();
                    // The tagged OK can carry a response code (COPYUID); `keep` sees it as an
                    // untagged OK.
                    let ok = Response::Data {
                        status: Status::Ok,
                        outcome,
                    };
                    if keep(&ok) {
                        answer.push(ok.into_owned());
                    }
                    return Ok(answer);
                }
                Ok((_, Response::Continue(_))) => return Err(unexpected(&line)),
                Ok((
                    _,
                    Response::Data {
                        status: Status::Bye,
                        outcome,
                    },
                )) => {
                    let text = info(&outcome);
                    if is_throttled(text) {
                        self.limits.throttled(pass).await;
                        return Err(Error::Server {
                            message: format!("{name}: the server closed the connection: {text}"),
                            retry_after: Some(THROTTLE_SECS),
                        });
                    }
                    return Err(Error::Offline(format!(
                        "the server closed the connection: {text}"
                    )));
                }
                Ok((_, response)) if keep(&response) => answer.push(response.into_owned()),
                Ok(_) => {}
                // Some servers send untagged lines that `imap-proto` does not know; they are
                // not needed.
                Err(_) if line.starts_with(b"* ") => {}
                Err(_) => return Err(unexpected(&line)),
            }
        }
    }

    async fn send(&mut self, tag: &str, command: Command) -> Result<()> {
        let mut line = format!("{tag} ").into_bytes();
        for part in command.parts {
            match part {
                Part::Text(t) => line.extend_from_slice(t.as_bytes()),
                Part::Literal(bytes) => {
                    self.conn.write(&line).await?;
                    line.clear();
                    self.wait_for_continue(tag, command.name).await?;
                    line.extend_from_slice(&bytes);
                }
            }
        }
        line.extend_from_slice(b"\r\n");
        self.conn.write(&line).await
    }

    async fn wait_for_continue(&mut self, tag: &str, name: &str) -> Result<()> {
        loop {
            let line = self.read().await?;
            match Response::parse(&line) {
                Ok((_, Response::Continue(_))) => return Ok(()),
                Ok((
                    _,
                    Response::Done {
                        tag: t,
                        status,
                        outcome,
                    },
                )) if t.0 == tag => {
                    check(name, status, &outcome, false)?;
                    return Err(unexpected(&line));
                }
                _ => {}
            }
        }
    }

    /// One answer line with its literals, counted in the account's byte budget.
    async fn read(&mut self) -> Result<Vec<u8>> {
        let line = read_raw(&mut self.conn).await?;
        self.limits.received(line.len()).await;
        Ok(line)
    }

    async fn write(&mut self, line: String) -> Result<()> {
        self.conn.write(line.as_bytes()).await
    }

    fn tag(&mut self) -> String {
        let tag = format!("h{}", self.next_tag);
        self.next_tag += 1;
        tag
    }
}

/// What an IDLE line says.
enum Event {
    /// EXISTS, EXPUNGE, VANISHED or FETCH in the selected folder.
    Selected,
    /// A NOTIFY `STATUS` for this folder.
    Folder(String),
    /// The server dropped events (RFC 5465 `NOTIFICATIONOVERFLOW`).
    Overflow,
    /// A line that names no folder the client knows.
    Unknown,
}

/// Reads one response with its literals (`{n}` at a line end, then n bytes).
async fn read_raw(conn: &mut Conn) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    loop {
        let start = buf.len();
        conn.read_line(&mut buf).await?;
        match literal_len(&buf[start..]) {
            Some(len) => conn.read_exact(&mut buf, len).await?,
            None => return Ok(buf),
        }
    }
}

/// The length of a literal that ends this line: `{12}\r\n` or `{12+}\r\n`.
fn literal_len(line: &[u8]) -> Option<usize> {
    let line = line.strip_suffix(b"\n")?;
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    let line = line.strip_suffix(b"}")?;
    let open = line.iter().rposition(|&b| b == b'{')?;
    let digits = &line[open + 1..];
    let digits = digits.strip_suffix(b"+").unwrap_or(digits);
    std::str::from_utf8(digits).ok()?.parse().ok()
}

/// The UIDs a fetch asked for: a set, or `n:*`.
struct Wanted {
    set: UidSet,
    from: Option<u32>,
}

impl Wanted {
    fn parse(set: &str) -> Self {
        let (set, from) = match set.strip_suffix(":*") {
            Some(open) => {
                let (prefix, lower) = open.rsplit_once(',').unwrap_or(("", open));
                (prefix, lower.parse().ok())
            }
            None => (set, None),
        };
        Self {
            set: UidSet::parse(set).unwrap_or_default(),
            from,
        }
    }

    fn contains(&self, uid: u32) -> bool {
        self.from.is_some_and(|from| uid >= from) || self.set.contains(uid)
    }
}

fn fetched(attributes: Vec<AttributeValue<'_>>) -> Option<Fetched> {
    let mut f = Fetched::default();
    for attribute in attributes {
        match attribute {
            AttributeValue::Uid(uid) => f.uid = uid,
            AttributeValue::GmailMsgId(id) => f.gmail_id = Some(id),
            AttributeValue::GmailThrId(id) => f.gmail_thread = Some(id),
            AttributeValue::GmailLabels(labels) => {
                f.gmail_labels = Some(labels.iter().map(|label| unquote(label)).collect());
            }
            AttributeValue::Flags(list) => f.flags = Some(flags(&list)),
            AttributeValue::InternalDate(date) => f.internal_date = internal_date(&date),
            AttributeValue::Rfc822Size(size) => f.size = Some(size),
            AttributeValue::BodyStructure(s) => f.structure = Some(s.into_owned()),
            AttributeValue::BodySection {
                section,
                data: Some(data),
                ..
            } => {
                let data = data.into_owned();
                match section {
                    None => f.body = Some(data),
                    Some(SectionPath::Full(_)) => f.header = Some(data),
                    Some(SectionPath::Part(..)) => f.part = Some(data),
                }
            }
            _ => {}
        }
    }
    // Gmail reports a draft's `\Draft` only as a label when the message is fetched through
    // another mailbox (All Mail): a draft that Hyperbox had saved showed as a sent message.
    if let (Some(flags), Some(labels)) = (f.flags.as_mut(), &f.gmail_labels)
        && labels.iter().any(|label| {
            label.eq_ignore_ascii_case("\\Draft") || label.eq_ignore_ascii_case("\\Drafts")
        })
    {
        flags.draft = true;
    }
    (f.uid != 0).then_some(f)
}

/// IMAP system flags to [`Flags`].
pub(crate) fn flags(list: &[Cow<'_, str>]) -> Flags {
    let has = |name: &str| list.iter().any(|f| f.eq_ignore_ascii_case(name));
    Flags {
        seen: has("\\Seen"),
        starred: has("\\Flagged"),
        answered: has("\\Answered"),
        draft: has("\\Draft"),
    }
}

/// `17-Jul-1996 02:44:25 -0700` to Unix seconds.
pub(crate) fn internal_date(text: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let mut words = text.split_whitespace();
    let mut date = words.next()?.split('-');
    let (time, zone) = (words.next()?, words.next()?);
    let day: i64 = date.next()?.parse().ok()?;
    let month_name = date.next()?.to_ascii_lowercase();
    let month = MONTHS.iter().position(|m| *m == month_name)? as i64 + 1;
    let year: i64 = date.next()?.parse().ok()?;
    let mut hms = time.split(':').map(|p| p.parse::<i64>().ok());
    let (h, m, s) = (hms.next()??, hms.next()??, hms.next()??);
    let sign = match zone.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let zone: i64 = zone.get(1..)?.parse().ok()?;
    // Bounds keep the arithmetic below from overflowing on a bad date.
    let valid = (1..=9999).contains(&year)
        && (1..=31).contains(&day)
        && (0..24).contains(&h)
        && (0..60).contains(&m)
        && (0..=60).contains(&s)
        && (0..2400).contains(&zone);
    if !valid {
        return None;
    }
    let offset = sign * ((zone / 100) * 3600 + (zone % 100) * 60);
    Some(days_from_civil(year, month, day) * 86_400 + h * 3600 + m * 60 + s - offset)
}

/// Days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn info<'a>(outcome: &'a Outcome<'_>) -> &'a str {
    outcome.information.as_deref().unwrap_or("")
}

/// A tagged end: OK, or the error for NO and BAD. A NO to a sign-in is [`Error::Auth`] (a
/// wrong or expired credential); a BAD never is.
fn check(name: &str, status: Status, outcome: &Outcome<'_>, sign_in: bool) -> Result<()> {
    let text = info(outcome);
    let message = format!("{name}: {text}");
    match status {
        Status::Ok => Ok(()),
        _ if is_throttled(text) => Err(Error::Server {
            message,
            retry_after: Some(THROTTLE_SECS),
        }),
        _ if is_busy(text) => Err(Error::Server {
            message,
            retry_after: None,
        }),
        Status::No if sign_in => Err(Error::Auth(message)),
        _ => Err(Error::Rejected(message)),
    }
}

/// An OK with COPYUID: untagged (MOVE, RFC 6851 4.3) or tagged (COPY, RFC 4315 3).
fn is_copyuid(response: &Response<'_>) -> bool {
    matches!(
        response,
        Response::Data {
            status: Status::Ok,
            outcome: Outcome {
                code: Some(ResponseCode::CopyUid(..)),
                ..
            },
        }
    )
}

/// The destination UIDVALIDITY and the first destination UID of a COPYUID.
fn copyuid(answer: &[Response<'_>]) -> Option<(u32, u32)> {
    answer.iter().find_map(|r| match r {
        Response::Data {
            outcome:
                Outcome {
                    code: Some(ResponseCode::CopyUid(uidvalidity, _, destination)),
                    ..
                },
            ..
        } => {
            let uid = match destination.first()? {
                UidSetMember::Uid(uid) => *uid,
                UidSetMember::UidRange(range) => *range.start(),
            };
            Some((*uidvalidity, uid))
        }
        _ => None,
    })
}

fn is_capabilities(response: &Response<'_>) -> bool {
    matches!(response, Response::Capabilities(_))
}

/// `imap-proto` gives a quoted mailbox name with its escapes; `\\` and `\"` are one character.
/// INBOX is case-insensitive; other names are compared as they are.
fn same_mailbox(a: &str, b: &str) -> bool {
    a == b || (a.eq_ignore_ascii_case("INBOX") && b.eq_ignore_ascii_case("INBOX"))
}

fn unquote(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut chars = name.chars();
    while let Some(c) = chars.next() {
        match (c, chars.clone().next()) {
            ('\\', Some(next @ ('\\' | '"'))) => {
                out.push(next);
                chars.next();
            }
            _ => out.push(c),
        }
    }
    out
}

/// The response code at the start of a status text: `LIMIT` of `[LIMIT] too many`.
fn code(text: &str) -> Option<&str> {
    let code = text.trim_start().strip_prefix('[')?;
    code.split([']', ' ']).next()
}

/// Response codes (RFC 5530) that mean "try again later".
fn is_busy(text: &str) -> bool {
    code(text).is_some_and(|code| {
        ["UNAVAILABLE", "INUSE", "LIMIT", "SERVERBUG"]
            .iter()
            .any(|c| code.eq_ignore_ascii_case(c))
    })
}

/// The server limits this account's traffic (Microsoft, Gmail): wait before the next command.
fn is_throttled(text: &str) -> bool {
    code(text).is_some_and(|code| code.eq_ignore_ascii_case("THROTTLED"))
}

/// `error`, the text of a refused command (see [`check`]), says that the mailbox does not exist.
pub(crate) fn says_nonexistent(error: &str) -> bool {
    error
        .split_once(": ")
        .and_then(|(_, text)| code(text))
        .is_some_and(|code| code.eq_ignore_ascii_case("NONEXISTENT"))
}

fn unexpected(line: &[u8]) -> Error {
    let text = String::from_utf8_lossy(&line[..line.len().min(120)]);
    Error::Server {
        message: format!("unexpected answer from the server: {}", text.trim_end()),
        retry_after: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_garbage_from_the_server() {
        let alphabet =
            b"* 1 FETCH (UID BODY[] {5}\r\n) \"\\-:+09Jan VANISHED OK NO [UIDVALIDITY 9]";
        for input in crate::fuzz::inputs(alphabet, 5000) {
            let _ = literal_len(&input);
            let text = String::from_utf8_lossy(&input);
            let _ = internal_date(&text);
            if let Ok((_, Response::Fetch(_, attributes))) = Response::parse(&input) {
                let _ = fetched(attributes);
            }
        }
        assert_eq!(
            internal_date("99999999999-Jan-99999999999 99:99:99 +9999"),
            None
        );
        assert_eq!(
            literal_len(b"* 1 FETCH (BODY[] {99999999999999999999999}\r\n"),
            None
        );
    }

    #[test]
    fn a_gmail_draft_label_is_the_draft_flag() {
        let parse = |line: &[u8]| match Response::parse(line) {
            Ok((_, Response::Fetch(_, attributes))) => fetched(attributes).unwrap(),
            other => panic!("{other:?}"),
        };
        let through_all_mail = parse(
            b"* 1 FETCH (UID 7 FLAGS (\\Seen) X-GM-LABELS (\"\\\\Draft\" \"\\\\Important\"))\r\n",
        );
        assert!(through_all_mail.flags.unwrap().draft);
        let not_a_draft =
            parse(b"* 1 FETCH (UID 8 FLAGS (\\Seen) X-GM-LABELS (\"\\\\Inbox\"))\r\n");
        assert!(!not_a_draft.flags.unwrap().draft);
        let no_labels = parse(b"* 1 FETCH (UID 9 FLAGS (\\Seen \\Draft))\r\n");
        assert!(no_labels.flags.unwrap().draft);
    }

    #[test]
    fn parses_internal_dates() {
        assert_eq!(internal_date("01-Jan-1970 00:00:00 +0000"), Some(0));
        assert_eq!(
            internal_date("17-Jul-1996 02:44:25 -0700"),
            Some(837_596_665)
        );
        assert_eq!(
            internal_date(" 9-Nov-2026 10:00:00 +0200"),
            Some(1_794_211_200)
        );
        assert_eq!(internal_date("yesterday"), None);
    }

    #[test]
    fn finds_literals_at_line_ends() {
        assert_eq!(literal_len(b"* 1 FETCH (BODY[] {12}\r\n"), Some(12));
        assert_eq!(literal_len(b"a LOGIN {5+}\r\n"), Some(5));
        assert_eq!(literal_len(b"* OK done\r\n"), None);
    }

    #[test]
    fn quotes_plain_strings_and_sends_others_as_literals() {
        let c = Command::new("LOGIN").string("lina").string("pa\"ss\\");
        assert!(matches!(&c.parts[..], [Part::Text(t)] if t == r#"LOGIN "lina" "pa\"ss\\""#));
        let c = Command::new("LOGIN").string("lina").string("pässword");
        assert!(matches!(&c.parts[..],
            [Part::Text(t), Part::Literal(l)] if t == "LOGIN \"lina\" {9}\r\n" && l == "pässword".as_bytes()));
    }

    #[test]
    fn knows_busy_codes() {
        assert!(is_busy("[UNAVAILABLE] try later"));
        assert!(is_busy(" [inuse] locked"));
        assert!(!is_busy("[ALERT] no"));
        assert!(!is_busy("no such message"));
        assert!(!is_busy("[THROTTLED] slow down"));
        assert!(is_throttled("[THROTTLED] slow down"));
        assert!(is_throttled("[throttled]"));
        assert!(!is_throttled("[UNAVAILABLE] THROTTLED"));
        assert!(!is_throttled("THROTTLED"));
        assert!(!is_throttled("["));
    }
}
