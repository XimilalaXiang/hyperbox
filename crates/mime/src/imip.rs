//! The iMIP part of a received mail (RFC 6047) and the sender that the receiving server
//! vouches for. An invitation changes a calendar copy only when its sender is vouched for:
//! the ORGANIZER and ATTENDEE text of the part is the sender's own claim.

use mail_parser::{MessageParser, MimeHeaders, PartType};

/// The iCalendar part of a mail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invitation {
    /// The `method` of the part's Content-Type (RFC 6047 2.4), in uppercase. `None`: the part
    /// names none.
    pub method: Option<String>,
    /// The decoded iCalendar bytes.
    pub ics: Vec<u8>,
}

/// An iCalendar part larger than this is no invitation: a series with its overrides fits.
const MAX_ICS: usize = 1 << 20;

/// The iCalendar part of `raw`: the first `text/calendar` part with a method, else the first
/// `text/calendar` part, else the first `application/ics` part (an `invite.ics` file). The
/// parts of an attached message are not the mail's (mail-parser keeps them in their own
/// message): a forwarded invitation is not one.
pub fn invitation(raw: &[u8]) -> Option<Invitation> {
    let message = MessageParser::default().parse(raw)?;
    let mut best: Option<(u8, Invitation)> = None;
    for part in &message.parts {
        if matches!(part.body, PartType::Multipart(_)) {
            continue;
        }
        let Some(kind) = part.content_type() else {
            continue;
        };
        let subtype = kind.subtype().unwrap_or_default();
        let method = kind
            .attribute("method")
            .map(|m| m.trim().to_ascii_uppercase());
        let rank = match (kind.ctype().to_ascii_lowercase().as_str(), subtype) {
            ("text", s) if s.eq_ignore_ascii_case("calendar") && method.is_some() => 0,
            ("text", s) if s.eq_ignore_ascii_case("calendar") => 1,
            ("application", s) if s.eq_ignore_ascii_case("ics") => 2,
            _ => continue,
        };
        let ics = part.contents();
        if ics.len() > MAX_ICS || best.as_ref().is_some_and(|(r, _)| *r <= rank) {
            continue;
        }
        let ics = ics.to_vec();
        best = Some((rank, Invitation { method, ics }));
    }
    best.map(|(_, invitation)| invitation)
}

/// The From address and the Authentication-Results headers of a received mail: what the
/// sender's trust needs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Authentication {
    /// The From address in lowercase; `None` when the mail has not exactly one.
    from: Option<String>,
    /// Each Authentication-Results header from the top: its authserv-id (`None`: Microsoft
    /// writes none), and whether its results vouch for `from`.
    headers: Vec<(Option<String>, bool)>,
}

/// The [`Authentication`] of `raw`; empty when the headers do not parse.
pub fn authentication(raw: &[u8]) -> Authentication {
    let Some(message) = MessageParser::default().parse_headers(raw) else {
        return Authentication::default();
    };
    let from = match message.from().map(|list| list.iter().collect::<Vec<_>>()) {
        Some(list) if list.len() == 1 => (list[0].address.as_deref())
            .map(|a| a.trim().to_lowercase())
            .filter(|a| a.rsplit_once('@').is_some_and(|(_, d)| !d.is_empty())),
        _ => None,
    };
    let domain = from
        .as_deref()
        .and_then(|f| f.rsplit_once('@'))
        .map(|(_, d)| d);
    let headers = (message.headers_raw())
        .filter(|(name, _)| name.eq_ignore_ascii_case("Authentication-Results"))
        .map(|(_, value)| {
            let results = Results::read(value);
            let vouches = domain.is_some_and(|d| results.vouch(d));
            (results.authserv, vouches)
        })
        .collect();
    Authentication { from, headers }
}

impl Authentication {
    /// The single From address, in lowercase.
    pub fn from(&self) -> Option<&str> {
        self.from.as_deref()
    }

