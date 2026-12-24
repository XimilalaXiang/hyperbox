//! What the receiving server checked: SPF, DKIM and DMARC from its `Authentication-Results`
//! (RFC 8601), and the addresses a person compares.
//!
//! A sender can write that field too, so a field counts only when the receiving server wrote it:
//! it has the authserv-id that the provider documents, or it is above the `Received` field in
//! which that server got the message from outside, where nobody else could write.

use mail_parser::{Addr, MessageParser};

use super::path::{Hop, Path};
use crate::headers::{fields, values};
use crate::imip::{Check, Results, aligned};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Fail,
    /// The domain has no rule, or the message no signature.
    Missing,
    /// The server could not finish the check, or its answer is not clear.
    Unsure,
    /// The server wrote no result.
    #[default]
    Unchecked,
}

/// One check.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Checked {
    pub outcome: Outcome,
    /// The word of the server: `softfail`.
    pub result: String,
    /// The domain it is about: of the envelope sender, of the signature, of From.
    pub domain: String,
    /// The technical line: `d=example.com s=s1 a=rsa-sha256`.
    pub detail: String,
}

/// What the checks say together about the From address.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Verdict {
    /// The domain in From is proven.
    Proven,
    /// The domain in From says that such mail is not its own.
    Failed,
    /// Nothing proves the domain, and nothing speaks against it.
    #[default]
    Unproven,
    /// The receiving server wrote no results.
    NoResults,
}

/// How the Reply-To address compares with From.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReplyTo {
    #[default]
    NotSet,
    Same,
    OtherDomain,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Checks {
    pub verdict: Verdict,
    /// The server that wrote the results; empty when it did not name itself.
    pub server: String,
    /// Where its field starts in the source.
    pub at: Option<usize>,
    pub spf: Checked,
    pub dkim: Checked,
    pub dmarc: Checked,
    /// What the From domain asks for mail that fails: `reject`, `quarantine`, `none`.
    pub policy: String,
    pub from_name: String,
    pub from: String,
    pub reply_to: String,
    pub reply: ReplyTo,
}

impl Checks {
    pub fn from_domain(&self) -> &str {
        domain(&self.from)
    }
}

fn domain(address: &str) -> &str {
    address.rsplit_once('@').map_or("", |(_, d)| d)
}

pub(super) fn read(raw: &[u8], authserv: Option<&str>, path: &Path) -> Checks {
    let mut out = Checks::default();
    let Some(m) = MessageParser::default().parse_headers(raw) else {
        out.verdict = Verdict::NoResults;
        return out;
    };
    let address = |a: Option<&Addr>| {
        (a.and_then(|a| a.address.as_deref()).unwrap_or_default())
            .trim()
            .to_lowercase()
    };
    let from: Vec<&Addr> = m.from().map(|l| l.iter().collect()).unwrap_or_default();
    out.from = address(from.first().copied());
    out.from_name = (from.first())
        .and_then(|a| a.name.as_deref())
        .unwrap_or_default()
        .trim()
        .to_owned();
    out.reply_to = address(m.reply_to().and_then(|l| l.first()));
    let domain = out.from_domain().to_owned();
    out.reply = if out.reply_to.is_empty() {
        ReplyTo::NotSet
    } else if same_owner(self::domain(&out.reply_to), &domain) {
        ReplyTo::Same
    } else {
        ReplyTo::OtherDomain
    };

    let trusted = trusted(raw, authserv, path);
    let Some((at, server, checks, text)) = trusted else {
        out.verdict = Verdict::NoResults;
        return out;
    };
    out.at = Some(at);
    out.server = server;
    let arrival = path.arrival();
    out.spf = spf(&checks, arrival);
    out.dkim = dkim(raw, &checks, &domain);
    out.dmarc = dmarc(&checks, &domain);
    out.policy = policy(&text);
    if !out.policy.is_empty() && !out.dmarc.detail.is_empty() {
        out.dmarc.detail = format!("p={} {}", out.policy, out.dmarc.detail);
    }
    // Two From addresses prove nothing: the reader shows only one of them.
    let one = from.len() == 1 && !domain.is_empty();
    let proven = one
        && match out.dmarc.outcome {
            Outcome::Pass => out.dmarc.domain == domain,
            Outcome::Fail => false,
            _ => {
                out.dkim.outcome == Outcome::Pass && aligned(&domain, &out.dkim.domain)
                    || out.spf.outcome == Outcome::Pass && aligned(&domain, &out.spf.domain)
            }
        };
    out.verdict = if proven {
        Verdict::Proven
    } else if out.dmarc.outcome == Outcome::Fail
        // Forwarded personal mail often has a "softfail": only a clear "fail" speaks against From.
        || out.spf.result == "fail"
            && out.dmarc.outcome != Outcome::Pass
            && out.dkim.outcome != Outcome::Pass
    {
        Verdict::Failed
    } else {
        Verdict::Unproven
    };
    out
}

/// Whether two domains look like one owner's: one is in the other, or they share a parent that is
/// longer than a public suffix. Only for the note beside Reply to, never for the verdict.
fn same_owner(a: &str, b: &str) -> bool {
    let parent = |d: &str| {
        let mut labels: Vec<&str> = d.rsplit('.').take(3).collect();
        // "co.uk", "com.eg": the owner's name is the third label.
        let short = labels.len() > 2 && labels[1].len() <= 3;
        labels.truncate(if short { 3 } else { 2 });
        labels.join(".")
    };
    !a.is_empty() && !b.is_empty() && (aligned(a, b) || aligned(b, a) || parent(a) == parent(b))
}

type Trusted = (usize, String, Vec<Check>, String);

