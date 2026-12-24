//! The delivery path: what each server wrote in its `Received` field (RFC 5321 4.4).
//!
//! Each server puts its field above the ones it got, so only the top ones are the word of the
//! receiving server; a sender can write any others.

use std::net::IpAddr;

use mail_parser::DateTime;

use crate::headers::fields;

/// How a server got the message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// Over TLS, with the version when the server wrote it ("1.3").
    Tls(Option<String>),
    /// Over the internet with no encryption that the server wrote.
    Plain,
    /// The field does not say, or the step is inside one network.
    Unknown,
}

/// One `Received` field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hop {
    /// The server or computer it came from, by its name in the DNS, else the name it gave.
    pub from: String,
    pub ip: Option<IpAddr>,
    /// The server that wrote the field.
    pub by: String,
    /// The mail software it names ("Postfix").
    pub software: String,
    /// A person's mail app gave the message to its server (RFC 3848: `ESMTPA`, `ESMTPSA`).
    pub submitted: bool,
    pub link: Link,
    /// When the server got it, in Unix seconds.
    pub time: Option<i64>,
    /// Where the field starts in the source.
    pub at: usize,
}

/// The way a message came, oldest step first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Path {
    pub hops: Vec<Hop>,
    /// The first of `hops` that the receiving server wrote. The ones before it are the claim of
    /// the servers of the sender.
    pub own: usize,
}

impl Path {
    /// The step in which the receiving server got the message from another network.
    pub fn arrival(&self) -> Option<&Hop> {
        self.hops.get(self.own)
    }
}

pub(super) fn read(raw: &[u8]) -> Path {
    let mut hops: Vec<Hop> = fields(raw)
        .into_iter()
        .filter(|(name, _)| {
            raw[name.clone()]
                .trim_ascii()
                .eq_ignore_ascii_case(b"Received")
        })
        .map(|(name, field)| hop(&raw[name.end + 1..field.end], field.start))
        .collect();
    // From the top: the steps inside the receiving network, then the arrival. The address in a
    // field is what its server saw, so a sender cannot make the arrival look like a step inside.
    let arrival = hops
        .iter()
        .position(|h| !h.inside())
        .unwrap_or(hops.len().saturating_sub(1));
    hops.reverse();
    Path {
        own: hops.len().saturating_sub(arrival + 1),
        hops,
    }
}

impl Hop {
    /// A step inside one network: it names no sender, or one with a private address.
    fn inside(&self) -> bool {
        match self.ip {
            Some(ip) => !public(ip),
            None => self.from.is_empty(),
        }
    }
}

/// Whether an address is on the internet: not loopback, private, link-local or shared.
fn public(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_unspecified()
                || (a == 100 && (64..128).contains(&b)))
        }
        IpAddr::V6(ip) => !(ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()),
    }
}

