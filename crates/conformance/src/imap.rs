//! A small IMAP server for tests: mailboxes in memory, the commands the source uses, CONDSTORE
//! and QRESYNC when the test turns them on, a log of the commands it got, and planned failures.

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

use crate::servers::Mode;
use crate::tls::Tls;

pub const USER: &str = "lina@example.com";
pub const PASSWORD: &str = "test-password";
pub const TOKEN: &str = "test-token";

#[derive(Clone)]
pub struct Gmail {
    pub id: u64,
    pub thread: u64,
    pub labels: BTreeSet<String>,
}

pub struct Message {
    pub gmail: Option<Gmail>,
    pub uid: u32,
    pub flags: BTreeSet<String>,
    pub date: String,
    pub raw: Vec<u8>,
    pub modseq: u64,
    /// The BODYSTRUCTURE answer and the part bodies, for messages that test attachments.
    pub structure: Option<String>,
    pub parts: Vec<(String, Vec<u8>)>,
    /// RFC822.SIZE to report instead of the real size.
    pub size: Option<u64>,
    /// FETCH BODY.PEEK[] answers without the body, as for a message expunged meanwhile.
    pub hide_body: bool,
}

pub struct Mailbox {
    pub path: String,
    pub attributes: Vec<String>,
    pub uidvalidity: u32,
    pub uidnext: u32,
    pub messages: Vec<Message>,
    /// Expunged UIDs and the MODSEQ of the expunge, for VANISHED.
    pub vanished: Vec<(u32, u64)>,
}

pub struct Server {
    /// Capabilities after sign-in, besides IMAP4rev1.
    pub capabilities: Vec<String>,
    /// SASL mechanisms before sign-in, such as `AUTH=PLAIN`.
    pub auth: Vec<String>,
    pub greeting: String,
    pub mailboxes: Vec<Mailbox>,
    pub modseq: u64,
    /// Every command line, without its tag.
    pub log: Vec<String>,
    /// `(command, skip, answer)`: after `skip` matching commands, the next command that starts
    /// with `command` gets this answer. An answer that starts with `* BYE` closes the
    /// connection.
    pub failures: Vec<(String, usize, String)>,
    /// Hold one matching command on its socket until the test releases the reply.
    pub pause: Option<(String, tokio::sync::oneshot::Receiver<()>)>,
    pub connections: usize,
    /// Connections open now, counted from the end of the TLS handshake (or from the greeting
    /// of a plain connection) to the close.
    pub open: usize,
    /// The most connections that were open at once.
    pub most_open: usize,
    /// Bytes of the answers to commands (not the greeting, IDLE or sign-in), on every
    /// connection.
    pub sent: usize,
    /// STARTTLS is in the capabilities of a plain connection.
    pub offer_starttls: bool,
    /// A SEARCH that finds nothing answers only its tagged OK, with no `* SEARCH` line
    /// (iCloud).
    pub search_omits_empty: bool,
    /// Sent right after the STARTTLS answer, before the TLS handshake.
    pub inject_after_starttls: Option<String>,
    /// Untagged lines sent before every tagged answer (unsolicited EXISTS, FETCH…).
    pub noise: Vec<String>,
    /// Lines sent right after the IDLE continuation, before the first EXISTS.
    pub idle_noise: Vec<String>,
    /// LIST sends mailbox names as literals.
    pub list_literals: bool,
    /// STATUS leaves out UIDNEXT and MESSAGES, whatever was asked.
    pub status_partial: bool,
    /// STATUS adds HIGHESTMODSEQ unasked, even without CONDSTORE (a server that does not
    /// match its CAPABILITY).
    pub status_modseq: bool,
    /// STATUS answers these UIDNEXT and MESSAGES for a mailbox, whatever it holds (a server
    /// that answers STATUS from a stale cache).
    pub stale_status: Vec<(String, u32, usize)>,
    /// The ALPN protocol of each TLS connection.
    pub alpn: Vec<Option<Vec<u8>>>,
}

impl Server {
    pub fn mailbox(&mut self, path: &str) -> &mut Mailbox {
        self.mailboxes.iter_mut().find(|m| m.path == path).unwrap()
    }

    pub fn add_mailbox(&mut self, path: &str, attributes: &[&str], uidvalidity: u32) {
        self.mailboxes.push(Mailbox {
            path: path.into(),
            attributes: attributes.iter().map(|a| a.to_string()).collect(),
            uidvalidity,
            uidnext: 1,
            messages: Vec::new(),
            vanished: Vec::new(),
        });
    }

    /// Adds a message; returns its UID.
    pub fn append(&mut self, path: &str, raw: &str, date: &str, flags: &[&str]) -> u32 {
        self.modseq += 1;
        let modseq = self.modseq;
        let mailbox = self.mailbox(path);
        let uid = mailbox.uidnext;
        mailbox.uidnext += 1;
        mailbox.messages.push(Message {
            gmail: None,
            uid,
            flags: flags.iter().map(|f| f.to_string()).collect(),
            date: date.into(),
            raw: raw.replace('\n', "\r\n").into_bytes(),
            modseq,
            structure: None,
            parts: Vec::new(),
            size: None,
            hide_body: false,
        });
        uid
    }

    pub fn set_flags(&mut self, path: &str, uid: u32, flags: &[&str]) {
        self.modseq += 1;
        let modseq = self.modseq;
        let message = self.message(path, uid);
        message.flags = flags.iter().map(|f| f.to_string()).collect();
        message.modseq = modseq;
    }