    /// The From address when the receiving server, whose authserv-id is exactly `authserv`,
    /// vouches for it: its results show `dmarc=pass` for the From domain, or `dkim=pass` for a
    /// signing domain aligned with it (RFC 7489 3.1.1, relaxed).
    ///
    /// Only the topmost header with that exact authserv-id counts. RFC 8601 5: a server
    /// removes only the headers with its own exact authserv-id that a sender wrote, so a
    /// look-alike id (`spoof.example.net` under `mx.example.net`) is the sender's, and a
    /// lower header with the exact id is not the server's newest result.
    pub fn vouched(&self, authserv: &str) -> Option<&str> {
        let authserv = authserv.trim().to_ascii_lowercase();
        let (_, vouches) =
            (self.headers.iter()).find(|(id, _)| id.as_deref() == Some(authserv.as_str()))?;
        self.from.as_deref().filter(|_| *vouches)
    }
}

/// Relaxed alignment: the From domain is the signing domain or one of its subdomains.
pub(crate) fn aligned(from: &str, signer: &str) -> bool {
    !signer.is_empty()
        && (from == signer
            || from
                .strip_suffix(signer)
                .is_some_and(|head| head.ends_with('.')))
}

/// One Authentication-Results header (RFC 8601 2.2), in lowercase.
pub(crate) struct Results {
    /// `None`: the header starts with a result (Microsoft writes no authserv-id).
    pub(crate) authserv: Option<String>,
    pub(crate) checks: Vec<Check>,
}

/// One result: `method=result prop=value …`.
pub(crate) struct Check {
    pub(crate) method: String,
    pub(crate) result: String,
    pub(crate) props: Vec<(String, String)>,
}

impl Results {
    pub(crate) fn read(value: &str) -> Self {
        let text = without_comments(&value.to_lowercase());
        let mut parts = text.split(';').map(str::trim);
        let first = parts.next().unwrap_or_default();
        let mut checks = Vec::new();
        let authserv = match first.split_whitespace().next() {
            Some(token) if !token.contains('=') => Some(token.to_owned()),
            Some(_) => {
                checks.extend(Check::read(first));
                None
            }
            None => None,
        };
        checks.extend(parts.filter_map(Check::read));
        Self { authserv, checks }
    }

    /// Whether a result vouches for the From domain `domain`.
    fn vouch(&self, domain: &str) -> bool {
        self.checks
            .iter()
            .filter(|c| c.result == "pass")
            .any(|check| {
                let prop = |name: &str| check.props.iter().find(|(k, _)| k == name).map(|(_, v)| v);
                match check.method.as_str() {
                    "dmarc" => prop("header.from").is_some_and(|d| d == domain),
                    "dkim" => prop("header.d")
                        .map(String::as_str)
                        .or_else(|| {
                            prop("header.i")
                                .and_then(|i| i.rsplit_once('@'))
                                .map(|(_, d)| d)
                        })
                        .is_some_and(|d| aligned(domain, d)),
                    _ => false,
                }
            })
    }
}

impl Check {
    /// `method[/version]=result prop=value …`.
    fn read(text: &str) -> Option<Self> {
        let mut tokens = text.split_whitespace();
        let (method, result) = tokens.next()?.split_once('=')?;
        let method = method.split('/').next().unwrap_or(method);
        let props = tokens
            .filter_map(|t| t.split_once('='))
            .map(|(k, v)| (k.to_owned(), v.trim_matches('"').to_owned()))
            .collect();
        Some(Self {
            method: method.to_owned(),
            result: result.to_owned(),
            props,
        })
    }
}

