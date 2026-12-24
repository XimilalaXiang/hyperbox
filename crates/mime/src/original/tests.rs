use super::checks::{Outcome, ReplyTo, Verdict};
use super::lines::{Class, What};
use super::path::Link;
use super::*;

const MAIL: &str = r#"Delivered-To: you@example.com
Received: by 2001:db8:a05:6402::1 with SMTP id q18csp481203;
        Mon, 09 Nov 2026 23:41:06 -0800 (PST)
Received: from out1.relay.example.net (out1.relay.example.net. [198.51.100.24])
        by mx.google.com with ESMTPS id 4fbk29s1q7a.118.2026.11.09.23.41.05
        (version=TLS1_3 cipher=TLS_AES_256_GCM_SHA384 bits=256/256);
        Mon, 09 Nov 2026 23:41:05 -0800 (PST)
Authentication-Results: mx.google.com;
        dkim=pass header.i=@studio.example.com header.s=s1 header.b=Rk7wQ2xn;
        spf=pass (google.com: allowed) smtp.mailfrom=bounce@studio.example.com;
        dmarc=pass (p=REJECT sp=REJECT dis=NONE) header.from=studio.example.com
Received: from smtp.studio.example.com (smtp.studio.example.com [203.0.113.8])
        by out1.relay.example.net (Postfix) with ESMTPS id 8C41F2A0;
        Tue, 10 Nov 2026 07:36:53 +0000 (UTC)
Received: from [192.0.2.14] by smtp.studio.example.com (Postfix) with ESMTPSA id 2D7B10C4;
        Tue, 10 Nov 2026 07:36:51 +0000 (UTC)
DKIM-Signature: v=1; a=rsa-sha256; d=studio.example.com; s=s1; b=abc
From: Lina Haddad <lina@studio.example.com>
To: you@example.com
Subject: Re: "Flight" change=yes
MIME-Version: 1.0
Content-Type: multipart/mixed; boundary="=_mixed"

--=_mixed
Content-Type: multipart/alternative; boundary="=_alt"

--=_alt
Content-Type: text/plain; charset=utf-8
Content-Transfer-Encoding: quoted-printable

Hi! caf=C3=A9

--=_alt
Content-Type: text/html; charset=utf-8

<!-- a
comment --><p class="a
b">Hi <b>6pm</b></p>

--=_alt--

--=_mixed
Content-Type: application/pdf; name="plan.pdf"
Content-Disposition: attachment; filename="plan.pdf"
Content-Transfer-Encoding: base64

JVBERi0xLjcKJVBERi0xLjcKJVBERi0xLjcKJVBERi0xLjcK
JVBERi0xLjcKJVBERi0xLjcKJVBERi0xLjcKJVBERi0xLjcK
JVBERi0xLjcKJVBERi0xLjcKJVBERi0xLjcKJVBERi0xLjcK
JVBERi0xLjcKJVBERi0xLjcKJVBERi0xLjcKJVBERi0xLjcK
JVBERi0xLjcKJVBERi0xLjcKJVBERi0xLjcKJVBERi0xLjcK
JVBERi0xLjcKJVBERi0xLjcKJVBERi0xLjcKJVBERi0xLjcK
--=_mixed--
"#;

fn read(text: &str) -> Original {
    Original::read(
        text.replace('\n', "\r\n").into_bytes(),
        Some("mx.google.com"),
    )
}

/// The pieces of the first line that contains `text`, as the words they cover.
fn pieces(o: &Original, text: &str) -> Vec<(String, Class)> {
    let line = (0..o.lines.len())
        .find(|&l| o.text(l).contains(text))
        .unwrap_or_else(|| panic!("no line has {text:?}"));
    let shown = o.text(line).into_owned();
    (o.pieces(line).into_iter())
        .map(|(r, c)| (shown[r].to_owned(), c))
        .collect()
}

fn has(o: &Original, line: &str, word: &str, class: Class) {
    let found = pieces(o, line);
    assert!(
        found.iter().any(|(w, c)| w == word && *c == class),
        "{word:?} is not {class:?} in {found:?}"
    );
}

#[test]
fn the_lines_are_the_source() {
    let o = read(MAIL);
    let lines: Vec<String> = (0..o.lines.len()).map(|l| o.text(l).into_owned()).collect();
    assert_eq!(lines.join("\n"), MAIL.trim_end_matches('\n'));
    assert_eq!(o.line_count, MAIL.lines().count());
    assert_eq!(o.lines[4].number, 5);
    assert_eq!(o.line_at(o.lines[7].start + 3), 7);
}