fn hop(value: &[u8], at: usize) -> Hop {
    let text = String::from_utf8_lossy(value);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let (words, date) = words(&text);
    // The word after a keyword, and the comments that follow it.
    let after = |key: &str| {
        let i = (words.iter())
            .position(|w| matches!(w, Word::Text(t) if t.eq_ignore_ascii_case(key)))?;
        let Word::Text(value) = words.get(i + 1)? else {
            return None;
        };
        let notes: Vec<&str> = words[i + 2..]
            .iter()
            .map_while(|w| match w {
                Word::Comment(c) => Some(c.as_str()),
                Word::Text(_) => None,
            })
            .collect();
        Some((value.as_str(), notes))
    };
    let (named, notes) = after("from").unwrap_or_default();
    // The name after "helo=" and the one before the comments are the other side's own words. Any
    // address on the internet in the field makes the step one from outside.
    let seen = notes.iter().flat_map(|n| n.split(' '));
    let addresses: Vec<IpAddr> = seen
        .filter(|w| !w.to_ascii_lowercase().starts_with("helo="))
        .chain([named])
        .chain(notes.iter().copied())
        .filter_map(address)
        .collect();
    let ip = (addresses.iter().find(|ip| public(**ip)))
        .or(addresses.first())
        .copied();
    // "(mail.example.com. [203.0.113.8])": the name that the server looked up, before the name
    // that the other side only said.
    let looked_up = notes.iter().find_map(|n| {
        n.split([' ', '@'])
            .map(|w| w.trim_end_matches('.'))
            .find(|w| host(w))
    });
    let from = match looked_up {
        Some(name) => name.to_owned(),
        None if named.starts_with('[') => String::new(),
        None => named.trim_end_matches('.').to_owned(),
    };
    let (by, by_notes) = after("by").unwrap_or_default();
    let software = by_notes
        .iter()
        .filter_map(|n| n.split_whitespace().next())
        .find(|w| w.len() < 24 && w.chars().all(|c| c.is_ascii_alphabetic()))
        .unwrap_or_default();
    let protocol = after("with")
        .map(|(p, _)| p.to_ascii_uppercase())
        .unwrap_or_default();
    let version = tls_version(&text);
    let secure = [
        "ESMTPS",
        "ESMTPSA",
        "UTF8SMTPS",
        "UTF8SMTPSA",
        "SMTPS",
        "LMTPS",
    ]
    .contains(&protocol.as_str());
    let link = if secure || version.is_some() {
        Link::Tls(version)
    } else if ["SMTP", "ESMTP", "ESMTPA", "UTF8SMTP", "UTF8SMTPA"].contains(&protocol.as_str())
        && ip.is_some_and(public)
    {
        Link::Plain
    } else {
        Link::Unknown
    };
    Hop {
        from: short(&from),
        ip,
        by: short(by.trim_end_matches('.')),
        software: software.to_owned(),
        submitted: protocol.ends_with("SMTPA") || protocol.ends_with("SMTPSA"),
        link,
        time: DateTime::parse_rfc822(&date)
            .filter(DateTime::is_valid)
            .map(|d| d.to_timestamp()),
        at,
    }
}

/// A host name is at most 253 characters: a longer one is no name.
fn short(name: &str) -> String {
    name.chars().take(253).collect()
}

/// `mail.example.com`, not a word or a number.
fn host(word: &str) -> bool {
    word.contains('.')
        && word.parse::<IpAddr>().is_err()
        && word.chars().any(|c| c.is_ascii_alphabetic())
        && (word.chars()).all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}

/// The IP address in a text: `[192.0.2.1]`, `[IPv6:2001:db8::1]`, `192.0.2.1`.
fn address(text: &str) -> Option<IpAddr> {
    text.split([' ', '[', ']', '(', ')', ',', '='])
        .find_map(|w| {
            let w = w
                .strip_prefix("IPv6:")
                .or_else(|| w.strip_prefix("ipv6:"))
                .unwrap_or(w);
            w.parse().ok()
        })
}

/// `version=TLS1_3`, `using TLSv1.3`: "1.3".
fn tls_version(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    lower.match_indices("tls").find_map(|(i, _)| {
        let rest = lower[i + 3..].trim_start_matches(['v', '_']);
        let mut digits = rest.chars();
        match (digits.next()?, digits.next()?, digits.next()?) {
            ('1', '.' | '_', d @ '0'..='3') => Some(format!("1.{d}")),
            _ => None,
        }
    })
}

enum Word {
    Text(String),
    Comment(String),
}

/// The words of a field and its comments, and what comes after its last semicolon: the date.
fn words(text: &str) -> (Vec<Word>, String) {
    let mut out = Vec::new();
    let mut date = String::new();
    let (mut word, mut depth) = (String::new(), 0usize);
    let mut in_date = false;
    for c in text.chars() {
        match c {
            '(' => {
                if depth == 0 && !word.is_empty() {
                    out.push(Word::Text(std::mem::take(&mut word)));
                } else if depth > 0 {
                    word.push(' ');
                }
                depth += 1;
            }
            ')' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    out.push(Word::Comment(std::mem::take(&mut word)));
                } else {
                    word.push(' ');
                }
            }
            ';' if depth == 0 => {
                in_date = true;
                date.clear();
            }
            _ if depth > 0 => word.push(c),
            _ if in_date => date.push(c),
            ' ' => {
                if !word.is_empty() {
                    out.push(Word::Text(std::mem::take(&mut word)));
                }
            }
            c => word.push(c),
        }
    }
    if !word.is_empty() {
        out.push(Word::Text(word));
    }
    (out, date.trim().to_owned())
}
