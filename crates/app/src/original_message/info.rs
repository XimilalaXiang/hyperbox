//! What the View original window says about a message, as JSON for QML. The words are made in QML.

use hyperbox_mime::original::Original;
use hyperbox_mime::original::checks::{Checked, Outcome, ReplyTo, Verdict};
use hyperbox_mime::original::path::Link;
use serde::Serialize;
use serde_json::{Value, json};

/// A step this long, and at least half of the whole time, is the slow one.
const SLOW: i64 = 60;
/// A Date header further before the first server than this says nothing about the delivery.
const DATE_BEFORE: i64 = 24 * 3600;

pub(super) fn info(o: &Original, date: i64) -> Value {
    let parts: Vec<Value> = (o.parts.iter())
        .map(|p| {
            json!({
                "depth": p.depth,
                "multipart": p.multipart,
                "mime": p.mime,
                "contentType": p.content_type,
                "encoding": p.encoding,
                "disposition": p.disposition,
                "name": p.name,
                "size": p.size,
                "sent": p.body.len(),
                "shown": p.shown,
                "text": p.text,
                "at": p.header.start,
            })
        })
        .collect();
    let c = &o.checks;
    json!({
        "bytes": o.raw.len(),
        "lines": o.line_count,
        "parts": parts,
        "checks": {
            "verdict": match c.verdict {
                Verdict::Proven => "proven",
                Verdict::Failed => "failed",
                Verdict::Unproven => "unproven",
                Verdict::NoResults => "none",
            },
            "server": c.server,
            "at": c.at,
            "spf": check(&c.spf),
            "dkim": check(&c.dkim),
            "dmarc": check(&c.dmarc),
            "policy": c.policy,
            "fromName": c.from_name,
            "from": c.from,
            "fromDomain": c.from_domain(),
            "relay": o.path.arrival().map(|h| h.from.as_str()).unwrap_or_default(),
            "replyTo": c.reply_to,
            "reply": match c.reply {
                ReplyTo::NotSet => "notSet",
                ReplyTo::Same => "same",
                ReplyTo::OtherDomain => "other",
            },
        },
        "path": path(o, date),
    })
}

fn check(c: &Checked) -> Value {
    json!({
        "outcome": match c.outcome {
            Outcome::Pass => "pass",
            Outcome::Fail => "fail",
            Outcome::Missing => "missing",
            Outcome::Unsure => "unsure",
            Outcome::Unchecked => "unchecked",
        },
        "result": c.result,
        "domain": c.domain,
        "detail": c.detail,
    })
}

/// A dot on the timeline.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
struct Node {
    /// `origin` (the first server's client), `person` (a mail app that signed in), `server`,
    /// `inbox` (the end).
    kind: &'static str,
    name: String,
    ip: String,
    software: String,
    time: Option<i64>,
    /// `tls`, `plain`, or empty when the server did not say.
    link: &'static str,
    /// Of TLS: "1.3".
    version: String,
    /// The seconds from the node before; negative when the two clocks do not agree.
    gap: Option<i64>,
    /// The step to this node took most of the time.
    slow: bool,
    /// The receiving server wrote it.
    own: bool,
}

