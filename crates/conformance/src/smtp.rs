//! A small SMTP submission server for tests: it records each accepted message with its
//! envelope, and can refuse a recipient or answer busy.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

use crate::imap::{PASSWORD, TOKEN, USER};
use crate::servers::Mode;
use crate::tls::Tls;

#[derive(Debug, Default, Clone)]
pub struct Delivery {
    pub from: String,
    pub to: Vec<String>,
    /// The DATA without dot-stuffing and without the final dot.
    pub data: Vec<u8>,
    pub mail_command: String,
}

#[derive(Default)]
pub struct Server {
    pub delivered: Vec<Delivery>,
    /// Hold the first authenticated envelope before DATA.
    pub envelope_gate: Option<Arc<tokio::sync::Notify>>,
    pub drop_after_delivery: bool,
    /// Refuse DATA after the final dot, before accepting it.
    pub refuse_data: Option<String>,
    /// RCPT TO for this address gets 550.
    pub refuse: Option<String>,
    /// RCPT TO for this address gets 251: not local, the server forwards it.
    pub forward: Option<String>,
    /// Replaces the greeting, such as `421 busy`.
    pub greeting: Option<String>,
    /// AUTH mechanisms in EHLO.
    pub mechanisms: String,
    pub log: Vec<String>,
    /// STARTTLS is in EHLO on a plain connection.
    pub offer_starttls: bool,
    /// Sent right after the STARTTLS answer, before the TLS handshake.
    pub inject_after_starttls: Option<String>,
    /// 8BITMIME is in EHLO.
    pub eight_bit: bool,
    /// Every AUTH gets 535, as for a wrong password.
    pub refuse_sign_in: bool,
    /// AUTH PLAIN gets this reply, whatever the password; LOGIN works.
    pub plain_reply: Option<String>,
    /// Every AUTH gets this reply instead, such as Microsoft's `535 5.7.139` when the tenant
    /// turned SMTP AUTH off.
    pub sign_in_reply: Option<String>,
    /// The ALPN protocol of each TLS connection.
    pub alpn: Vec<Option<Vec<u8>>>,
}

pub struct FakeSmtp {
    pub address: SocketAddr,
    pub server: Arc<Mutex<Server>>,
}

