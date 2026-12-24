//! Every action that a key runs, where it works and its built-in keys. This table is the one place
//! a key of the app is written: the shortcuts, the key hints, the shortcut sheets and the menus
//! read it through the QML `Keymap` (`tests/qml_literals.rs` fails on a key written anywhere else).
//!
//! An id is `<area>.<action>`, stable: a person's own keys are saved by it. Built-in keys always
//! stay; a person adds keys of their own beside them.

use crate::scope::Scope::{self, *};

/// The systems an action exists on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platforms {
    All,
    /// Only where the system draws the menu bar (macOS): the action is a menu bar item there.
    NativeMenuBar,
}

pub struct ActionDef {
    pub id: &'static str,
    pub scopes: &'static [Scope],
    pub keys: &'static [&'static str],
    pub platforms: Platforms,
}

const fn action(
    id: &'static str,
    scopes: &'static [Scope],
    keys: &'static [&'static str],
) -> ActionDef {
    ActionDef {
        id,
        scopes,
        keys,
        platforms: Platforms::All,
    }
}

const fn menu_bar(id: &'static str, keys: &'static [&'static str]) -> ActionDef {
    ActionDef {
        id,
        scopes: &[MenuBar],
        keys,
        platforms: Platforms::NativeMenuBar,
    }
}

const WORKSPACES: &[Scope] = &[Mail, Calendar];

pub const ACTIONS: &[ActionDef] = &[
    // The whole app.
    action("app.quit", &[App], &["Ctrl+Q"]),
    action("app.settings", &[App], &["Ctrl+,"]),
    action("app.commandPalette", &[App], &["Ctrl+K"]),
    action("app.goMail", &[App], &["G,M"]),
    action("app.goCalendar", &[App], &["G,C"]),
    action("app.back", &[App], &["Alt+Left"]),
    action("app.forward", &[App], &["Alt+Right"]),
    action("app.focusNext", &[App], &["F6"]),
    action("app.focusPrevious", &[App], &["Shift+F6"]),
    action("app.undo", &[Mail, Calendar, Compose], &["Z"]),
    menu_bar("app.newMessage", &["Ctrl+N"]),
    menu_bar("app.minimize", &["Ctrl+M"]),
    // Mail and Calendar alike.
    action("workspace.next", WORKSPACES, &["J"]),
    action("workspace.previous", WORKSPACES, &["K"]),
    action("workspace.search", WORKSPACES, &["/"]),
    action("workspace.toggleSidebar", WORKSPACES, &["L"]),
    action("workspace.shortcuts", WORKSPACES, &["?"]),
    action("workspace.account1", WORKSPACES, &["G,1"]),
    action("workspace.account2", WORKSPACES, &["G,2"]),
    action("workspace.account3", WORKSPACES, &["G,3"]),
    action("workspace.account4", WORKSPACES, &["G,4"]),
    action("workspace.account5", WORKSPACES, &["G,5"]),
    action("workspace.account6", WORKSPACES, &["G,6"]),
    action("workspace.account7", WORKSPACES, &["G,7"]),
    action("workspace.account8", WORKSPACES, &["G,8"]),
    action("workspace.account9", WORKSPACES, &["G,9"]),
    action(
        "view.zoomIn",
        &[Mail, Calendar, Preview],
        &["Ctrl++", "Ctrl+="],
    ),
    action("view.zoomOut", &[Mail, Calendar, Preview], &["Ctrl+-"]),
    action("view.zoomReset", &[Mail, Preview], &["Ctrl+0"]),
    // Mail.
    action("mail.open", &[Mail], &["Enter"]),
    action("mail.archive", &[Mail], &["E"]),
    action("mail.delete", &[Mail], &["#", "Delete"]),
    action("mail.star", &[Mail], &["S"]),
    action("mail.toggleRead", &[Mail], &["U"]),
    action("mail.move", &[Mail], &["V"]),
    action("mail.select", &[Mail], &["X"]),
    action("mail.selectDown", &[Mail], &["Shift+J"]),
    action("mail.selectUp", &[Mail], &["Shift+K"]),
    action("mail.selectAll", &[Mail], &["Ctrl+A"]),
    action("mail.details", &[Mail], &["I"]),
    action("mail.viewOriginal", &[Mail], &["Ctrl+U"]),
    action("mail.viewOptions", &[Mail], &["Shift+V"]),
    action("mail.togglePane", &[Mail], &["F8"]),
    action("mail.toggleFullView", &[Mail], &["Shift+F8"]),
    action("mail.goInbox", &[Mail], &["G,I"]),
    action("mail.goStarred", &[Mail], &["G,S"]),
    action("mail.goSent", &[Mail], &["G,T"]),
    action("mail.goDrafts", &[Mail], &["G,D"]),
    action("mail.goArchive", &[Mail], &["G,A"]),
    action("mail.compose", &[Mail], &["C"]),
    action("mail.reply", &[Mail], &["R"]),
    action("mail.replyAll", &[Mail], &["Shift+R"]),
    action("mail.replyList", &[Mail], &["Ctrl+Shift+L"]),
    action("mail.forward", &[Mail], &["F"]),
    // Calendar.
    action("calendar.newEvent", &[Calendar], &["N", "Ctrl+N"]),
    action("calendar.today", &[Calendar], &["T"]),
    action("calendar.dayView", &[Calendar], &["D"]),
    action("calendar.weekView", &[Calendar], &["W"]),
    action("calendar.monthView", &[Calendar], &["M"]),
    action("calendar.editEvent", &[Calendar], &["E"]),
    // A composer.
    action("compose.send", &[Compose], &["Ctrl+Enter"]),
    action("compose.sendAndArchive", &[Compose], &["Ctrl+Alt+Enter"]),
    action("compose.sendLater", &[Compose], &["Ctrl+Shift+L"]),
    action("compose.popOut", &[Compose], &["Ctrl+Shift+Enter"]),
    action("compose.attach", &[Compose], &["Ctrl+Shift+A"]),
    action("compose.externalEditor", &[Compose], &["Ctrl+Shift+E"]),
    // The text editor's formats.
    action("editor.bold", &[Editor], &["Ctrl+B"]),
    action("editor.italic", &[Editor], &["Ctrl+I"]),
    action("editor.underline", &[Editor], &["Ctrl+U"]),
    action("editor.strikethrough", &[Editor], &["Ctrl+Shift+X"]),
    action("editor.code", &[Editor], &["Ctrl+E"]),
    action("editor.link", &[Editor], &["Ctrl+K"]),
    action("editor.numberedList", &[Editor], &["Ctrl+Shift+7"]),
    action("editor.bulletedList", &[Editor], &["Ctrl+Shift+8"]),
    action("editor.quote", &[Editor], &["Ctrl+Shift+9"]),
    action("editor.indent", &[Editor], &["Ctrl+]"]),
    action("editor.outdent", &[Editor], &["Ctrl+["]),
    action("editor.clearFormatting", &[Editor], &["Ctrl+\\"]),
    action("editor.pasteAsText", &[Editor], &["Ctrl+Shift+V"]),
    action("editor.snippets", &[Editor], &["Ctrl+;"]),
    // Attachments, in a message, a composer and the previewer.
    action("attachment.save", &[Attachment, Preview], &["Ctrl+S"]),
    action("attachment.copy", &[Attachment, Preview], &["Ctrl+C"]),
    action("attachment.openInApp", &[Attachment, Preview], &["Ctrl+O"]),
    action("preview.actualSize", &[Preview], &["Ctrl+1"]),
    action("preview.playPause", &[Preview], &["K"]),
    action("preview.fullScreen", &[Preview], &["F"]),
    action("preview.saveAll", &[Preview], &["Ctrl+Shift+S"]),
    // The signature editor.
    action("signature.save", &[Signature], &["Ctrl+Enter"]),
    action("signature.askAi", &[Signature], &["Ctrl+J"]),
    action("signature.toggleHtml", &[Signature], &["Ctrl+Shift+H"]),
    // The window of a message's source.
    action("original.find", &[Original], &["Ctrl+F"]),
    action("original.findNext", &[Original], &["F3", "Ctrl+G"]),
    action(
        "original.findPrevious",
        &[Original],
        &["Shift+F3", "Ctrl+Shift+G"],
    ),
    action("original.save", &[Original], &["Ctrl+S"]),
    action("original.copySource", &[Original], &["Ctrl+Shift+C"]),
    // A dialog's confirm where a plain Enter may not (a destructive one, a text field).
    action("dialog.confirm", &[Dialog], &["Ctrl+Enter"]),
    // Booking.
    action("booking.save", &[Booking], &["Ctrl+S"]),
    action("booking.confirm", &[Booking], &["Ctrl+Enter"]),
];

/// The keys the app's controls keep for themselves, outside the keymap: moving the focus and the
/// cursor, closing, the text keys every editor knows, the context menu. A person cannot give one
/// to an action: a list, a field or a menu would stop working. Built-in keys may use them where
/// the control does not (Enter opens the thread under the list's cursor).
pub const RESERVED: &[&str] = &[
    "Esc",
    "Tab",
    "Shift+Tab",
    "Enter",
    "Shift+Enter",
    "Space",
    "Shift+Space",
    "Backspace",
    "Delete",
    "Left",
    "Right",
    "Up",
    "Down",
    "Shift+Left",
    "Shift+Right",
    "Shift+Up",
    "Shift+Down",
    "Home",
    "End",
    "PgUp",
    "PgDown",
    "Alt+Up",
    "Alt+Down",
    "Menu",
    "Shift+F10",
    "Ctrl+A",
    "Ctrl+C",
    "Ctrl+X",
    "Ctrl+V",
    "Ctrl+Z",
    "Ctrl+Shift+Z",
    "Ctrl+Y",
];