#[test]
fn headers_have_names_parameters_and_values() {
    let o = read(MAIL);
    has(&o, "From: Lina", "From:", Class::Name);
    has(&o, "From: Lina", "<lina@studio.example.com>", Class::Value);
    has(&o, "boundary=\"=_mixed", "boundary", Class::Attr);
    has(&o, "boundary=\"=_mixed", "\"=_mixed\"", Class::Mark);
    has(&o, "dkim=pass", "header.i", Class::Attr);
    has(
        &o,
        "out1.relay.example.net (",
        "[198.51.100.24]",
        Class::Value,
    );
    // A subject is words: its quotes and equals signs mean nothing.
    assert_eq!(pieces(&o, "Subject: ").len(), 1);
    has(&o, "--=_alt--", "--=_alt--", Class::Mark);
}

#[test]
fn html_keeps_its_state_over_lines() {
    let o = read(MAIL);
    has(&o, "comment -->", "comment -->", Class::Dim);
    has(&o, "comment -->", "class", Class::Attr);
    has(&o, "comment -->", "\"a", Class::Value);
    has(&o, "b\">Hi", "b\"", Class::Value);
    has(&o, "b\">Hi", "</p", Class::Name);
    // The plain part before it is not HTML.
    assert!(pieces(&o, "Hi! caf").is_empty());
}

#[test]
fn quoted_printable_html_reads_the_encoded_equals_sign() {
    let o = read(
        "Content-Type: text/html\nContent-Transfer-Encoding: quoted-printable\n\n<a href=3D\"x\" id=3Dy>go=\non</a>\n",
    );
    has(&o, "<a href", "\"x\"", Class::Value);
    has(&o, "<a href", "y", Class::Value);
    has(&o, "<a href", "=", Class::Dim);
}

#[test]
fn long_base64_folds_after_its_first_line() {
    let o = read(MAIL);
    let [fold] = o.folds.as_slice() else {
        panic!("{:?}", o.folds);
    };
    assert_eq!(fold.len(), 5);
    assert!(fold.clone().all(|l| o.lines[l].what == What::Base64));
    assert!(
        o.text(fold.end).starts_with("--=_mixed--"),
        "{}",
        o.text(fold.end)
    );
}

#[test]
fn a_long_line_is_several_rows_with_one_number() {
    let long = "é".repeat(3000);
    let o = read(&format!("Subject: x\n\n{long}\nend\n"));
    let rows: Vec<_> = o.lines.iter().skip(2).collect();
    assert_eq!(rows.iter().filter(|l| l.number > 0).count(), 2);
    assert!(rows.len() > 6);
    let text: String = (2..o.lines.len() - 1)
        .map(|l| o.text(l).into_owned())
        .collect();
    assert_eq!(text, long);
}

#[test]
fn find_ignores_case_and_base64() {
    let o = read(MAIL);
    let found = o.find("STUDIO.example.com");
    assert_eq!(found.len(), MAIL.matches("studio.example.com").count());
    let m = found[0];
    assert_eq!(&o.text(m.line)[m.start..m.end], "studio.example.com");
    assert!(o.find("JVBERi0").is_empty());
    assert!(o.find("").is_empty());
}

#[test]
fn the_parts_are_the_mime_tree() {
    let o = read(MAIL);
    let tree: Vec<(usize, &str, bool)> = (o.parts.iter())
        .map(|p| (p.depth, p.mime.as_str(), p.shown))
        .collect();
    assert_eq!(
        tree,
        [
            (0, "multipart/mixed", false),
            (1, "multipart/alternative", false),
            (2, "text/plain", false),
            (2, "text/html", true),
            (1, "application/pdf", false),
        ]
    );
    let pdf = &o.parts[4];
    assert_eq!(
        (pdf.name.as_str(), pdf.encoding.as_str()),
        ("plan.pdf", "base64")
    );
    assert_eq!(pdf.disposition, "attachment; filename=\"plan.pdf\"");
    let bytes = o.part_bytes(4).unwrap();
    assert!(bytes.starts_with(b"%PDF-1.7"));
    assert_eq!(bytes.len(), pdf.size);
    assert_eq!(o.part_text(2).unwrap().trim(), "Hi! café");
    assert_eq!(o.parts[3].content_type, "text/html; charset=utf-8");
    assert!(
        o.text(o.line_at(pdf.header.start))
            .starts_with("Content-Type: application/pdf")
    );
}

#[test]
fn a_text_part_saves_with_the_bytes_that_came() {
    let mut raw = b"Content-Type: text/plain; charset=iso-8859-1\r\n\r\ncaf".to_vec();
    raw.push(0xe9);
    let o = Original::read(raw, None);
    assert_eq!(o.part_bytes(0).unwrap(), b"caf\xe9");
    assert_eq!(o.part_text(0).unwrap(), "café");
}

