//! The few RFC 5322 header facts that the mail backends need without a full parse: the
//! Message-ID (one Message across mailboxes), the envelope addresses of a submission, and Bcc
//! removal before the message leaves. The full parse is [`crate::parse`]'s job.

use std::ops::Range;

/// The header block: the bytes before the first empty line.
fn header_block(raw: &[u8]) -> &[u8] {
    let mut start = 0;
    while start < raw.len() {
        let end = raw[start..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(raw.len(), |i| start + i + 1);
        let line = &raw[start..end];
        if line == b"\r\n" || line == b"\n" {
            return &raw[..start];
        }
        start = end;
    }
    raw
}

/// The header fields in order, as byte ranges of `raw`: the name, and the whole field with its
/// continuation lines and line ends.
pub(crate) fn fields(raw: &[u8]) -> Vec<(Range<usize>, Range<usize>)> {
    let block = header_block(raw);
    let mut fields: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    let mut start = 0;
    while start < block.len() {
        let end = block[start..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(block.len(), |i| start + i + 1);
        let line = &block[start..end];
        if matches!(line.first(), Some(b' ' | b'\t')) {
            if let Some((_, field)) = fields.last_mut() {
                field.end = end;
            }
        } else if let Some(colon) = line.iter().position(|&b| b == b':') {
            fields.push((start..start + colon, start..end));
        }
        start = end;
    }
    fields
}

/// The fields called `name` (ASCII case-insensitive), as ranges of `raw`.
fn named<'a>(
    raw: &'a [u8],
    name: &'a str,
) -> impl Iterator<Item = (Range<usize>, Range<usize>)> + 'a {
    fields(raw).into_iter().filter(move |(n, _)| {
        raw[n.clone()]
            .trim_ascii()
            .eq_ignore_ascii_case(name.as_bytes())
    })
}