    pub fn message(&mut self, path: &str, uid: u32) -> &mut Message {
        self.mailbox(path)
            .messages
            .iter_mut()
            .find(|m| m.uid == uid)
            .unwrap()
    }

    pub fn expunge(&mut self, path: &str, uid: u32) {
        self.modseq += 1;
        let modseq = self.modseq;
        let mailbox = self.mailbox(path);
        mailbox.messages.retain(|m| m.uid != uid);
        mailbox.vanished.push((uid, modseq));
    }

    /// Copies a message as another client would; returns the new UID.
    pub fn copy(&mut self, from: &str, uid: u32, to: &str) -> u32 {
        self.modseq += 1;
        let modseq = self.modseq;
        let source = self.message(from, uid);
        let copy = Message {
            gmail: source.gmail.clone(),
            uid: 0,
            flags: source.flags.clone(),
            date: source.date.clone(),
            raw: source.raw.clone(),
            modseq,
            structure: source.structure.clone(),
            parts: source.parts.clone(),
            size: source.size,
            hide_body: false,
        };
        let target = self.mailbox(to);
        let new = target.uidnext;
        target.uidnext += 1;
        target.messages.push(Message { uid: new, ..copy });
        new
    }

    pub fn flags_of(&mut self, path: &str, uid: u32) -> Vec<String> {
        self.message(path, uid).flags.iter().cloned().collect()
    }

    pub fn uids(&mut self, path: &str) -> Vec<u32> {
        self.mailbox(path).messages.iter().map(|m| m.uid).collect()
    }

    pub fn fail_next(&mut self, command: &str, answer: &str) {
        self.fail_after(command, 0, answer);
    }

    pub fn fail_after(&mut self, command: &str, skip: usize, answer: &str) {
        self.failures.push((command.into(), skip, answer.into()));
    }

    /// Log lines that start with `prefix`.
    pub fn logged(&self, prefix: &str) -> Vec<String> {
        self.log
            .iter()
            .filter(|l| l.starts_with(prefix))
            .cloned()
            .collect()
    }

    fn highest_modseq(&self, path: &str) -> u64 {
        let mailbox = self.mailboxes.iter().find(|m| m.path == path).unwrap();
        let messages = mailbox.messages.iter().map(|m| m.modseq);
        let vanished = mailbox.vanished.iter().map(|v| v.1);
        messages.chain(vanished).max().unwrap_or(1)
    }
}

pub struct FakeImap {
    pub address: SocketAddr,
    pub server: Arc<Mutex<Server>>,
}

impl FakeImap {
    pub async fn start(mode: Mode, tls: &Tls, capabilities: &[&str]) -> Self {
        let server = Arc::new(Mutex::new(Server {
            capabilities: capabilities.iter().map(|c| c.to_string()).collect(),
            auth: vec!["AUTH=PLAIN".into(), "AUTH=XOAUTH2".into(), "SASL-IR".into()],
            greeting: "* OK fake IMAP ready".into(),
            mailboxes: Vec::new(),
            modseq: 1,
            log: Vec::new(),
            failures: Vec::new(),
            connections: 0,
            open: 0,
            most_open: 0,
            sent: 0,
            pause: None,
            offer_starttls: true,
            search_omits_empty: false,
            inject_after_starttls: None,
            noise: Vec::new(),
            idle_noise: Vec::new(),
            list_literals: false,
            status_partial: false,
            status_modseq: false,
            stale_status: Vec::new(),
            alpn: Vec::new(),
        }));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let acceptor = TlsAcceptor::from(tls.server.clone());
        let shared = server.clone();
        tokio::spawn(async move {
            loop {
                let Ok((tcp, _)) = listener.accept().await else {
                    return;
                };
                let (server, acceptor) = (shared.clone(), acceptor.clone());
                tokio::spawn(async move {
                    server.lock().unwrap().connections += 1;
                    match mode {
                        Mode::Tls => {
                            if let Ok(tls) = acceptor.accept(tcp).await {
                                let _open = Open::new(&server);
                                let alpn = tls.get_ref().1.alpn_protocol().map(<[u8]>::to_vec);
                                server.lock().unwrap().alpn.push(alpn);
                                serve(tls, server, Stage::Implicit).await;
                            }
                        }
                        Mode::StartTls => {
                            let _open = Open::new(&server);
                            if let Some(tcp) = serve(tcp, server.clone(), Stage::Plain).await
                                && let Ok(tls) = acceptor.accept(tcp).await
                            {
                                let alpn = tls.get_ref().1.alpn_protocol().map(<[u8]>::to_vec);
                                server.lock().unwrap().alpn.push(alpn);
                                serve(tls, server, Stage::Upgraded).await;
                            }
                        }
                    }
                });
            }
        });
        Self { address, server }
    }

    pub fn lock(&self) -> std::sync::MutexGuard<'_, Server> {
        self.server.lock().unwrap()
    }
}

/// One open connection in [`Server::open`] while it lives.
struct Open(Arc<Mutex<Server>>);

