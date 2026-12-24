//! The demo mail: the threads of `demo.json` as RFC 5322 messages, built with
//! [`hyperbox_mime::build`].

use hyperbox_core::contract::model::{
    AccountId, Address, Draft, DraftAttachment, Flags, Timestamp,
};
use hyperbox_core::demo::Demo;
use hyperbox_core::mail::ThreadSummary;

use crate::DEMO_NOW;

const MINUTE: Timestamp = 60;
const HOUR: Timestamp = 60 * MINUTE;
const DAY: Timestamp = 24 * HOUR;
/// Midnight UTC of the demo day.
const TODAY: Timestamp = DEMO_NOW - DEMO_NOW % DAY;
/// The times of the rows that show a weekday, by their place among the rows of that day, so the
/// rows of one day keep the order of `demo.json`.
const DAY_TIMES: [Timestamp; 3] = [
    16 * HOUR + 30 * MINUTE,
    12 * HOUR + 15 * MINUTE,
    9 * HOUR + 10 * MINUTE,
];
/// An earlier Message of a thread comes this long before the next one.
const REPLY_GAP: Timestamp = 90 * MINUTE;
/// The approved reader's first two Messages: Tue 2026-11-03.
const READER_DATES: [Timestamp; 2] = [
    TODAY - 7 * DAY + 14 * HOUR + 12 * MINUTE,
    TODAY - 7 * DAY + 14 * HOUR + 30 * MINUTE,
];

/// Gmail-like Folder ids.
pub const INBOX: &str = "INBOX";
pub const SENT: &str = "SENT";
pub const DRAFTS: &str = "DRAFT";
pub const TRASH: &str = "TRASH";
pub const STARRED: &str = "STARRED";
pub const TRAVEL: &str = "Label_1";

/// One Message as the demo server keeps it.
#[derive(Clone)]
pub struct DemoMessage {
    pub remote_id: String,
    pub provider_thread: String,
    pub folders: Vec<String>,
    pub flags: Flags,
    pub date: Timestamp,
    pub raw: Vec<u8>,
    /// Attachment bytes by part number.
    pub files: Vec<(String, Vec<u8>)>,
}

/// A sender of a `demo.json` row, found by its display name.
struct Sender {
    name: &'static str,
    email: &'static str,
    /// The file of a row with an attachment.
    file: Option<File>,
}

#[derive(Clone, Copy)]
struct File {
    name: &'static str,
    mime_type: &'static str,
    size: usize,
    /// A real file (`crates/demo/files/`); `None` makes a placeholder of `size` bytes.
    data: Option<&'static [u8]>,
}

impl File {
    fn bytes(self) -> Vec<u8> {
        self.data.map_or_else(|| fake_file(self), <[u8]>::to_vec)
    }
}

const PDF: &str = "application/pdf";
const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

/// The approved reader's attachment: "84 KB".
const ITINERARY: File = File {
    name: "itinerary-updated.pdf",
    mime_type: PDF,
    size: 84 * 1024,
    data: None,
};

/// More files on the newest Message of "Contract draft v3", one of each kind the previewer shows
///: a photo, a PDF of three pages with a link, prose, code, a script, audio and an
/// attached message. Made for the demo; no real person's data.
const CONTRACT_FILES: [File; 7] = [
    real(
        "balcony.jpg",
        "image/jpeg",
        include_bytes!("../files/balcony.jpg"),
    ),
    real(
        "lease-2027.pdf",
        PDF,
        include_bytes!("../files/lease-2027.pdf"),
    ),
    real(
        "redlines.txt",
        "text/plain",
        include_bytes!("../files/redlines.txt"),
    ),
    real("rent.rs", "text/x-rust", include_bytes!("../files/rent.rs")),
    real(
        "sort-scans.sh",
        "application/x-sh",
        include_bytes!("../files/sort-scans.sh"),
    ),
    real(
        "voice-note.ogg",
        "audio/ogg",
        include_bytes!("../files/voice-note.ogg"),
    ),
    real(
        "landlord-reply.eml",
        // `hyperbox_mime::build` encodes every file in base64, which RFC 2046 does not allow for
        // message/rfc822; the name says what it is.
        "application/octet-stream",
        include_bytes!("../files/landlord-reply.eml"),
    ),
];