#[test]
fn an_attached_message_has_colors_too() {
    let o = read(
        "Content-Type: multipart/mixed; boundary=x\n\n--x\nContent-Type: message/rfc822\n\nSubject: Inner\nContent-Type: text/html\n\n<p>Hi</p>\n--x--\n",
    );
    has(&o, "Subject: Inner", "Subject:", Class::Name);
    has(&o, "<p>Hi", "<p", Class::Name);
    has(&o, "--x--", "--x--", Class::Mark);
}

#[test]
fn proven_mail_passes_all_three() {
    let c = read(MAIL).checks;
    assert_eq!(c.verdict, Verdict::Proven);
    assert_eq!(c.server, "mx.google.com");
    assert_eq!(c.policy, "reject");
    assert_eq!(c.spf.detail, "bounce@studio.example.com from 198.51.100.24");
    assert_eq!(c.dkim.detail, "d=studio.example.com s=s1 a=rsa-sha256");
    assert_eq!(c.dmarc.detail, "p=reject header.from=studio.example.com");
    assert_eq!(
        (c.from_name.as_str(), c.from.as_str()),
        ("Lina Haddad", "lina@studio.example.com")
    );
    assert_eq!(c.reply, ReplyTo::NotSet);
}

const FALSE_MAIL: &str = "Received: from mailer.bulk.example.net (mailer.bulk.example.net [192.0.2.77])
 by mx.google.com with ESMTP id 1; Tue, 10 Nov 2026 07:12:00 +0000
Authentication-Results: mx.google.com; dkim=none; spf=softfail smtp.mailfrom=security@bank.example.com;
 dmarc=fail (p=QUARANTINE) header.from=bank.example.com
From: Bank <security@bank.example.com>
Reply-To: help@mailbox.example.org
Subject: x

x
";

#[test]
fn false_mail_fails() {
    let c = read(FALSE_MAIL).checks;
    assert_eq!(c.verdict, Verdict::Failed);
    assert_eq!(c.spf.outcome, Outcome::Fail);
    assert_eq!(c.dkim.outcome, Outcome::Missing);
    assert_eq!(c.policy, "quarantine");
    assert_eq!(c.reply, ReplyTo::OtherDomain);
}

#[test]
fn a_forwarded_message_is_not_called_false() {
    let verdict = |results: &str| {
        let head = format!("Authentication-Results: mx.google.com; {results}\n");
        read(&format!("{head}From: a@example.com\n\nx\n"))
            .checks
            .verdict
    };
    let forwarder = "smtp.mailfrom=a@example.com";
    assert_eq!(
        verdict(&format!("dkim=none; spf=softfail {forwarder}")),
        Verdict::Unproven
    );
    assert_eq!(
        verdict(&format!("dkim=none; spf=neutral {forwarder}")),
        Verdict::Unproven
    );
    assert_eq!(
        verdict(&format!("dkim=none; spf=fail {forwarder}")),
        Verdict::Failed
    );
    // The signature survives a forward.
    assert_eq!(
        verdict(&format!(
            "dkim=pass header.d=example.com; spf=fail {forwarder}"
        )),
        Verdict::Proven
    );
}

/// A sender writes a passing field with the name of a server that wrote none. It counts only
/// above the step in which the message arrived, where no sender can write.
#[test]
fn a_result_that_the_sender_wrote_is_no_result() {
    let forged =
        "Authentication-Results: mx.own.example; dmarc=pass header.from=bank.example.com\n";
    let from = "From: security@bank.example.com\nSubject: x\n\nx\n";
    let arrival = |helo: &str, seen: &str| {
        format!(
            "Received: from {helo} ({seen}) by mx.own.example with ESMTP id 1; Tue, 10 Nov 2026 07:12:00 +0000\n"
        )
    };
    let inside = "Received: from mx.own.example (localhost [127.0.0.1]) by store.own.example; Tue, 10 Nov 2026 07:12:01 +0000\n";
    let verdict = |text: String| Original::read(text.into_bytes(), None).checks.verdict;
    for (helo, seen) in [
        ("evil.example", "evil.example [192.0.2.7]"),
        // The sender says a private address and a name of the network it sends to.
        ("[10.0.0.1]", "evil.example [192.0.2.7]"),
        ("[192.0.2.7]", "helo=[10.0.0.1]"),
        ("mx.own.example", "unknown"),
    ] {
        let step = arrival(helo, seen);
        assert_eq!(
            verdict(format!("{inside}{step}{inside}{forged}{from}")),
            Verdict::NoResults,
            "{helo} {seen}"
        );
        assert_eq!(
            verdict(format!("{inside}{forged}{step}{from}")),
            Verdict::Proven,
            "{helo} {seen}"
        );
    }
}