impl Open {
    fn new(server: &Arc<Mutex<Server>>) -> Self {
        let mut s = server.lock().unwrap();
        s.open += 1;
        s.most_open = s.most_open.max(s.open);
        Self(server.clone())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // A test that panicked while it held the lock must not panic here too.
        if let Ok(mut s) = self.0.lock() {
            s.open -= 1;
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Atom(String),
    Str(Vec<u8>),
    List(Vec<Tok>),
}

impl Tok {
    fn text(&self) -> String {
        match self {
            Tok::Atom(a) => a.clone(),
            Tok::Str(s) => String::from_utf8_lossy(s).into_owned(),
            Tok::List(l) => format!(
                "({})",
                l.iter().map(Tok::text).collect::<Vec<_>>().join(" ")
            ),
        }
    }
}

/// Where a connection is: TLS from the start, plain before STARTTLS, or TLS after it.
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Implicit,
    Plain,
    Upgraded,
}

struct Conn {
    stage: Stage,
    selected: Option<String>,
    authenticated: bool,
    qresync: bool,
}

/// What the loop does after an answer.
enum Next {
    Continue,
    Close,
    StartTls,
}

/// Serves one connection. Returns the stream when a plain connection asks for STARTTLS.
async fn serve<S>(stream: S, server: Arc<Mutex<Server>>, stage: Stage) -> Option<S>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut io = BufReader::new(stream);
    let mut conn = Conn {
        stage,
        selected: None,
        authenticated: false,
        qresync: false,
    };
    if stage != Stage::Upgraded {
        let greeting = server.lock().unwrap().greeting.clone();
        write(&mut io, &format!("{greeting}\r\n")).await;
        if greeting.starts_with("* BYE") {
            return None;
        }
    }
    loop {
        let line = read_command(&mut io).await?;
        let toks = tokenize(&line);
        let Some(Tok::Atom(tag)) = toks.first().cloned() else {
            return None;
        };
        let args = &toks[1..];
        let logged = args.iter().map(Tok::text).collect::<Vec<_>>().join(" ");
        let pause = {
            let mut server = server.lock().unwrap();
            if server
                .pause
                .as_ref()
                .is_some_and(|(prefix, _)| logged.starts_with(prefix))
            {
                server.pause.take()
            } else {
                None
            }
        };
        if let Some((_, release)) = pause {
            let _ = release.await;
        }
        let planned = {
            let mut server = server.lock().unwrap();
            server.log.push(logged.clone());
            let upper = logged.to_uppercase();
            let i = server
                .failures
                .iter()
                .position(|(c, _, _)| upper.starts_with(&c.to_uppercase()));
            match i {
                Some(i) if server.failures[i].1 > 0 => {
                    server.failures[i].1 -= 1;
                    None
                }
                Some(i) => Some(server.failures.remove(i).2),
                None => None,
            }
        };
        if let Some(answer) = planned {
            if answer.starts_with("* BYE") {
                write(&mut io, &format!("{answer}\r\n")).await;
                return None;
            }
            write(&mut io, &format!("{tag} {answer}\r\n")).await;
            continue;
        }
        if word(args, 0) == "IDLE"
            && let Some(path) = conn.selected.clone()
        {
            let count = || {
                let server = server.lock().unwrap();
                let mailbox = server.mailboxes.iter().find(|m| m.path == path);
                mailbox.map_or(0, |m| m.messages.len())
            };
            let noise: String = (server.lock().unwrap().idle_noise.iter())
                .map(|n| format!("{n}\r\n"))
                .collect();
            write(&mut io, &format!("+ idling\r\n{noise}* 1 EXISTS\r\n")).await;
            // A message added while IDLE runs is announced, as a real server does.
            let mut known = count();
            let tick = std::time::Duration::from_millis(20);
            loop {
                match tokio::time::timeout(tick, io.fill_buf()).await {
                    Ok(Ok(bytes)) if !bytes.is_empty() => break,
                    Ok(_) => return None,
                    Err(_) => {
                        let now = count();
                        if now != known {
                            known = now;
                            write(&mut io, &format!("* {now} EXISTS\r\n")).await;
                        }
                    }
                }
            }
            if read_command(&mut io).await?.as_slice() != b"DONE\r\n" {
                return None;
            }
            write(&mut io, &format!("{tag} OK idle ended\r\n")).await;
            continue;
        }
        if word(args, 0) == "AUTHENTICATE" {
            let out = authenticate(&mut io, &mut conn, &tag, args).await?;
            write(&mut io, &out).await;
            continue;
        }
        let (out, next, noise) = {
            let mut server = server.lock().unwrap();
            let (out, next) = handle(&mut server, &mut conn, &tag, args);
            let noise: String = server.noise.iter().map(|n| format!("{n}\r\n")).collect();
            (out, next, noise)
        };
        let out = match next {
            Next::Continue => format!("{noise}{out}"),
            _ => out,
        };
        let out = match (&next, server.lock().unwrap().inject_after_starttls.clone()) {
            (Next::StartTls, Some(injected)) => format!("{out}{injected}"),
            _ => out,
        };
        server.lock().unwrap().sent += out.len();
        write(&mut io, &out).await;
        match next {
            Next::Continue => {}
            Next::Close => return None,
            Next::StartTls => return Some(io.into_inner()),
        }
    }
}

/// The OAUTHBEARER failure challenge of RFC 7628 3.2.2, before base64.
pub const BEARER_FAILURE: &str = r#"{"status":"invalid_token","scope":"urn:ietf:params:oauth:scope:mail","openid-configuration":"https://auth.example.com/.well-known/openid-configuration"}"#;

/// An OAUTHBEARER initial response (RFC 7628 3.1) for [`USER`] and [`TOKEN`], with the host
/// and port the client connects to.
pub fn is_oauthbearer(decoded: &str) -> bool {
    let Some(rest) = decoded.strip_prefix(&format!("n,a={USER},\x01host=")) else {
        return false;
    };
    let Some((host, rest)) = rest.split_once("\x01port=") else {
        return false;
    };
    let Some((port, rest)) = rest.split_once('\x01') else {
        return false;
    };
    !host.is_empty()
        && port.parse::<u16>().is_ok()
        && rest == format!("auth=Bearer {TOKEN}\x01\x01")
}