/// Machine senders use no-reply style addresses: `hyperbox_mime::automated` reads them.
const SENDERS: &[Sender] = &[
    person("Lina Haddad", "lina.haddad@example.com", None),
    person(
        "Omar Farouk",
        "omar.farouk@example.org",
        Some(file("invoice-march-corrected.pdf", PDF, 38 * 1024)),
    ),
    person("Codeyard", "notifications@codeyard.example.com", None),
    person("Sara Nabil", "sara.nabil@example.net", None),
    person(
        "Ledgerly",
        "no-reply@ledgerly.example.com",
        Some(file("receipt-2318-4471.pdf", PDF, 21 * 1024)),
    ),
    person(
        "Karim Mansour",
        "karim.mansour@example.org",
        Some(file("contract-draft-v3.docx", DOCX, 46 * 1024)),
    ),
    person("Taskline", "notifications@taskline.example.com", None),
    person("Rackhouse", "no-reply@rackhouse.example.com", None),
    person(
        "Nour Saleh",
        "nour.saleh@example.net",
        Some(file("lease-renewal-terms.pdf", PDF, 64 * 1024)),
    ),
    person("Mahmoud", "mahmoud@example.com", None),
    person("Postmaster", "noreply@mail.example.com", None),
    person("Dalia Aziz", "dalia.aziz@example.org", None),
    person("Planboard", "notifications@planboard.example.com", None),
    person("Youssef Adel", "youssef.adel@example.net", None),
    person("Rania Mostafa", "rania.mostafa@example.org", None),
    person("Sketchroom", "no-reply@sketchroom.example.com", None),
    person("Dana Fikri", "dana.fikri@example.com", None),
];

const fn person(name: &'static str, email: &'static str, file: Option<File>) -> Sender {
    Sender { name, email, file }
}

const fn file(name: &'static str, mime_type: &'static str, size: usize) -> File {
    File {
        name,
        mime_type,
        size,
        data: None,
    }
}

const fn real(name: &'static str, mime_type: &'static str, data: &'static [u8]) -> File {
    File {
        name,
        mime_type,
        size: data.len(),
        data: Some(data),
    }
}

fn sender(name: &str) -> &'static Sender {
    SENDERS
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("demo.json: no demo sender named {name}"))
}

fn address(name: Option<&str>, email: &str) -> Address {
    Address {
        name: name.map(String::from),
        email: email.into(),
    }
}

/// One Message before it is built.
struct Letter {
    mine: bool,
    from: Address,
    to: Vec<Address>,
    date: Timestamp,
    text: String,
    /// An HTML part next to the text (`multipart/alternative`).
    html: Option<&'static str>,
    files: Vec<File>,
}

/// Representative HTML alternatives for the reader, including a sender-defined dark scheme.
/// Their text part stays the row's snippet, so the rows look as approved.
const HTML: [(&str, &str); 5] = [
    ("Lease renewal", include_str!("../mail/lease-renewal.html")),
    (
        "Your storage is 80% full",
        include_str!("../mail/storage-reminder.html"),
    ),
    (
        "Your weekly digest",
        include_str!("../mail/taskline-digest.html"),
    ),
    (
        "Your receipt from Flyrail",
        include_str!("../mail/flyrail-receipt.html"),
    ),
    (
        "Photos from the weekend",
        include_str!("../mail/dalia-photos.html"),
    ),
];

/// The HTML part of the newest Message of the row with this subject.
fn html_part(subject: &str) -> Option<&'static str> {
    HTML.iter()
        .find(|(s, _)| *s == subject)
        .map(|(_, html)| *html)
}