fn path(o: &Original, date: i64) -> Value {
    let hops = &o.path.hops;
    let mut nodes: Vec<Node> = Vec::new();
    let Some(first) = hops.first() else {
        return json!({ "nodes": nodes });
    };
    let ip = |i: usize| hops.get(i).and_then(|h| h.ip).map(|ip| ip.to_string());
    if !first.from.is_empty() || first.ip.is_some() {
        nodes.push(Node {
            kind: if first.submitted { "person" } else { "origin" },
            name: first.from.clone(),
            ip: ip(0).unwrap_or_default(),
            // The sender's own clock.
            time: (first.time).and_then(|t| (t - DATE_BEFORE..=t).contains(&date).then_some(date)),
            own: o.path.own == 0,
            ..Node::default()
        });
    }
    // The last step inside the receiving network is the delivery to the inbox.
    let steps = hops.len() - usize::from(hops.len() > o.path.own + 1);
    for (i, hop) in hops.iter().enumerate().take(steps) {
        let (link, version) = match &hop.link {
            Link::Tls(version) => ("tls", version.clone().unwrap_or_default()),
            Link::Plain => ("plain", String::new()),
            Link::Unknown => ("", String::new()),
        };
        nodes.push(Node {
            kind: "server",
            name: hop.by.clone(),
            ip: ip(i + 1).filter(|_| i < o.path.own).unwrap_or_default(),
            software: hop.software.clone(),
            time: hop.time,
            link,
            version,
            own: i >= o.path.own,
            ..Node::default()
        });
    }
    nodes.push(Node {
        kind: "inbox",
        time: hops.get(steps).and_then(|h| h.time),
        own: true,
        ..Node::default()
    });
    for i in 1..nodes.len() {
        nodes[i].gap = nodes[i].time.zip(nodes[i - 1].time).map(|(b, a)| b - a);
    }
    let times: Vec<i64> = nodes.iter().filter_map(|n| n.time).collect();
    let total = (times.first().zip(times.last()))
        .map(|(a, b)| b - a)
        .filter(|t| times.len() > 1 && *t >= 0);
    if let (Some(total), Some(slowest)) = (total, (1..nodes.len()).max_by_key(|&i| nodes[i].gap))
        && nodes[slowest]
            .gap
            .is_some_and(|g| g >= SLOW && g * 2 >= total)
    {
        nodes[slowest].slow = true;
    }
    json!({ "nodes": nodes, "total": total, "at": hops.last().map(|h| h.at) })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIL: &str = "Received: by 2001:db8::1 with SMTP id a;\r\n\tMon, 09 Nov 2026 23:41:06 -0800\r\n\
        Received: from out1.relay.example.net (out1.relay.example.net. [198.51.100.24])\r\n\
        \tby mx.google.com with ESMTPS id b (version=TLS1_3); Mon, 09 Nov 2026 23:41:05 -0800\r\n\
        Received: from smtp.studio.example.com (smtp.studio.example.com [203.0.113.8])\r\n\
        \tby out1.relay.example.net (Postfix) with ESMTPS id c; Tue, 10 Nov 2026 07:36:53 +0000\r\n\
        Received: from [192.0.2.14] by smtp.studio.example.com (Postfix) with ESMTPSA id d;\r\n\
        \tTue, 10 Nov 2026 07:36:51 +0000\r\n\
        From: Lina <lina@studio.example.com>\r\n\r\nHi\r\n";
    const SENT: i64 = 1_794_296_211;

    fn nodes(mail: &str, date: i64) -> (Value, Vec<Value>) {
        let o = Original::read(mail.into(), Some("mx.google.com"));
        let path = info(&o, date)["path"].clone();
        let nodes = path["nodes"].as_array().unwrap().clone();
        (path, nodes)
    }

    #[test]
    fn the_timeline_goes_from_the_sender_to_the_inbox() {
        let (path, nodes) = nodes(MAIL, SENT);
        let shown: Vec<_> = nodes
            .iter()
            .map(|n| {
                (
                    n["kind"].as_str().unwrap(),
                    n["name"].as_str().unwrap(),
                    n["ip"].as_str().unwrap(),
                    n["gap"].as_i64(),
                    n["slow"] == true,
                    n["own"] == true,
                )
            })
            .collect();
        assert_eq!(
            shown[0].0, "person",
            "a mail app that signed in is the first dot"
        );
        assert_eq!(
            shown[1..],
            [
                (
                    "server",
                    "smtp.studio.example.com",
                    "203.0.113.8",
                    Some(0),
                    false,
                    false
                ),
                (
                    "server",
                    "out1.relay.example.net",
                    "198.51.100.24",
                    Some(2),
                    false,
                    false
                ),
                ("server", "mx.google.com", "", Some(252), true, true),
                ("inbox", "", "", Some(1), false, true),
            ]
        );
        assert_eq!(path["total"], 255);
        assert_eq!(nodes[3]["version"], "1.3");
    }

    #[test]
    fn a_date_that_says_nothing_is_left_out() {
        for date in [0, SENT - 2 * DATE_BEFORE, SENT + 5] {
            let (path, nodes) = nodes(MAIL, date);
            assert_eq!(nodes[0]["time"], Value::Null, "{date}");
            assert_eq!(nodes[1]["gap"], Value::Null, "{date}");
            assert_eq!(path["total"], 255);
        }
    }

    #[test]
    fn clocks_that_do_not_agree_give_no_total() {
        let one = "Received: from a.example.com ([203.0.113.8]) by b.example.net;\r\n\
            \tTue, 10 Nov 2026 07:00:00 +0000\r\nReceived: from [192.0.2.1] by a.example.com;\r\n\
            \tTue, 10 Nov 2026 08:00:00 +0000\r\n\r\n";
        let (path, nodes) = nodes(one, 0);
        assert_eq!(path["total"], Value::Null);
        assert!(nodes.iter().any(|n| n["gap"] == -3600));
        assert!(nodes.iter().all(|n| n["slow"] == false));
        // One server that got it: the inbox has no time of its own.
        assert_eq!(nodes.last().unwrap()["kind"], "inbox");
        assert_eq!(nodes.last().unwrap()["time"], Value::Null);
    }

    #[test]
    fn a_message_that_no_server_moved_has_no_timeline() {
        assert!(nodes("From: a@example.com\r\n\r\nHi", 0).1.is_empty());
    }
}