/// AUTHENTICATE PLAIN, LOGIN, XOAUTH2 or OAUTHBEARER, with or without an initial response. A failed
/// XOAUTH2 sends an error challenge first, as Gmail does; a failed OAUTHBEARER sends the RFC
/// 7628 challenge with `openid-configuration`, as Fastmail does, and wants `%x01` back.
async fn authenticate<S>(
    io: &mut BufReader<S>,
    conn: &mut Conn,
    tag: &str,
    args: &[Tok],
) -> Option<String>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mechanism = word(args, 1);
    if mechanism == "LOGIN" {
        if args.len() > 2 {
            return Some(format!("{tag} BAD LOGIN takes no initial response\r\n"));
        }
        let mut answers = Vec::new();
        for challenge in ["VXNlcm5hbWU6", "UGFzc3dvcmQ6"] {
            write(io, &format!("+ {challenge}\r\n")).await;
            let line = read_line(io).await?;
            answers.push(BASE64.decode(line.trim_end()).unwrap_or_default());
        }
        conn.authenticated = answers == [USER.as_bytes(), PASSWORD.as_bytes()];
        return Some(if conn.authenticated {
            format!("{tag} OK signed in\r\n")
        } else {
            format!("{tag} NO [AUTHENTICATIONFAILED] Invalid credentials\r\n")
        });
    }
    let encoded = match args.get(2) {
        Some(t) => t.text(),
        None => {
            write(io, "+ \r\n").await;
            read_line(io).await?.trim_end().to_owned()
        }
    };
    let decoded = BASE64.decode(encoded.as_bytes()).unwrap_or_default();
    let decoded = String::from_utf8_lossy(&decoded).into_owned();
    let ok = match mechanism.as_str() {
        "PLAIN" => decoded == format!("\0{USER}\0{PASSWORD}"),
        "XOAUTH2" => decoded == format!("user={USER}\x01auth=Bearer {TOKEN}\x01\x01"),
        "OAUTHBEARER" => is_oauthbearer(&decoded),
        _ => return Some(format!("{tag} NO unknown mechanism\r\n")),
    };
    if ok {
        conn.authenticated = true;
        return Some(format!("{tag} OK signed in\r\n"));
    }
    if mechanism == "XOAUTH2" {
        write(io, "+ eyJzdGF0dXMiOiI0MDEifQ==\r\n").await;
        read_line(io).await?;
    }
    if mechanism == "OAUTHBEARER" {
        write(io, &format!("+ {}\r\n", BASE64.encode(BEARER_FAILURE))).await;
        if read_line(io).await?.trim_end() != "AQ==" {
            return Some(format!("{tag} BAD the failure challenge wants %x01\r\n"));
        }
    }
    Some(format!(
        "{tag} NO [AUTHENTICATIONFAILED] Invalid credentials\r\n"
    ))
}