/// The mail of the Account with `tone`, newest first.
pub fn mail(demo: &Demo, tone: u8, owner: &str) -> Vec<DemoMessage> {
    let mut out = Vec::new();
    for (row, summary) in demo.threads.iter().enumerate() {
        if summary.account != tone {
            continue;
        }
        let date = row_date(&demo.threads, row);
        let letters = if row == 0 {
            approved_reader(demo, owner, date)
        } else {
            letters(summary, owner, date)
        };
        out.extend(build_thread(row, summary, letters));
    }
    if tone == 1 {
        out.extend(long_thread(owner));
        out.extend(quoted_images_thread(owner));
    }
    out.sort_by_key(|m| std::cmp::Reverse(m.date));
    out
}

/// The long thread of the LongThread board (reading.md R11): 26 read Messages in the
/// first Account's Travel folder (not in the Inbox, so the approved Inbox keeps its 16 rows). It
/// opens folded.
pub const LONG_THREAD: &str = "Q4 offsite: venue and agenda";
/// The long thread is a team's mailing list: people post to it, and Reply to list answers it.
pub const LONG_THREAD_LIST: &str = "offsite@lists.example.com";
const LONG_THREAD_ROW: usize = 100;
const LONG_THREAD_TEXT: [(&str, &str); 26] = [
    (
        "Lina Haddad",
        "Kicking off the Q4 offsite planning. First question: which week works?",
    ),
    ("Omar Farouk", "The week of Nov 16 works for the ops team."),
    (
        "Sara Nabil",
        "Same for design. Anything but Friday the 20th.",
    ),
    ("You", "The week of Nov 16 it is. I will look at venues."),
    (
        "Karim Mansour",
        "Legal needs two days of notice for any contract over €5,000.",
    ),
    (
        "Lina Haddad",
        "Shortlist: the Garden room, Riverside Hall and the old print works.",
    ),
    (
        "Dana Fikri",
        "Riverside Hall has no step-free entrance. Can we drop it?",
    ),
    (
        "Omar Farouk",
        "Agreed, dropping it. The Garden room quote is attached.",
    ),
    (
        "Sara Nabil",
        "The print works has better light for the workshop.",
    ),
    ("You", "Let’s visit both on Thursday."),
    (
        "Lina Haddad",
        "Visits booked: 10:00 Garden room, 14:00 print works.",
    ),
    (
        "Dana Fikri",
        "The Garden room has parking for 20 cars, the print works for 8.",
    ),
    (
        "Karim Mansour",
        "The contract template for the print works is ready.",
    ),
    (
        "Dana Fikri",
        "Dietary counts so far: 9 vegetarian, 3 gluten-free.",
    ),
    (
        "Omar Farouk",
        "The print works can do the catering in-house, so no outside vendor.",
    ),
    (
        "Sara Nabil",
        "Draft agenda is in the shared doc. Comments welcome.",
    ),
    (
        "You",
        "Agenda looks good. Can we move the retro to day two?",
    ),
    ("Lina Haddad", "Moved. Day two starts with the retro now."),
    (
        "Omar Farouk",
        "Projector and two whiteboards are confirmed with the venue.",
    ),
    (
        "Karim Mansour",
        "Print works contract signed. The deposit is due Nov 12.",
    ),
    (
        "Dana Fikri",
        "A bus for 24 people is booked from the office.",
    ),
    (
        "Omar Farouk",
        "Deposit paid. The confirmation is in the shared folder.",
    ),
    (
        "Sara Nabil",
        "Name badges are ordered and arrive on Monday.",
    ),
    ("Lina Haddad", "Final headcount is 24. Any last changes?"),
    ("Omar Farouk", "No changes from ops. See you there."),
    (
        "Lina Haddad",
        "Last call for the agenda: I send it to everyone at noon.",
    ),
];