#[test]
fn a_signature_of_another_domain_proves_nothing() {
    let c = read(
        "Authentication-Results: mx.google.com; dkim=pass header.d=mailer.example.net; spf=pass smtp.mailfrom=x@mailer.example.net\nFrom: a@example.com\n\nx\n",
    )
    .checks;
    assert_eq!(c.verdict, Verdict::Unproven);
}

#[test]
fn the_path_goes_from_the_sender_to_you() {
    let p = read(MAIL).path;
    let steps: Vec<(&str, &str)> = (p.hops.iter())
        .map(|h| (h.from.as_str(), h.by.as_str()))
        .collect();
    assert_eq!(
        steps,
        [
            ("", "smtp.studio.example.com"),
            ("smtp.studio.example.com", "out1.relay.example.net"),
            ("out1.relay.example.net", "mx.google.com"),
            ("", "2001:db8:a05:6402::1"),
        ]
    );
    assert_eq!(p.own, 2);
    assert!(p.hops[0].submitted);
    assert_eq!(p.hops[0].software, "Postfix");
    assert_eq!(p.hops[2].link, Link::Tls(Some("1.3".into())));
    assert_eq!(p.hops[1].link, Link::Tls(None));
    assert_eq!(p.hops[2].time.unwrap() - p.hops[1].time.unwrap(), 252);
    let plain = read(FALSE_MAIL).path;
    assert_eq!(plain.hops[0].link, Link::Plain);
}

#[test]
fn a_message_that_no_server_moved_has_no_path() {
    let o = read("From: a@example.com\n\nx\n");
    assert!(o.path.hops.is_empty() && o.path.arrival().is_none());
    assert_eq!(o.checks.verdict, Verdict::NoResults);
}

/// Everything a window reads, on any bytes.
fn walk(raw: Vec<u8>) {
    let len = raw.len();
    let o = Original::read(raw, Some("mx.google.com"));
    for line in 0..o.lines.len() {
        let l = o.lines[line];
        assert!(l.start <= l.end && l.end <= len);
        let text = o.text(line).into_owned();
        let mut end = 0;
        for (r, _) in o.pieces(line) {
            assert!(r.start >= end, "pieces go back in {text:?}");
            end = r.end;
            // A slice between characters, or this panics.
            let _ = &text[r];
        }
    }
    for f in &o.folds {
        assert!(f.end <= o.lines.len());
    }
    for m in o.find("a") {
        let _ = &o.text(m.line)[m.start..m.end];
    }
    for part in 0..o.parts.len() {
        o.part_bytes(part);
        o.part_text(part);
        o.line_at(o.parts[part].header.start);
    }
}

#[test]
fn any_bytes_are_safe() {
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as usize
    };
    // The whole message with pieces cut out, doubled and broken.
    let whole = MAIL.replace('\n', "\r\n").into_bytes();
    for _ in 0..1500 {
        let mut raw = whole.clone();
        for _ in 0..next() % 6 + 1 {
            let at = next() % raw.len();
            let end = (at + next() % 200).min(raw.len());
            match next() % 4 {
                0 => drop(raw.drain(at..end)),
                1 => {
                    let piece = raw[at..end].to_vec();
                    raw.splice(at..at, piece);
                }
                2 => raw[at] = next() as u8,
                _ => raw.insert(at, b"\r\n\"<>=(-;"[next() % 9]),
            }
            if raw.is_empty() {
                break;
            }
        }
        walk(raw);
    }
    let words: [&[u8]; 24] = [
        b"Received:",
        b"from ",
        b"by ",
        b"with ",
        b"(",
        b")",
        b"[",
        b"]",
        b";",
        b"\r\n",
        b"\n ",
        b"Authentication-Results:",
        b"dkim=",
        b"From:",
        b"@",
        b"\"",
        b"<!--",
        b"<a ",
        b"=3D",
        b"\xc3\xa9",
        b"\xff",
        b"Content-Type: message/rfc822\r\n\r\n",
        b"Content-Type: multipart/mixed; boundary=x\r\n\r\n--x\r\n",
        b"tls1",
    ];
    for _ in 0..4000 {
        let raw = (0..next() % 60)
            .flat_map(|_| words[next() % words.len()].to_vec())
            .collect();
        walk(raw);
    }
}