impl FakeSmtp {
    pub async fn start(mode: Mode, tls: &Tls) -> Self {
        let server = Arc::new(Mutex::new(Server {
            mechanisms: "PLAIN LOGIN XOAUTH2".into(),
            offer_starttls: true,
            eight_bit: true,
            ..Server::default()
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
                    match mode {
                        Mode::Tls => {
                            if let Ok(tls) = acceptor.accept(tcp).await {
                                let alpn = tls.get_ref().1.alpn_protocol().map(<[u8]>::to_vec);
                                server.lock().unwrap().alpn.push(alpn);
                                serve(tls, server, true, false).await;
                            }
                        }
                        Mode::StartTls => {
                            if let Some(tcp) = serve(tcp, server.clone(), true, true).await
                                && let Ok(tls) = acceptor.accept(tcp).await
                            {
                                let alpn = tls.get_ref().1.alpn_protocol().map(<[u8]>::to_vec);
                                server.lock().unwrap().alpn.push(alpn);
                                serve(tls, server, false, false).await;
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

/// Serves one connection. Returns the stream when a plain connection asks for STARTTLS.
async fn serve<S>(stream: S, server: Arc<Mutex<Server>>, greet: bool, plain: bool) -> Option<S>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut io = BufReader::new(stream);
    if greet {
        let greeting = server.lock().unwrap().greeting.clone();
        let greeting = greeting.unwrap_or_else(|| "220 fake ESMTP".into());
        write(&mut io, &greeting).await;
        if !greeting.starts_with("220") {
            return None;
        }
    }
    let mut delivery = Delivery::default();
    let mut signed_in = false;
    loop {
        let line = read_line(&mut io).await?;
        server.lock().unwrap().log.push(line.clone());
        let upper = line.to_uppercase();
        if upper.starts_with("EHLO") {
            let (mechanisms, starttls, eight_bit) = {
                let s = server.lock().unwrap();
                (s.mechanisms.clone(), s.offer_starttls, s.eight_bit)
            };
            let mut lines = vec!["250-fake.example.com".to_owned()];
            if plain && starttls {
                lines.push("250-STARTTLS".into());
            }
            lines.push(format!("250-AUTH {mechanisms}"));
            if eight_bit {
                lines.push("250-8BITMIME".into());
            }
            lines.push("250 SIZE 10000000".into());
            write(&mut io, &lines.join("\r\n")).await;
        } else if upper == "STARTTLS" && plain {
            let injected = server.lock().unwrap().inject_after_starttls.clone();
            match injected {
                Some(extra) => write(&mut io, &format!("220 go ahead\r\n{extra}")).await,
                None => write(&mut io, "220 go ahead").await,
            }
            return Some(io.into_inner());
        } else if let Some(rest) = upper.strip_prefix("AUTH ") {
            let words: Vec<&str> = line[5..].split(' ').collect();
            let ok = match rest.split(' ').next().unwrap_or_default() {
                "PLAIN" => {
                    let refusal = server.lock().unwrap().plain_reply.clone();
                    if let Some(refusal) = refusal {
                        write(&mut io, &refusal).await;
                        continue;
                    }
                    decode(words.get(1)) == format!("\0{USER}\0{PASSWORD}")
                }
                "XOAUTH2" => {
                    let ok = decode(words.get(1))
                        == format!("user={USER}\x01auth=Bearer {TOKEN}\x01\x01");
                    if !ok {
                        write(&mut io, "334 eyJzdGF0dXMiOiI0MDEifQ==").await;
                        read_line(&mut io).await?;
                    }
                    ok
                }
                "OAUTHBEARER" => {
                    let ok = crate::imap::is_oauthbearer(&decode(words.get(1)));
                    if !ok {
                        let challenge = BASE64.encode(crate::imap::BEARER_FAILURE);
                        write(&mut io, &format!("334 {challenge}")).await;
                        if read_line(&mut io).await?.trim_end() != "AQ==" {
                            write(&mut io, "501 5.5.2 the failure challenge wants %x01").await;
                            continue;
                        }
                    }
                    ok
                }
                "LOGIN" => {
                    write(&mut io, "334 VXNlcm5hbWU6").await;
                    let user = decode(Some(&read_line(&mut io).await?.as_str()));
                    write(&mut io, "334 UGFzc3dvcmQ6").await;
                    let password = decode(Some(&read_line(&mut io).await?.as_str()));
                    user == USER && password == PASSWORD
                }
                _ => false,
            };
            let (refused, reply) = {
                let s = server.lock().unwrap();
                (s.refuse_sign_in, s.sign_in_reply.clone())
            };
            let ok = ok && !refused && reply.is_none();
            signed_in = ok;
            let reply = match reply {
                Some(reply) => reply,
                None if ok => "235 ok".into(),
                None => "535 5.7.8 bad credentials".into(),
            };
            write(&mut io, &reply).await;
        } else if upper.starts_with("MAIL FROM:") {
            if !signed_in {
                write(&mut io, "530 sign in first").await;
                continue;
            }
            let gate = server.lock().unwrap().envelope_gate.take();
            if let Some(gate) = gate {
                gate.notify_one();
                // The engine closes this connection when it stops.
                read_line(&mut io).await;
                return None;
            }
            delivery.from = between(&line, '<', '>');
            delivery.mail_command = line.clone();
            write(&mut io, "250 ok").await;
        } else if upper.starts_with("RCPT TO:") {
            let to = between(&line, '<', '>');
            if server.lock().unwrap().refuse.as_deref() == Some(to.as_str()) {
                write(&mut io, "550 5.1.1 no such user").await;
            } else if server.lock().unwrap().forward.as_deref() == Some(to.as_str()) {
                delivery.to.push(to);
                write(&mut io, "251 2.1.5 user not local; will forward").await;
            } else {
                delivery.to.push(to);
                write(&mut io, "250 ok").await;
            }
        } else if upper == "DATA" {
            write(&mut io, "354 go ahead").await;
            let mut data = Vec::new();
            loop {
                let mut raw = Vec::new();
                if io.read_until(b'\n', &mut raw).await.ok()? == 0 {
                    return None;
                }
                if raw == b".\r\n" {
                    break;
                }
                let raw = raw.strip_prefix(b".").unwrap_or(&raw);
                data.extend_from_slice(raw);
            }
            let refused = server.lock().unwrap().refuse_data.clone();
            if let Some(reply) = refused {
                write(&mut io, &reply).await;
                continue;
            }
            delivery.data = data;
            server
                .lock()
                .unwrap()
                .delivered
                .push(std::mem::take(&mut delivery));
            if server.lock().unwrap().drop_after_delivery {
                return None;
            }
            write(&mut io, "250 queued").await;
        } else if upper == "QUIT" {
            write(&mut io, "221 bye").await;
            return None;
        } else {
            write(&mut io, "502 unknown").await;
        }
    }
}

fn decode(word: Option<&&str>) -> String {
    let bytes = BASE64
        .decode(word.unwrap_or(&"").trim())
        .unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn between(text: &str, open: char, close: char) -> String {
    let start = text.find(open).map_or(0, |i| i + 1);
    let end = text[start..].find(close).map_or(text.len(), |i| start + i);
    text[start..end].to_owned()
}

async fn write<S: AsyncRead + AsyncWrite + Unpin>(io: &mut BufReader<S>, line: &str) {
    let _ = io
        .get_mut()
        .write_all(format!("{line}\r\n").as_bytes())
        .await;
    let _ = io.get_mut().flush().await;
}

async fn read_line<S: AsyncRead + Unpin>(io: &mut BufReader<S>) -> Option<String> {
    let mut line = String::new();
    match io.read_line(&mut line).await {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(line.trim_end().to_owned()),
    }
}