fn long_thread(owner: &str) -> Vec<DemoMessage> {
    let me = address(None, owner);
    let newest = TODAY - 3 * DAY + 11 * HOUR;
    let last = LONG_THREAD_TEXT.len() - 1;
    let letters = LONG_THREAD_TEXT
        .iter()
        .enumerate()
        .map(|(n, (name, text))| {
            let mine = *name == "You";
            let from = if mine {
                me.clone()
            } else {
                let s = sender(name);
                address(Some(s.name), s.email)
            };
            Letter {
                mine,
                from,
                to: vec![address(Some("Offsite team"), LONG_THREAD_LIST)],
                date: newest - Timestamp::try_from(last - n).unwrap_or(0) * 18 * HOUR,
                text: (*text).into(),
                html: None,
                files: Vec::new(),
            }
        })
        .collect();
    let summary = ThreadSummary {
        from: "Lina Haddad".into(),
        subject: LONG_THREAD.into(),
        snippet: LONG_THREAD_TEXT[last].1.into(),
        time: "Fri".into(),
        account: 1,
        count: LONG_THREAD_TEXT.len() as u32,
        unread: false,
        automated: false,
        attachment: false,
    };
    let mut out = build_thread(LONG_THREAD_ROW, &summary, letters);
    // The received Messages are in Travel, not in the Inbox, and came through the list.
    let list = format!(
        "List-Id: Offsite team <offsite.lists.example.com>\r\n\
         List-Post: <mailto:{LONG_THREAD_LIST}>\r\n"
    );
    for m in &mut out {
        if m.folders.first().is_some_and(|f| f == INBOX) {
            m.folders = vec![TRAVEL.into()];
            m.raw.splice(0..0, list.bytes());
        }
    }
    out
}

/// A thread whose reply quotes an image by `cid:` (Outlook names it image001.jpg) without sending
/// the part again: the reader finds it in the first mail. The quote also names an image that no
/// mail of the thread has. In Travel, as the long thread, so the approved Inbox keeps its rows.
pub const QUOTED_IMAGES: &str = "Venue photos";
const QUOTED_IMAGES_ROW: usize = 101;
const PHOTO_ID: &str = "image001.jpg@01DB4C2A.5E6F7A80";
const QUOTED_IMAGES_FIRST: &str = "<div><p>Hi Lina,</p><p>This is the balcony of the venue, \
    as it looks today:</p><p><img src=\"cid:image001.jpg@01DB4C2A.5E6F7A80\" width=\"400\" \
    alt=\"image001.jpg\"></p><p>The terrace fits all 24 of us for the welcome drinks. The room \
    for the talks is on the floor below, with the projector and two whiteboards.</p><p>The floor \
    plan follows when the venue sends it.</p><p>Karim</p></div>";
const QUOTED_IMAGES_REPLY: &str = "<div><p>Looks great, let us book it.</p><p>Lina</p></div>\
    <blockquote type=\"cite\"><p>On Thu, Karim Mansour &lt;karim.mansour@example.org&gt; \
    wrote:</p><p>Hi Lina,</p><p>This is the balcony of the venue, as it looks today:</p><p><img \
    src=\"cid:image001.jpg@01DB4C2A.5E6F7A80\" width=\"400\" alt=\"image001.jpg\"></p><p>The \
    terrace fits all 24 of us for the welcome drinks. The room for the talks is on the floor \
    below, with the projector and two whiteboards.</p><p>The floor plan follows when the venue \
    sends it:</p><p><img src=\"cid:image002.png@01DB4C2A.5E6F7A80\" width=\"300\" \
    height=\"160\" alt=\"image002.png\"></p><p>See you on Monday.</p><p>Karim</p></blockquote>";

/// Whether `m` is of the quoted images thread.
pub(crate) fn quoted_images(m: &DemoMessage) -> bool {
    m.provider_thread == remote_id(QUOTED_IMAGES_ROW, 0)
}