fn handle(server: &mut Server, conn: &mut Conn, tag: &str, args: &[Tok]) -> (String, Next) {
    let ok = |text: &str| format!("{tag} OK {text}\r\n");
    let mut out = String::new();
    let command = word(args, 0);
    let command = if command == "UID" {
        format!("UID {}", word(args, 1))
    } else {
        command
    };
    let rest = if command.starts_with("UID ") {
        &args[2..]
    } else {
        &args[1..]
    };
    match command.as_str() {
        "CAPABILITY" => {
            let mut caps = vec!["IMAP4rev1".to_owned()];
            if conn.authenticated {
                caps.extend(server.capabilities.iter().cloned());
            } else {
                if conn.stage == Stage::Plain && server.offer_starttls {
                    caps.push("STARTTLS".into());
                }
                caps.extend(server.auth.iter().cloned());
            }
            out += &format!("* CAPABILITY {}\r\n", caps.join(" "));
            out += &ok("done");
        }
        "STARTTLS" if conn.stage == Stage::Plain => return (ok("begin TLS"), Next::StartTls),
        "LOGIN" => {
            if rest.first().map(Tok::text).as_deref() == Some(USER)
                && rest.get(1).map(Tok::text).as_deref() == Some(PASSWORD)
            {
                conn.authenticated = true;
                out += &ok("signed in");
            } else {
                out += &format!("{tag} NO [AUTHENTICATIONFAILED] Invalid credentials\r\n");
            }
        }
        "LOGOUT" => return (format!("* BYE bye\r\n{}", ok("done")), Next::Close),
        "NOOP" => out += &ok("done"),
        _ if !conn.authenticated => out += &format!("{tag} BAD sign in first\r\n"),
        "ENABLE" => {
            if server.capabilities.iter().any(|c| c == "QRESYNC") {
                conn.qresync = true;
                out += "* ENABLED QRESYNC\r\n";
            }
            out += &ok("enabled");
        }
        "LIST" => {
            for m in &server.mailboxes {
                let name = if server.list_literals {
                    format!("{{{}}}\r\n{}", m.path.len(), m.path)
                } else {
                    format!("\"{}\"", m.path.replace('\\', "\\\\").replace('"', "\\\""))
                };
                out += &format!("* LIST ({}) \"/\" {name}\r\n", m.attributes.join(" "));
            }
            out += &ok("listed");
        }
        "STATUS" => {
            let path = rest[0].text();
            let asked: Vec<String> = match rest.get(1) {
                Some(Tok::List(items)) => items.iter().map(Tok::text).collect(),
                _ => Vec::new(),
            };
            let highest = server
                .mailboxes
                .iter()
                .any(|m| m.path == path)
                .then(|| server.highest_modseq(&path));
            match server.mailboxes.iter().find(|m| m.path == path) {
                Some(m) => {
                    let (uidnext, messages) = server
                        .stale_status
                        .iter()
                        .find(|(p, ..)| *p == path)
                        .map_or((m.uidnext, m.messages.len()), |&(_, n, c)| (n, c));
                    let mut items = Vec::new();
                    for item in &asked {
                        match item.to_ascii_uppercase().as_str() {
                            "UIDVALIDITY" => items.push(format!("UIDVALIDITY {}", m.uidvalidity)),
                            "UIDNEXT" if !server.status_partial => {
                                items.push(format!("UIDNEXT {uidnext}"))
                            }
                            "MESSAGES" if !server.status_partial => {
                                items.push(format!("MESSAGES {messages}"))
                            }
                            _ => {}
                        }
                    }
                    if server.status_modseq {
                        items.push(format!("HIGHESTMODSEQ {}", highest.unwrap()));
                    }
                    out += &format!("* STATUS \"{path}\" ({})\r\n", items.join(" "));
                    out += &ok("status");
                }
                None => out += &format!("{tag} NO [NONEXISTENT] no mailbox\r\n"),
            }
        }
        "SELECT" | "EXAMINE" => {
            let path = rest[0].text();
            let condstore = server.capabilities.iter().any(|c| c == "CONDSTORE");
            let highest = server
                .mailboxes
                .iter()
                .any(|m| m.path == path)
                .then(|| server.highest_modseq(&path));
            match server.mailboxes.iter().find(|m| m.path == path) {
                Some(m) => {
                    out += "* FLAGS (\\Seen \\Flagged \\Answered \\Draft \\Deleted)\r\n";
                    out += &format!("* {} EXISTS\r\n", m.messages.len());
                    out += &format!("* OK [UIDVALIDITY {}] valid\r\n", m.uidvalidity);
                    out += &format!("* OK [UIDNEXT {}] next\r\n", m.uidnext);
                    if condstore {
                        out += &format!("* OK [HIGHESTMODSEQ {}] modseq\r\n", highest.unwrap());
                    }
                    conn.selected = Some(path);
                    out += &ok(if command == "EXAMINE" {
                        "[READ-ONLY] done"
                    } else {
                        "[READ-WRITE] done"
                    });
                }
                None => {
                    conn.selected = None;
                    out += &format!("{tag} NO [NONEXISTENT] no mailbox\r\n");
                }
            }
        }
        "APPEND" => {
            let path = rest[0].text();
            let flags: Vec<String> = match &rest[1] {
                Tok::List(l) => l.iter().map(Tok::text).collect(),
                _ => Vec::new(),
            };
            let Some(Tok::Str(raw)) = rest.last() else {
                return (format!("{tag} BAD no message\r\n"), Next::Continue);
            };
            if server.mailboxes.iter().any(|m| m.path == path) {
                let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
                let raw = String::from_utf8(raw.clone())
                    .unwrap()
                    .replace("\r\n", "\n");
                let uid = server.append(&path, &raw, "11-Nov-2026 09:00:00 +0000", &flags);
                if server.capabilities.iter().any(|cap| cap == "UIDPLUS") {
                    let epoch = server.mailbox(&path).uidvalidity;
                    out += &ok(&format!("[APPENDUID {epoch} {uid}] appended"));
                } else {
                    out += &ok("appended");
                }
            } else {
                out += &format!("{tag} NO [TRYCREATE] no such mailbox\r\n");
            }
        }
        _ if conn.selected.is_none() => out += &format!("{tag} BAD select a mailbox first\r\n"),
        "UID FETCH" => out += &fetch(server, conn, tag, rest),
        "UID SEARCH" => {
            let path = conn.selected.clone().unwrap();
            let mailbox = server.mailbox(&path);
            let max = mailbox.messages.iter().map(|m| m.uid).max().unwrap_or(0);
            let uids: Vec<String> = mailbox
                .messages
                .iter()
                .filter(|m| search_all(rest, m, max))
                .map(|m| m.uid.to_string())
                .collect();
            if !(uids.is_empty() && server.search_omits_empty) {
                out += &format!("* SEARCH {}\r\n", uids.join(" "))
                    .replace("SEARCH \r\n", "SEARCH\r\n");
            }
            out += &ok("searched");
        }
        "UID STORE" => {
            let path = conn.selected.clone().unwrap();
            let set = rest[0].text();
            let change = rest[1].text().to_uppercase();
            let flags: Vec<String> = match &rest[2] {
                Tok::List(l) => l.iter().map(Tok::text).collect(),
                t => vec![t.text()],
            };
            server.modseq += 1;
            let modseq = server.modseq;
            let mailbox = server.mailbox(&path);
            let max = mailbox.messages.iter().map(|m| m.uid).max().unwrap_or(0);
            for m in mailbox
                .messages
                .iter_mut()
                .filter(|m| in_set(&set, m.uid, max))
            {
                let target = if change.ends_with("X-GM-LABELS") {
                    &mut m.gmail.as_mut().expect("Gmail attributes").labels
                } else {
                    &mut m.flags
                };
                for f in &flags {
                    if change.starts_with('+') {
                        target.insert(f.clone());
                    } else if change.starts_with('-') {
                        target.remove(f);
                    }
                }
                m.modseq = modseq;
            }
            out += &ok("stored");
        }
        "UID COPY" | "UID MOVE" => {
            let path = conn.selected.clone().unwrap();
            let set = rest[0].text();
            let target = rest[1].text();
            if !server.mailboxes.iter().any(|m| m.path == target) {
                out += &format!("{tag} NO [TRYCREATE] no such mailbox\r\n");
            } else {
                let mailbox = server.mailbox(&path);
                let max = mailbox.messages.iter().map(|m| m.uid).max().unwrap_or(0);
                let uids: Vec<u32> = mailbox
                    .messages
                    .iter()
                    .filter(|m| in_set(&set, m.uid, max))
                    .map(|m| m.uid)
                    .collect();
                let new: Vec<u32> = uids
                    .iter()
                    .map(|&uid| server.copy(&path, uid, &target))
                    .collect();
                // UIDPLUS: COPYUID in the tagged OK of COPY, in an untagged OK before the
                // expunges of MOVE (RFC 4315, RFC 6851).
                let list = |u: &[u32]| u.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
                let copyuid = (server.capabilities.iter().any(|c| c == "UIDPLUS")
                    && !uids.is_empty())
                .then(|| {
                    let validity = server.mailbox(&target).uidvalidity;
                    format!("[COPYUID {validity} {} {}]", list(&uids), list(&new))
                });
                if command == "UID MOVE" {
                    if let Some(code) = &copyuid {
                        out += &format!("* OK {code} moved\r\n");
                    }
                    out += &expunge(server, conn, &path, &uids);
                    out += &ok("done");
                } else {
                    out += &ok(&format!("{} done", copyuid.unwrap_or_default()));
                }
            }
        }
        "UID EXPUNGE" | "EXPUNGE" => {
            let path = conn.selected.clone().unwrap();
            let set = rest.first().map(Tok::text);
            let mailbox = server.mailbox(&path);
            let max = mailbox.messages.iter().map(|m| m.uid).max().unwrap_or(0);
            let uids: Vec<u32> = mailbox
                .messages
                .iter()
                .filter(|m| m.flags.contains("\\Deleted"))
                .filter(|m| set.as_deref().is_none_or(|s| in_set(s, m.uid, max)))
                .map(|m| m.uid)
                .collect();
            out += &expunge(server, conn, &path, &uids);
            out += &ok("expunged");
        }
        _ => out += &format!("{tag} BAD unknown command\r\n"),
    }
    (out, Next::Continue)
}