/// The results that the receiving server wrote: where they are, its name, the results, their text.
fn trusted(raw: &[u8], authserv: Option<&str>, path: &Path) -> Option<Trusted> {
    let found: Vec<(usize, String)> = fields(raw)
        .into_iter()
        .filter(|(n, _)| {
            (raw[n.clone()].trim_ascii()).eq_ignore_ascii_case(b"Authentication-Results")
        })
        .map(|(n, f)| {
            let text = String::from_utf8_lossy(&raw[n.end + 1..f.end]).to_lowercase();
            (f.start, text)
        })
        .collect();
    if let Some(id) = authserv
        && let Some((at, text)) = found
            .iter()
            .find(|(_, text)| Results::read(text).authserv.as_deref() == Some(id))
    {
        let results = Results::read(text);
        return Some((*at, id.to_owned(), results.checks, text.clone()));
    }
    // Some servers write one field for each check: all of theirs count, the first result of each.
    let arrival = path.arrival()?.at;
    let mut own = found.into_iter().filter(|(at, _)| *at < arrival);
    let (at, mut text) = own.next()?;
    let first = Results::read(&text);
    let mut checks = first.checks;
    for (_, more) in own {
        checks.extend(Results::read(&more).checks);
        text.push_str(&more);
    }
    let server = first
        .authserv
        .unwrap_or_else(|| path.arrival().map(|h| h.by.clone()).unwrap_or_default());
    Some((at, server, checks, text))
}

fn outcome(result: &str) -> Outcome {
    match result {
        "pass" => Outcome::Pass,
        "fail" | "softfail" | "hardfail" | "policy" => Outcome::Fail,
        "none" => Outcome::Missing,
        _ => Outcome::Unsure,
    }
}

fn of<'a>(checks: &'a [Check], method: &str) -> Option<&'a Check> {
    checks.iter().find(|c| c.method == method)
}

fn prop<'a>(check: &'a Check, name: &str) -> &'a str {
    (check.props.iter())
        .find(|(k, _)| k == name)
        .map_or("", |(_, v)| v)
}

fn spf(checks: &[Check], arrival: Option<&Hop>) -> Checked {
    let Some(check) = of(checks, "spf") else {
        return Checked::default();
    };
    let sender = match prop(check, "smtp.mailfrom") {
        "" => prop(check, "smtp.helo"),
        s => s,
    };
    let mut detail = sender.to_owned();
    if let Some(ip) = arrival.and_then(|h| h.ip) {
        detail = format!("{detail} from {ip}").trim_start().to_owned();
    }
    Checked {
        outcome: outcome(&check.result),
        result: check.result.clone(),
        domain: sender.rsplit('@').next().unwrap_or_default().to_owned(),
        detail,
    }
}

fn dkim(raw: &[u8], checks: &[Check], from: &str) -> Checked {
    let signer = |c: &Check| match prop(c, "header.d") {
        "" => domain(prop(c, "header.i")).to_owned(),
        d => d.to_owned(),
    };
    // Of several signatures: one of the From domain that passed, else any that passed, else the
    // first.
    let all = || checks.iter().filter(|c| c.method == "dkim");
    let Some(check) = all()
        .find(|c| c.result == "pass" && aligned(from, &signer(c)))
        .or_else(|| all().find(|c| c.result == "pass"))
        .or_else(|| all().next())
    else {
        return Checked::default();
    };
    let signer = signer(check);
    let selector = prop(check, "header.s");
    let algorithm = values(raw, "DKIM-Signature").iter().find_map(|v| {
        let tag = |name: &str| {
            v.split(';')
                .filter_map(|t| t.split_once('='))
                .find(|(k, _)| k.trim() == name)
                .map(|(_, v)| v.trim().to_ascii_lowercase())
        };
        let its = tag("d").as_deref() == Some(signer.as_str())
            && (selector.is_empty() || tag("s").as_deref() == Some(selector));
        its.then(|| tag("a")).flatten()
    });
    let mut detail = Vec::new();
    if signer.is_empty() {
        detail.push(format!("dkim={}", check.result));
    } else {
        detail.push(format!("d={signer}"));
    }
    if !selector.is_empty() {
        detail.push(format!("s={selector}"));
    }
    if let Some(a) = algorithm {
        detail.push(format!("a={a}"));
    }
    Checked {
        outcome: outcome(&check.result),
        result: check.result.clone(),
        domain: signer,
        detail: detail.join(" "),
    }
}

fn dmarc(checks: &[Check], from: &str) -> Checked {
    let Some(check) = of(checks, "dmarc") else {
        return Checked::default();
    };
    let domain = match prop(check, "header.from") {
        "" => from,
        d => d,
    };
    Checked {
        // "bestguesspass": the domain has no DMARC rule, and Microsoft guesses one.
        outcome: match check.result.as_str() {
            "bestguesspass" => Outcome::Missing,
            r => outcome(r),
        },
        result: check.result.clone(),
        domain: domain.to_owned(),
        detail: format!("header.from={domain}"),
    }
}

/// The policy that servers write in a comment beside the DMARC result: `(p=reject sp=…)`.
fn policy(text: &str) -> String {
    let Some(rest) = text.split("dmarc=").nth(1) else {
        return String::new();
    };
    let rest = rest.split(';').next().unwrap_or_default();
    rest.split(|c: char| c.is_whitespace() || "(),".contains(c))
        .filter_map(|w| w.strip_prefix("p=").or_else(|| w.strip_prefix("policy=")))
        .find(|p| ["none", "quarantine", "reject"].contains(p))
        .unwrap_or_default()
        .to_owned()
}