fn quoted_images_thread(owner: &str) -> Vec<DemoMessage> {
    let karim = sender("Karim Mansour");
    let lina = sender("Lina Haddad");
    let karim = address(Some(karim.name), karim.email);
    let lina = address(Some(lina.name), lina.email);
    let me = address(None, owner);
    let newest = TODAY - 2 * DAY + 10 * HOUR;
    let photo = DraftAttachment {
        name: "image001.jpg".into(),
        mime_type: "image/jpeg".into(),
        data: include_bytes!("../files/balcony.jpg").to_vec(),
        content_id: Some(PHOTO_ID.into()),
    };
    let first_id = format!("demo-{}-1@mail.example.com", QUOTED_IMAGES_ROW + 1);
    let mails = [
        (
            Draft {
                from: Some(karim.clone()),
                to: vec![lina.clone(), me.clone()],
                subject: QUOTED_IMAGES.into(),
                text: "This is the balcony of the venue, as it looks today.".into(),
                html: Some(QUOTED_IMAGES_FIRST.into()),
                attachments: vec![photo],
                ..Draft::default()
            },
            newest - REPLY_GAP,
            first_id.clone(),
        ),
        (
            Draft {
                from: Some(lina),
                to: vec![karim, me],
                subject: format!("Re: {QUOTED_IMAGES}"),
                text: "Looks great, let us book it.".into(),
                html: Some(QUOTED_IMAGES_REPLY.into()),
                in_reply_to: Some(first_id.clone()),
                references: vec![first_id],
                ..Draft::default()
            },
            newest,
            format!("demo-{}-2@mail.example.com", QUOTED_IMAGES_ROW + 1),
        ),
    ];
    mails
        .into_iter()
        .enumerate()
        .map(|(n, (draft, date, message_id))| {
            let raw = hyperbox_mime::build(&draft, date, &message_id).expect("demo mail builds");
            // The photo is a part of `multipart/related`: its number as the mail names it.
            let files = hyperbox_mime::parse(&raw, AccountId(0), "", None)
                .expect("demo mail parses")
                .0
                .attachments
                .into_iter()
                .filter_map(|file| {
                    Some((file.part.clone(), hyperbox_mime::part(&raw, &file.part)?))
                })
                .collect();
            DemoMessage {
                remote_id: remote_id(QUOTED_IMAGES_ROW, n),
                provider_thread: remote_id(QUOTED_IMAGES_ROW, 0),
                folders: vec![TRAVEL.into()],
                flags: Flags {
                    seen: n == 0,
                    ..Flags::default()
                },
                date,
                raw,
                files,
            }
        })
        .collect()
}

/// The date of row `row`: "09:41" is on the demo day, a weekday is in the week before it.
fn row_date(threads: &[ThreadSummary], row: usize) -> Timestamp {
    let time = threads[row].time.as_str();
    if let Some((h, m)) = time.split_once(':') {
        let number = |s: &str| -> Timestamp {
            s.parse()
                .unwrap_or_else(|_| panic!("demo.json: bad time {time}"))
        };
        return TODAY + number(h) * HOUR + number(m) * MINUTE;
    }
    let days_ago = match time {
        "Mon" => 1,
        "Sun" => 2,
        "Sat" => 3,
        "Fri" => 4,
        "Thu" => 5,
        "Wed" => 6,
        "Tue" => 7,
        _ => panic!("demo.json: unknown time {time}"),
    };
    let place = threads[..row].iter().filter(|t| t.time == time).count();
    TODAY - days_ago * DAY + DAY_TIMES[place]
}

/// The owner's replies in a demo thread, oldest first.
const OWN_REPLIES: [&str; 2] = [
    "Thanks, I will read it today.",
    "I read it. The redlines look fine to me.",
];