fn expunge(server: &mut Server, conn: &Conn, path: &str, uids: &[u32]) -> String {
    let mut out = String::new();
    for &uid in uids {
        let seq = server
            .mailbox(path)
            .messages
            .iter()
            .position(|m| m.uid == uid)
            .unwrap()
            + 1;
        server.expunge(path, uid);
        if !conn.qresync {
            out += &format!("* {seq} EXPUNGE\r\n");
        }
    }
    if conn.qresync && !uids.is_empty() {
        let list: Vec<String> = uids.iter().map(u32::to_string).collect();
        out += &format!("* VANISHED {}\r\n", list.join(","));
    }
    out
}

fn fetch(server: &mut Server, conn: &Conn, tag: &str, args: &[Tok]) -> String {
    let path = conn.selected.clone().unwrap();
    let set = args[0].text();
    let items: Vec<String> = match &args[1] {
        Tok::List(l) => l.iter().map(Tok::text).collect(),
        t => vec![t.text()],
    };
    let mut changed_since = None;
    let mut vanished = false;
    if let Some(Tok::List(modifiers)) = args.get(2) {
        for (i, m) in modifiers.iter().enumerate() {
            match m.text().to_uppercase().as_str() {
                "CHANGEDSINCE" => changed_since = modifiers[i + 1].text().parse::<u64>().ok(),
                "VANISHED" => vanished = true,
                _ => {}
            }
        }
    }
    let condstore = server.capabilities.iter().any(|c| c == "CONDSTORE");
    let mailbox = server.mailbox(&path);
    let max = mailbox.messages.iter().map(|m| m.uid).max().unwrap_or(0);
    let mut out = String::new();
    if vanished && let Some(since) = changed_since {
        let gone: Vec<String> = mailbox
            .vanished
            .iter()
            .filter(|(uid, modseq)| *modseq > since && in_set(&set, *uid, u32::MAX))
            .map(|(uid, _)| uid.to_string())
            .collect();
        if !gone.is_empty() {
            out += &format!("* VANISHED (EARLIER) {}\r\n", gone.join(","));
        }
    }
    for (i, m) in mailbox.messages.iter().enumerate() {
        if !in_set(&set, m.uid, max) || changed_since.is_some_and(|s| m.modseq <= s) {
            continue;
        }
        let mut parts = vec![format!("UID {}", m.uid)];
        for item in &items {
            let upper = item.to_uppercase();
            match upper.as_str() {
                "UID" => {}
                "X-GM-MSGID" => parts.push(format!("X-GM-MSGID {}", m.gmail.as_ref().unwrap().id)),
                "X-GM-THRID" => {
                    parts.push(format!("X-GM-THRID {}", m.gmail.as_ref().unwrap().thread))
                }
                "X-GM-LABELS" => {
                    let labels = m
                        .gmail
                        .as_ref()
                        .unwrap()
                        .labels
                        .iter()
                        .map(|l| format!("{l:?}"))
                        .collect::<Vec<_>>();
                    parts.push(format!("X-GM-LABELS ({})", labels.join(" ")));
                }
                "FLAGS" => {
                    let flags: Vec<&str> = m.flags.iter().map(String::as_str).collect();
                    parts.push(format!("FLAGS ({})", flags.join(" ")));
                }
                "INTERNALDATE" => parts.push(format!("INTERNALDATE \"{}\"", m.date)),
                "BODYSTRUCTURE" => {
                    if let Some(s) = &m.structure {
                        parts.push(format!("BODYSTRUCTURE {s}"));
                    }
                }
                "BODY.PEEK[]" if !m.hide_body => parts.push(literal("BODY[]", &m.raw)),
                "BODY.PEEK[HEADER]" if !m.hide_body => {
                    let end = m
                        .raw
                        .windows(4)
                        .position(|w| w == b"\r\n\r\n")
                        .map_or(m.raw.len(), |p| p + 4);
                    parts.push(literal("BODY[HEADER]", &m.raw[..end]));
                }
                "RFC822.SIZE" => {
                    let size = m.size.unwrap_or(m.raw.len() as u64);
                    parts.push(format!("RFC822.SIZE {size}"));
                }
                "BODY.PEEK[HEADER.FIELDS (MESSAGE-ID)]" => {
                    let header = header_field(&m.raw, "Message-ID");
                    parts.push(literal("BODY[HEADER.FIELDS (MESSAGE-ID)]", &header));
                }
                // A draft mirror's look: the Message-ID and the revision header.
                _ if upper.starts_with("BODY.PEEK[HEADER.FIELDS (MESSAGE-ID ") => {
                    let name =
                        &upper["BODY.PEEK[HEADER.FIELDS (MESSAGE-ID ".len()..upper.len() - 2];
                    let mut head = header_field(&m.raw, "Message-ID");
                    head.truncate(head.len() - 2);
                    head.extend(header_field(&m.raw, name));
                    parts.push(literal(
                        &format!("BODY[HEADER.FIELDS (MESSAGE-ID {name})]"),
                        &head,
                    ));
                }
                _ if upper.starts_with("BODY.PEEK[") => {
                    let section = &item["BODY.PEEK[".len()..item.len() - 1];
                    if let Some((_, data)) = m.parts.iter().find(|(p, _)| p == section) {
                        parts.push(literal(&format!("BODY[{section}]"), data));
                    }
                }
                _ => {}
            }
        }
        if condstore {
            parts.push(format!("MODSEQ ({})", m.modseq));
        }
        out += &format!("* {} FETCH ({})\r\n", i + 1, parts.join(" "));
    }
    out + &format!("{tag} OK fetched\r\n")
}