/// The unfolded values of every field called `name`.
pub fn values(raw: &[u8], name: &str) -> Vec<String> {
    named(raw, name)
        .map(|(n, field)| {
            let text = String::from_utf8_lossy(&raw[n.end + 1..field.end]);
            text.split(['\r', '\n'])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

/// The Message-ID, without angle brackets.
pub fn message_id(raw: &[u8]) -> Option<String> {
    let value = values(raw, "Message-ID").into_iter().next()?;
    let bracketed = value
        .split_once('<')
        .and_then(|(_, rest)| rest.split_once('>'))
        .map(|(id, _)| id);
    let id = bracketed.unwrap_or(value.trim()).trim();
    (!id.is_empty()).then(|| id.to_owned())
}

/// The address (`local@domain`) a message is from: the first one in its From field. A router
/// that sends some senders another way reads it.
pub fn from_address(raw: &[u8]) -> Option<String> {
    addresses(raw, "From").into_iter().next()
}

/// The addresses (`local@domain`) in every field called `name`, in order.
pub fn addresses(raw: &[u8], name: &str) -> Vec<String> {
    values(raw, name)
        .iter()
        .flat_map(|v| address_list(v))
        .collect()
}

/// The addr-specs of an RFC 5322 address list: `"Lina, K" <lina@example.com>, team: a@example.com;`.
fn address_list(value: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut item = String::new();
    let mut angle: Option<String> = None;
    let mut chars = value.chars();
    let mut flush = |item: &mut String, angle: &mut Option<String>| {
        let spec = angle.take().unwrap_or_else(|| item.trim().to_owned());
        // An obsolete route (`<@relay:lina@example.com>`) ends at its colon.
        let spec = match spec.trim().strip_prefix('@') {
            Some(routed) => routed.split_once(':').map_or("", |(_, s)| s).trim(),
            None => spec.trim(),
        }
        .to_owned();
        if spec.contains('@') {
            out.push(spec);
        }
        item.clear();
    };
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                // A quoted string, kept as it is: a display name (which an angle address
                // replaces) or a quoted local part (`"a b"@example.com`).
                item.push('"');
                while let Some(q) = chars.next() {
                    item.push(q);
                    match q {
                        '\\' => item.extend(chars.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '(' => {
                let mut depth = 1;
                while depth > 0 {
                    match chars.next() {
                        Some('(') => depth += 1,
                        Some(')') => depth -= 1,
                        Some('\\') => {
                            chars.next();
                        }
                        Some(_) => {}
                        None => break,
                    }
                }
            }
            '<' => {
                let spec: String = chars.by_ref().take_while(|&c| c != '>').collect();
                angle = Some(spec);
            }
            // A group name ends with ':'; what came before it is not an address.
            ':' if angle.is_none() && !item.contains('@') => item.clear(),
            ',' | ';' => flush(&mut item, &mut angle),
            _ => item.push(c),
        }
    }
    flush(&mut item, &mut angle);
    out
}

/// The envelope of a submission from the message's own header: the sender from `Sender`, else
/// `From`; the recipients from `To`, `Cc` and `Bcc`, each once whatever its case.
pub fn envelope(raw: &[u8]) -> (Option<String>, Vec<String>) {
    let sender = addresses(raw, "Sender")
        .into_iter()
        .chain(addresses(raw, "From"))
        .next();
    let mut recipients: Vec<String> = Vec::new();
    for field in ["To", "Cc", "Bcc"] {
        for address in addresses(raw, field) {
            if !recipients.iter().any(|r| r.eq_ignore_ascii_case(&address)) {
                recipients.push(address);
            }
        }
    }
    (sender, recipients)
}

/// The message without its `Bcc` fields, so blind recipients stay hidden from the others.
pub fn without_bcc(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len());
    let mut kept_from = 0;
    for (_, field) in named(raw, "Bcc") {
        out.extend_from_slice(&raw[kept_from..field.start]);
        kept_from = field.end;
    }
    out.extend_from_slice(&raw[kept_from..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Seeded random bytes from an alphabet of syntax characters: many near-valid shapes.
    fn inputs(alphabet: &[u8], count: usize) -> Vec<Vec<u8>> {
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        (0..count)
            .map(|_| {
                let len = (next() % 200) as usize;
                (0..len)
                    .map(|_| alphabet[(next() % alphabet.len() as u64) as usize])
                    .collect()
            })
            .collect()
    }

    #[test]
    fn survives_garbage_headers() {
        let alphabet = b"Bcc:To:Message-ID<>@\"(),;:\\ \t\r\n\xc3\xa9x";
        for input in inputs(alphabet, 5000) {
            let _ = message_id(&input);
            let _ = addresses(&input, "To");
            let out = without_bcc(&input);
            assert!(out.len() <= input.len());
        }
    }

    const RAW: &[u8] = concat!(
        "From: \"Lina, K\" <lina@example.com>\r\n",
        "To: Omar <omar@example.com>, sam@example.com (Sam)\r\n",
        "Cc: team: a@example.com, B <b@example.com>;\r\n",
        "Bcc: hidden@example.com,\r\n",
        " other@example.com\r\n",
        "Message-ID:\r\n",
        " <abc.123@example.com>\r\n",
        "Subject: Bcc: in the subject\r\n",
        "\r\n",
        "Bcc: this is the body\r\n",
    )
    .as_bytes();

    #[test]
    fn finds_the_message_id_across_folded_lines() {
        assert_eq!(message_id(RAW).as_deref(), Some("abc.123@example.com"));
        assert_eq!(message_id(b"Subject: x\r\n\r\nbody"), None);
        assert_eq!(
            message_id(b"message-id: bare@example.com\n\n").as_deref(),
            Some("bare@example.com")
        );
    }

    #[test]
    fn reads_address_lists() {
        assert_eq!(addresses(RAW, "From"), ["lina@example.com"]);
        assert_eq!(
            addresses(RAW, "To"),
            ["omar@example.com", "sam@example.com"]
        );
        assert_eq!(addresses(RAW, "cc"), ["a@example.com", "b@example.com"]);
        assert_eq!(
            addresses(RAW, "Bcc"),
            ["hidden@example.com", "other@example.com"]
        );
        assert_eq!(
            address_list("<@relay.example.com:x@example.com>"),
            ["x@example.com"]
        );
        assert!(address_list("undisclosed-recipients:;").is_empty());
        assert_eq!(
            address_list(r#""a b"@example.com, "Sam: K" <"c\"d"@example.com>"#),
            [r#""a b"@example.com"#, r#""c\"d"@example.com"#]
        );
    }

    #[test]
    fn removes_bcc_only_from_the_header() {
        let out = String::from_utf8(without_bcc(RAW)).unwrap();
        assert!(!out.contains("hidden@example.com"));
        assert!(!out.contains("other@example.com"));
        assert!(out.contains("Subject: Bcc: in the subject\r\n"));
        assert!(out.contains("Message-ID:\r\n <abc.123@example.com>\r\n"));
        assert!(out.ends_with("\r\n\r\nBcc: this is the body\r\n"));
        assert_eq!(
            without_bcc(b"To: a@example.com\r\n\r\nx"),
            b"To: a@example.com\r\n\r\nx"
        );
    }
}