/// `count` Messages that alternate between the sender and the Account owner, so the newest is
/// from the sender. The newest has the snippet as its body and the row's attachment.
fn letters(summary: &ThreadSummary, owner: &str, date: Timestamp) -> Vec<Letter> {
    let sender = sender(&summary.from);
    let them = address(Some(sender.name), sender.email);
    let me = address(None, owner);
    let file = summary.attachment.then(|| {
        sender
            .file
            .unwrap_or_else(|| panic!("demo.json: no demo file for {}", sender.name))
    });
    let extra: &[File] = if summary.subject == "Contract draft v3" {
        &CONTRACT_FILES
    } else {
        &[]
    };
    (0..summary.count.max(1))
        .rev()
        .map(|back| {
            let mine = back % 2 == 1;
            let (from, to) = if mine {
                (me.clone(), them.clone())
            } else {
                (them.clone(), me.clone())
            };
            let text = match (back, mine) {
                (0, _) => summary.snippet.clone(),
                // Each of your replies in a thread says something new, from the oldest on.
                (_, true) => {
                    let reply = (summary.count.max(1) - 1 - back) / 2;
                    OWN_REPLIES[reply as usize % OWN_REPLIES.len()].into()
                }
                (_, false) => "Here is the latest version. Let me know what you think.".into(),
            };
            Letter {
                mine,
                from,
                to: vec![to],
                date: date - Timestamp::from(back) * REPLY_GAP,
                text,
                html: if back == 0 {
                    html_part(&summary.subject)
                } else {
                    None
                },
                files: if back == 0 {
                    file.into_iter().chain(extra.iter().copied()).collect()
                } else {
                    Vec::new()
                },
            }
        })
        .collect()
}

/// Thread 1: the Messages of the approved Inbox reader (`hyperbox_core::demo`, `thread(0)`).
fn approved_reader(demo: &Demo, owner: &str, date: Timestamp) -> Vec<Letter> {
    let reader = demo.thread(0).expect("demo.json has thread 1");
    // The approved collapsed messages have only their one-line snippet: that line is their body.
    let text = |n: usize| {
        let m = &reader.messages[n];
        if m.body.is_empty() {
            m.snippet.clone()
        } else {
            m.body.join("\n\n")
        }
    };
    let lina = sender("Lina Haddad");
    let omar = sender("Omar Farouk");
    let lina = address(Some(lina.name), lina.email);
    let me = address(None, owner);
    vec![
        Letter {
            mine: false,
            from: lina.clone(),
            to: vec![me.clone()],
            date: READER_DATES[0],
            text: text(0),
            html: None,
            files: Vec::new(),
        },
        Letter {
            mine: true,
            from: me.clone(),
            to: vec![lina.clone()],
            date: READER_DATES[1],
            text: text(1),
            html: None,
            files: Vec::new(),
        },
        Letter {
            mine: false,
            from: lina,
            to: vec![me, address(Some(omar.name), omar.email)],
            date,
            text: text(2),
            html: None,
            files: vec![ITINERARY],
        },
    ]
}

