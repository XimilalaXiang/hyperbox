//! Mail as bytes, both ways (docs/adr/0006).
//!
//! - [`parse`]: raw RFC 5322 bytes from a `MailSource` into a [`MessageMeta`] and a
//!   [`MessageBody`] for the store.
//! - [`part`]: the decoded bytes of one part, by the part path that [`parse`] gives;
//!   [`content_parts`]: the parts an HTML body shows by `cid:`.
//! - [`automated`]: the Automated Message rule (CONTEXT.md), from the headers.
//! - [`build`]: a [`Draft`] into RFC 5322 bytes for the Outbox.
//! - [`invitation`] and [`authentication`]: the iMIP part of a received mail and the sender
//!   that the receiving server vouches for.
//! - [`Original`]: a message as its bytes are, for people: the lines of its source with what each
//!   part of a line is, its MIME tree, the checks of the receiving server and the delivery path.
//!
//! Bad input never panics: [`parse`] returns [`Error::Parse`] when nothing is readable, and
//! reads as much as it can from broken MIME.
//!
//! [`MessageMeta`]: hyperbox_core::contract::model::MessageMeta
//! [`MessageBody`]: hyperbox_core::contract::model::MessageBody
//! [`Draft`]: hyperbox_core::contract::model::Draft
//! [`Error::Parse`]: hyperbox_core::contract::Error::Parse

mod automated;
mod build;
mod flowed;
pub mod headers;
mod imip;
pub mod original;
mod parse;
mod snippet;

pub use automated::{automated, automated_header, list_post};
pub use build::{build, is_address};
pub use imip::{Authentication, Invitation, authentication, invitation};
pub use original::Original;
pub use parse::{ContentPart, content_parts, parse, parse_draft, part};
pub use snippet::{decode_entities, snippet};

/// The text of an HTML body, with its line breaks: the plain-text part of a reply or forward of
/// an HTML-only Message.
pub fn html_text(html: &str) -> String {
    mail_parser::decoders::html::html_to_text(html)
}
