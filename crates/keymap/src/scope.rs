//! Where a key works. Two bindings can clash only where both work at the same time; a key of a
//! narrower place (the text editor) wins over the same key of a wider one (the whole window), as
//! the editor's Ctrl K opens the link editor and not the command palette.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    /// Every window, whatever has the focus.
    App,
    /// The mail workspace: the sidebar, the list and the reader, with no composer open.
    Mail,
    /// The calendar workspace.
    Calendar,
    /// A composer: the compose sheet, a compose window or an inline reply being written.
    Compose,
    /// The signature editor's window.
    Signature,
    /// The window of a message's source (View original), with its find field.
    Original,
    /// A booking page that saves or confirms (Settings › Booking, the booking panel).
    Booking,
    /// A text editor with formats, while it has the focus (in a composer, the signature editor).
    Editor,
    /// An attachment with the focus, in a message or a composer.
    Attachment,
    /// The attachment previewer.
    Preview,
    /// A dialog (`Dialog`): it is modal, so it takes keys alone.
    Dialog,
    /// The native menu bar (macOS): the system takes its keys before any window does.
    MenuBar,
}

impl Scope {
    /// How narrow the place is: a key of a higher level wins over the same key of a lower one.
    pub fn level(self) -> u8 {
        match self {
            Scope::App => 0,
            Scope::Mail
            | Scope::Calendar
            | Scope::Compose
            | Scope::Signature
            | Scope::Original
            | Scope::Booking => 1,
            Scope::Editor | Scope::Attachment | Scope::Preview | Scope::Dialog => 2,
            Scope::MenuBar => 3,
        }
    }

    /// The person types text while its keys work (a composer, an editor, a form): a key that types
    /// a character goes into the text there, and never reaches the action.
    pub fn types_text(self) -> bool {
        matches!(
            self,
            Scope::Compose | Scope::Editor | Scope::Signature | Scope::Original | Scope::Booking
        )
    }

    /// Its keys can have several steps (`G I`): Qt's Shortcut waits for the next press. A control
    /// that reads keys itself (an editor, a composer, the previewer) reads one press at a time.
    pub fn takes_steps(self) -> bool {
        !matches!(
            self,
            Scope::Compose | Scope::Editor | Scope::Attachment | Scope::Preview | Scope::Dialog
        )
    }

    /// Its control reads its keys itself and claims them before any Qt shortcut (it accepts the
    /// ShortcutOverride for them), so a key of it wins over the same key of a wider place.
    pub fn claims_keys(self) -> bool {
        matches!(
            self,
            Scope::Editor | Scope::Attachment | Scope::Preview | Scope::Dialog | Scope::MenuBar
        )
    }

    /// Both can take keys at the same time.
    pub fn overlaps(self, other: Scope) -> bool {
        use Scope::*;
        if self == other || [self, other].iter().any(|s| matches!(s, App | MenuBar)) {
            return true;
        }
        let pair = |a: Scope, b: Scope| (self == a && other == b) || (self == b && other == a);
        pair(Editor, Compose)
            || pair(Editor, Signature)
            || pair(Editor, Booking)
            || pair(Attachment, Mail)
            || pair(Attachment, Compose)
            || pair(Preview, Mail)
            || pair(Preview, Compose)
            // A part of the message opens in the previewer there.
            || pair(Preview, Original)
            // The event card's Edit and the booking panel inside it.
            || pair(Booking, Calendar)
    }
}

#[cfg(test)]
mod tests {
    use super::Scope::*;

    #[test]
    fn workspaces_never_overlap() {
        assert!(!Mail.overlaps(Calendar));
        assert!(!Mail.overlaps(Compose));
        assert!(!Compose.overlaps(Signature));
        assert!(App.overlaps(Preview) && Preview.overlaps(App));
        assert!(Editor.overlaps(Compose) && Compose.overlaps(Editor));
        assert!(!Editor.overlaps(Mail));
    }
}