/// Builds a thread's Messages, oldest first: replies name the earlier ones, the newest of an
/// unread row is not seen, and thread 1 is in Travel too.
fn build_thread(row: usize, summary: &ThreadSummary, letters: Vec<Letter>) -> Vec<DemoMessage> {
    let last = letters.len().saturating_sub(1);
    let provider_thread = remote_id(row, 0);
    let mut references: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for (n, letter) in letters.into_iter().enumerate() {
        let message_id = format!("demo-{}-{}@mail.example.com", row + 1, n + 1);
        let subject = if n == 0 || summary.subject.starts_with("Re: ") {
            summary.subject.clone()
        } else {
            format!("Re: {}", summary.subject)
        };
        let data: Vec<Vec<u8>> = letter.files.iter().map(|f| f.bytes()).collect();
        let draft = Draft {
            from: Some(letter.from.clone()),
            to: letter.to,
            subject,
            text: letter.text,
            html: letter.html.map(String::from),
            in_reply_to: references.last().cloned(),
            references: references.clone(),
            attachments: letter
                .files
                .iter()
                .zip(data.iter())
                .map(|(file, data)| DraftAttachment {
                    name: file.name.into(),
                    mime_type: file.mime_type.into(),
                    data: data.clone(),
                    content_id: None,
                })
                .collect(),
            ..Draft::default()
        };
        let mut raw = Vec::new();
        if !letter.mine {
            let slow = row == 0 && n == last;
            raw.extend_from_slice(
                delivery(summary, &letter.from.email, letter.date, slow).as_bytes(),
            );
        }
        if summary.automated && !letter.mine {
            raw.extend_from_slice(list_unsubscribe(&letter.from.email).as_bytes());
        }
        raw.extend(
            hyperbox_mime::build(&draft, letter.date, &message_id).expect("demo mail builds"),
        );
        let mut folders = vec![if letter.mine { SENT } else { INBOX }.to_string()];
        if row == 0 {
            folders.push(TRAVEL.into());
        }
        out.push(DemoMessage {
            remote_id: remote_id(row, n),
            provider_thread: provider_thread.clone(),
            folders,
            flags: Flags {
                seen: !(summary.unread && n == last),
                ..Flags::default()
            },
            date: letter.date,
            raw,
            // A text body and files: `multipart/mixed`, the files from part 2.
            files: data
                .into_iter()
                .enumerate()
                .map(|(n, data)| ((n + 2).to_string(), data))
                .collect(),
        });
        references.push(message_id);
    }
    out
}

/// A Gmail-like message id: 16 hex digits. The first Message's id names the thread, as Gmail
/// does.
fn remote_id(row: usize, n: usize) -> String {
    format!(
        "{:016x}",
        0x19a6_0000_0000_0000_u64 | (row as u64) << 8 | n as u64
    )
}

/// The subject of the Message that is not from who it says: its checks fail.
const FALSE_SENDER: &str = "Your storage is 80% full";

/// What the servers write above a Message on its way: the steps and the results of their checks
/// (View original). `slow`: one server kept it for some minutes.
fn delivery(summary: &ThreadSummary, email: &str, date: Timestamp, slow: bool) -> String {
    let at = |seconds: Timestamp| mail_parser::DateTime::from_timestamp(date + seconds).to_rfc822();
    let domain = email.rsplit_once('@').map_or(email, |(_, d)| d);
    let wait = if slow { 252 } else { 1 };
    let own = format!(
        "Received: by 2001:db8:a05:6402::1 with SMTP id q18csp481203;\r\n        {}\r\n",
        at(3 + wait)
    );
    let mx = "mx.google.com";
    if summary.subject == FALSE_SENDER {
        return format!(
            "{own}Authentication-Results: {mx};\r\n        dkim=none;\r\n        \
             spf=fail smtp.mailfrom={email};\r\n        \
             dmarc=fail (p=QUARANTINE sp=QUARANTINE dis=NONE) header.from={domain}\r\n\
             Received: from mailer.bulkhost.example.net (mailer.bulkhost.example.net [192.0.2.77])\r\n        \
             by {mx} (Postfix) with ESMTP id 7FA21C03;\r\n        {}\r\n\
             Reply-To: storage.help@mailbox.example.org\r\n",
            at(2)
        );
    }
    format!(
        "{own}Authentication-Results: {mx};\r\n        \
         dkim=pass header.d={domain} header.s=s1 header.b=Rk7wQ2xn;\r\n        \
         spf=pass smtp.mailfrom=bounce@{domain};\r\n        \
         dmarc=pass (p=REJECT sp=REJECT dis=NONE) header.from={domain}\r\n\
         Received: from out1.relay.example.net (out1.relay.example.net [198.51.100.24])\r\n        \
         by {mx} with ESMTPS id 4fbk29s1q7a\r\n        \
         (version=TLS1_3 cipher=TLS_AES_256_GCM_SHA384 bits=256/256);\r\n        {}\r\n\
         Received: from smtp.{domain} (smtp.{domain} [203.0.113.8])\r\n        \
         by out1.relay.example.net (Postfix) with ESMTPS id 8C41F2A0;\r\n        {}\r\n\
         Received: from [192.0.2.14] by smtp.{domain} (Postfix) with ESMTPSA id 2D7B10C4;\r\n        {}\r\n",
        at(2 + wait),
        at(2),
        at(0)
    )
}