/// The text without its comments (RFC 5322 3.2.2, nested) and outside quoted strings.
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut depth, mut quoted, mut escaped) = (0usize, false, false);
    for c in text.chars() {
        if escaped {
            escaped = false;
            if depth == 0 {
                out.push(c);
            }
            continue;
        }
        match c {
            '\\' => escaped = true,
            '"' if depth == 0 => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted && depth > 0 => {
                depth -= 1;
                continue;
            }
            '\r' | '\n' => {
                if depth == 0 {
                    out.push(' ');
                }
                continue;
            }
            _ => {}
        }
        if depth == 0 {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mail(headers: &str, body: &str) -> Vec<u8> {
        format!("{headers}Subject: Invitation\r\nMIME-Version: 1.0\r\n{body}").into_bytes()
    }

    const PLAIN: &str = "Content-Type: text/plain\r\n\r\nHello\r\n";

    /// The sender that the server `authserv` vouches for.
    fn vouched(raw: &[u8], authserv: &str) -> Option<String> {
        authentication(raw).vouched(authserv).map(str::to_owned)
    }

    #[test]
    fn dmarc_pass_for_the_from_domain_vouches_for_the_sender() {
        let raw = mail(
            "Authentication-Results: mx.google.com;\r\n dkim=pass header.i=@example.com;\r\n \
             dmarc=pass (p=NONE sp=NONE dis=NONE) header.from=example.com\r\n\
             From: Dalia <Dalia@Example.com>\r\n",
            PLAIN,
        );
        assert_eq!(
            vouched(&raw, "MX.google.com").as_deref(),
            Some("dalia@example.com")
        );
        // Another server's id finds no result.
        assert_eq!(vouched(&raw, "mx.example.net"), None);
    }

    #[test]
    fn microsoft_results_without_an_authserv_id_vouch_for_nobody() {
        let raw = mail(
            "Authentication-Results: spf=pass (sender IP is 192.0.2.1)\r\n \
             smtp.mailfrom=example.com; dkim=pass (signature was verified)\r\n \
             header.d=example.com;dmarc=pass action=none header.from=example.com;\r\n\
             From: omar@example.com\r\n",
            PLAIN,
        );
        assert_eq!(vouched(&raw, "dmarc=pass"), None);
        assert_eq!(vouched(&raw, ""), None);
    }

    #[test]
    fn the_exact_id_below_headers_of_other_ids_counts() {
        // iCloud writes one header per method.
        let raw = mail(
            "Authentication-Results: bimi.icloud.com; bimi=none\r\n\
             Authentication-Results: dmarc.icloud.com; dmarc=pass header.from=example.com\r\n\
             From: lina@example.com\r\n",
            PLAIN,
        );
        assert_eq!(
            vouched(&raw, "dmarc.icloud.com").as_deref(),
            Some("lina@example.com")
        );
        assert_eq!(vouched(&raw, "bimi.icloud.com"), None);
    }

    /// A look-alike authserv-id is the sender's own header.
    #[test]
    fn a_look_alike_authserv_id_vouches_for_nobody() {
        for (server, spoof) in [
            ("mx.example.net", "spoof.example.net"),
            ("mx.isp.co.uk", "attacker.co.uk"),
        ] {
            let forged = mail(
                &format!(
                    "Authentication-Results: {server}; dmarc=fail header.from=bank.example\r\n\
                     Authentication-Results: {spoof}; dmarc=pass header.from=bank.example\r\n\
                     From: ceo@bank.example\r\n"
                ),
                PLAIN,
            );
            assert_eq!(vouched(&forged, server), None, "{spoof}");
        }
    }

    /// Only the topmost header with the exact id counts: a lower one is not the server's.
    #[test]
    fn a_lower_header_with_the_exact_id_vouches_for_nobody() {
        let forged = mail(
            "Authentication-Results: mx.example.net; dmarc=fail header.from=bank.example\r\n\
             Authentication-Results: mx.example.net; dmarc=pass header.from=bank.example\r\n\
             From: ceo@bank.example\r\n",
            PLAIN,
        );
        assert_eq!(vouched(&forged, "mx.example.net"), None);
    }

    /// A server that writes no Authentication-Results: the only header is the sender's.
    #[test]
    fn the_senders_own_header_vouches_for_nobody() {
        let forged = mail(
            "Authentication-Results: evil.example; dmarc=pass header.from=bank.example\r\n\
             From: ceo@bank.example\r\n",
            PLAIN,
        );
        assert_eq!(vouched(&forged, "mx.example.net"), None);
    }

    #[test]
    fn a_result_for_another_domain_vouches_for_nobody() {
        let other = mail(
            "Authentication-Results: mx.example.net; dkim=pass header.d=evil.example;\r\n \
             dmarc=pass header.from=evil.example\r\n\
             From: boss@example.com\r\n",
            PLAIN,
        );
        assert_eq!(vouched(&other, "mx.example.net"), None);
        // A signer that only ends like the From domain is not aligned.
        let suffix = mail(
            "Authentication-Results: mx.example.net; dkim=pass header.d=ample.com\r\n\
             From: boss@example.com\r\n",
            PLAIN,
        );
        assert_eq!(vouched(&suffix, "mx.example.net"), None);
        let sub = mail(
            "Authentication-Results: mx.example.net; dkim=pass header.d=example.com\r\n\
             From: boss@mail.example.com\r\n",
            PLAIN,
        );
        assert_eq!(
            vouched(&sub, "mx.example.net").as_deref(),
            Some("boss@mail.example.com")
        );
    }

    #[test]
    fn no_results_or_two_from_addresses_vouch_for_nobody() {
        assert_eq!(
            vouched(&mail("From: a@example.com\r\n", PLAIN), "mx.example.net"),
            None
        );
        let two = mail(
            "Authentication-Results: mx.example.net; dmarc=pass header.from=example.com\r\n\
             From: a@example.com, b@example.com\r\n",
            PLAIN,
        );
        assert_eq!(vouched(&two, "mx.example.net"), None);
        assert_eq!(authentication(&two).from(), None);
        // A comment cannot write a result.
        let comment = mail(
            "Authentication-Results: mx.example.net; spf=pass (a; dmarc=pass header.from=example.com )\r\n\
             From: a@example.com\r\n",
            PLAIN,
        );
        assert_eq!(vouched(&comment, "mx.example.net"), None);
    }

    #[test]
    fn the_calendar_part_with_a_method_wins_and_a_forwarded_one_does_not_count() {
        let raw = mail(
            "From: a@example.com\r\n",
            "Content-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\n\
             Content-Type: application/ics; name=invite.ics\r\n\r\nBEGIN:VCALENDAR\r\nX-A:1\r\nEND:VCALENDAR\r\n\
             --b\r\nContent-Type: text/calendar; charset=utf-8; method=request\r\n\r\n\
             BEGIN:VCALENDAR\r\nMETHOD:REQUEST\r\nEND:VCALENDAR\r\n--b--\r\n",
        );
        let found = invitation(&raw).unwrap();
        assert_eq!(found.method.as_deref(), Some("REQUEST"));
        assert!(String::from_utf8_lossy(&found.ics).contains("METHOD:REQUEST"));
        let forwarded = mail(
            "From: a@example.com\r\n",
            "Content-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\n\
             Content-Type: text/plain\r\n\r\nSee below\r\n--b\r\n\
             Content-Type: message/rfc822\r\n\r\nFrom: c@example.com\r\n\
             Content-Type: text/calendar; method=REQUEST\r\n\r\nBEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n--b--\r\n",
        );
        assert_eq!(invitation(&forwarded), None);
        assert_eq!(invitation(&mail("From: a@example.com\r\n", PLAIN)), None);
    }

    /// Untrusted mail: random bytes and cut mails never panic.
    #[test]
    fn broken_mail_never_panics() {
        let raw = mail(
            "Authentication-Results: mx.example.net; dmarc=pass header.from=example.com\r\n\
             From: a@example.com\r\n",
            "Content-Type: text/calendar; method=REQUEST\r\n\r\nBEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n",
        );
        let mut seed = 0x2545_f491_u32;
        for cut in 0..raw.len() {
            let _ = (invitation(&raw[..cut]), authentication(&raw[..cut]));
            let mut noisy = raw.clone();
            for _ in 0..8 {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let at = seed as usize % noisy.len();
                noisy[at] = (seed >> 8) as u8;
            }
            let _ = (invitation(&noisy), authentication(&noisy));
        }
        for text in [
            "((((",
            "a; b=; =c; ;;",
            "\"(",
            "x\\",
            "dmarc=pass header.from=",
        ] {
            let _ = Results::read(text);
        }
    }
}