/// A literal in a text answer. Test bodies are UTF-8, so the answer stays a string.
fn literal(name: &str, data: &[u8]) -> String {
    format!(
        "{name} {{{}}}\r\n{}",
        data.len(),
        String::from_utf8_lossy(data)
    )
}

/// The raw field with its continuation lines, and the empty line that ends a header answer.
fn header_field(raw: &[u8], name: &str) -> Vec<u8> {
    let text = String::from_utf8_lossy(raw);
    let head = text.split("\r\n\r\n").next().unwrap_or_default();
    let mut out = String::new();
    let mut inside = false;
    for line in head.split("\r\n") {
        if line.starts_with([' ', '\t']) {
            if inside {
                out += line;
                out += "\r\n";
            }
            continue;
        }
        inside = line
            .split_once(':')
            .is_some_and(|(n, _)| n.eq_ignore_ascii_case(name));
        if inside {
            out += line;
            out += "\r\n";
        }
    }
    out += "\r\n";
    out.into_bytes()
}

/// Search keys, all of which must hold: ALL, UID <set>, HEADER <field> <text>, OR, NOT.
fn search_all(keys: &[Tok], m: &Message, max: u32) -> bool {
    let mut i = 0;
    while i < keys.len() {
        if !search_key(keys, &mut i, m, max) {
            return false;
        }
    }
    true
}