/// The header a mailing list or a newsletter adds: one sign that a machine sent the Message.
fn list_unsubscribe(email: &str) -> String {
    let domain = email.rsplit_once('@').map_or(email, |(_, d)| d);
    format!("List-Unsubscribe: <mailto:unsubscribe@{domain}>\r\n")
}

/// A placeholder file of exactly `file.size` bytes that starts and ends like its type.
fn fake_file(file: File) -> Vec<u8> {
    if file.mime_type == PDF {
        return fake_pdf(file.name, file.size);
    }
    let (head, tail): (&[u8], &[u8]) = (b"PK\x03\x04", b"PK\x05\x06");
    let filler = b"% Hyperbox demo file. ";
    let mut out = head.to_vec();
    let fill = file.size.saturating_sub(head.len() + tail.len());
    out.extend(filler.iter().cycle().take(fill));
    out.extend_from_slice(tail);
    out.truncate(file.size);
    out
}

/// A valid one-page PDF of exactly `size` bytes (comment lines fill it), with `name` on the page:
/// its tile renders it like a real file. A PDF that does not parse is a damaged file.
fn fake_pdf(name: &str, size: usize) -> Vec<u8> {
    let text = format!("BT /F1 24 Tf 72 740 Td ({name}) Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_string(),
        format!("<< /Length {} >>\nstream\n{text}\nendstream", text.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let build = |fill: usize| {
        let mut out = b"%PDF-1.4\n".to_vec();
        let line = b"% Hyperbox demo file.\n";
        out.extend(line.iter().cycle().take(fill / line.len() * line.len()));
        out.extend(std::iter::repeat_n(b' ', fill % line.len()));
        let mut offsets = Vec::new();
        for (i, object) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend(format!("\n{} 0 obj\n{object}\nendobj", i + 1).bytes());
            // The offset points at the object's number, after its newline.
            *offsets.last_mut().expect("pushed") += 1;
        }
        let xref = out.len() + 1;
        out.extend(format!("\nxref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
        for offset in offsets {
            out.extend(format!("{offset:010} 00000 n \n").bytes());
        }
        let trailer = format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        );
        out.extend(trailer.bytes());
        out
    };
    let mut fill = size.saturating_sub(build(0).len());
    // `startxref` can take a digit more as the fill grows.
    loop {
        let out = build(fill);
        if out.len() <= size || fill == 0 {
            return out;
        }
        fill -= out.len() - size;
    }
}

#[cfg(test)]
mod tests {
    use super::fake_pdf;

    #[test]
    fn a_placeholder_pdf_has_its_size_and_a_true_cross_reference_table() {
        for size in [900, 84 * 1024, 84 * 1024 + 7] {
            let pdf = fake_pdf("itinerary-updated.pdf", size);
            assert_eq!(pdf.len(), size);
            let text = String::from_utf8(pdf).unwrap();
            let start = text.rfind("startxref\n").unwrap() + "startxref\n".len();
            let xref: usize = text[start..].lines().next().unwrap().parse().unwrap();
            assert!(text[xref..].starts_with("xref\n"));
            for (i, line) in text[xref..].lines().skip(3).take(5).enumerate() {
                let offset: usize = line[..10].parse().unwrap();
                assert!(
                    text[offset..].starts_with(&format!("{} 0 obj\n", i + 1)),
                    "object {}",
                    i + 1
                );
            }
        }
    }
}