fn search_key(keys: &[Tok], i: &mut usize, m: &Message, max: u32) -> bool {
    let key = keys[*i].clone();
    *i += 1;
    match key {
        Tok::List(list) => search_all(&list, m, max),
        t => match t.text().to_uppercase().as_str() {
            "ALL" => true,
            "UNDELETED" => !m.flags.contains("\\Deleted"),
            "TEXT" => {
                let needle = keys[*i].text().to_lowercase();
                *i += 1;
                String::from_utf8_lossy(&m.raw)
                    .to_lowercase()
                    .contains(&needle)
            }
            "X-GM-RAW" => {
                let query = keys[*i].text();
                *i += 1;
                let matches_word = |word: &str| {
                    let negative = word.starts_with('-');
                    let positive = word.trim_start_matches('-');
                    let matched = if positive == "in:anywhere" {
                        true
                    } else if let Some(role) = positive.strip_prefix("in:") {
                        m.gmail.as_ref().is_some_and(|g| {
                            g.labels
                                .iter()
                                .any(|l| l.trim_start_matches('\\').eq_ignore_ascii_case(role))
                        })
                    } else if let Some(label) = positive.strip_prefix("label:") {
                        m.gmail
                            .as_ref()
                            .is_some_and(|g| g.labels.contains(label.trim_matches('"')))
                    } else {
                        String::from_utf8_lossy(&m.raw)
                            .to_lowercase()
                            .contains(&positive.trim_matches('"').to_lowercase())
                    };
                    matched != negative
                };
                let mut words = query.split_whitespace();
                let mut found = true;
                while let Some(word) = words.next() {
                    if let Some(first) = word.strip_prefix('{') {
                        let mut any = matches_word(first);
                        for word in words.by_ref() {
                            any |= matches_word(word.trim_end_matches('}'));
                            if word.ends_with('}') {
                                break;
                            }
                        }
                        found &= any;
                    } else {
                        found &= matches_word(word);
                    }
                }
                found
            }
            "X-GM-MSGID" => {
                let id = keys[*i].text().parse::<u64>().unwrap();
                *i += 1;
                m.gmail.as_ref().is_some_and(|g| g.id == id)
            }
            "UID" => {
                let set = keys[*i].text();
                *i += 1;
                in_set(&set, m.uid, max)
            }
            "SINCE" => {
                let date = |text: &str| {
                    let mut fields = text.split_whitespace().next().unwrap().split('-');
                    let day = fields.next().unwrap().parse::<u8>().unwrap();
                    let month = fields.next().unwrap().to_ascii_lowercase();
                    let month = [
                        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct",
                        "nov", "dec",
                    ]
                    .iter()
                    .position(|m| *m == month)
                    .unwrap();
                    let year = fields.next().unwrap().parse::<i32>().unwrap();
                    (year, month, day)
                };
                let cutoff = keys[*i].text();
                *i += 1;
                date(&m.date) >= date(&cutoff)
            }
            "HEADER" => {
                let (field, value) = (keys[*i].text(), keys[*i + 1].text());
                *i += 2;
                let header = String::from_utf8_lossy(&header_field(&m.raw, &field)).to_lowercase();
                header.contains(&value.to_lowercase())
            }
            "OR" => {
                let a = search_key(keys, i, m, max);
                let b = search_key(keys, i, m, max);
                a || b
            }
            "NOT" => !search_key(keys, i, m, max),
            other => panic!("the fake server does not know the search key {other}"),
        },
    }
}

/// A UID set with `*` as the highest UID; `n:*` with `*` under `n` is `*:n` (RFC 3501).
fn in_set(set: &str, uid: u32, max: u32) -> bool {
    set.split(',').any(|item| {
        let value = |s: &str| if s == "*" { max } else { s.parse().unwrap() };
        match item.split_once(':') {
            Some((a, b)) => {
                let (a, b) = (value(a), value(b));
                (a.min(b)..=a.max(b)).contains(&uid)
            }
            None => value(item) == uid,
        }
    })
}

fn word(args: &[Tok], i: usize) -> String {
    args.get(i)
        .map(Tok::text)
        .unwrap_or_default()
        .to_uppercase()
}

async fn write<S: AsyncRead + AsyncWrite + Unpin>(io: &mut BufReader<S>, text: &str) {
    let _ = io.get_mut().write_all(text.as_bytes()).await;
    let _ = io.get_mut().flush().await;
}

async fn read_line<S: AsyncRead + AsyncWrite + Unpin>(io: &mut BufReader<S>) -> Option<String> {
    let mut line = String::new();
    match io.read_line(&mut line).await {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(line),
    }
}

/// A command line with its literals: `{n}` at a line end gets a continuation, then n bytes.
async fn read_command<S: AsyncRead + AsyncWrite + Unpin>(io: &mut BufReader<S>) -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    loop {
        let start = buf.len();
        if io.read_until(b'\n', &mut buf).await.ok()? == 0 {
            return None;
        }
        let line = String::from_utf8_lossy(&buf[start..]).trim_end().to_owned();
        let Some(open) = line.ends_with('}').then(|| line.rfind('{')).flatten() else {
            return Some(buf);
        };
        let len: usize = line[open + 1..line.len() - 1]
            .trim_end_matches('+')
            .parse()
            .ok()?;
        write(io, "+ go ahead\r\n").await;
        let old = buf.len();
        buf.resize(old + len, 0);
        io.read_exact(&mut buf[old..]).await.ok()?;
    }
}

fn tokenize(line: &[u8]) -> Vec<Tok> {
    tokens(line, &mut 0)
}

fn tokens(s: &[u8], i: &mut usize) -> Vec<Tok> {
    let mut out = Vec::new();
    while *i < s.len() {
        match s[*i] {
            b' ' | b'\r' | b'\n' => *i += 1,
            b')' => {
                *i += 1;
                return out;
            }
            b'(' => {
                *i += 1;
                out.push(Tok::List(tokens(s, i)));
            }
            b'"' => {
                *i += 1;
                let mut value = Vec::new();
                while s[*i] != b'"' {
                    if s[*i] == b'\\' {
                        *i += 1;
                    }
                    value.push(s[*i]);
                    *i += 1;
                }
                *i += 1;
                out.push(Tok::Str(value));
            }
            b'{' => {
                let close = *i + s[*i..].iter().position(|&b| b == b'}').unwrap();
                let len: usize = String::from_utf8_lossy(&s[*i + 1..close])
                    .trim_end_matches('+')
                    .parse()
                    .unwrap();
                let start = close + 3;
                out.push(Tok::Str(s[start..start + len].to_vec()));
                *i = start + len;
            }
            _ => {
                let start = *i;
                let mut depth = 0;
                while *i < s.len() {
                    match s[*i] {
                        b'[' => depth += 1,
                        b']' => depth -= 1,
                        b' ' | b'(' | b')' | b'\r' | b'\n' if depth == 0 => break,
                        _ => {}
                    }
                    *i += 1;
                }
                out.push(Tok::Atom(
                    String::from_utf8_lossy(&s[start..*i]).into_owned(),
                ));
            }
        }
    }
    out
}
