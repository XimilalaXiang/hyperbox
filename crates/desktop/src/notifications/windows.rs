//! Windows: toast notifications (`Windows.UI.Notifications`) under this profile's app identity,
//! which `windows::install::register` writes at start (its name and icon). Each toast carries its
//! number as its tag, in one group, so a show with `replaces` updates it in place and a close
//! removes it from the Notification Center. A click (on the toast or a button) and a dismiss
//! come back while the app runs; a click on a toast that the Notification Center kept after the
//! app quit starts Hyperbox.
//!
//! Also the start at login: the `Run` key (`windows::install`). Windows lets every app run on
//! with no window.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::sync::mpsc;
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{
    NotificationSetting, ToastActivatedEventArgs, ToastDismissalReason, ToastDismissedEventArgs,
    ToastNotification, ToastNotificationManager, ToastNotifier,
};
use windows::core::{HSTRING, IInspectable, Interface};

use super::{
    BackgroundPermission, Capabilities, Error, Notice, NoticeEvent, NoticeId, Notifier, Permission,
    Result,
};
use hyperbox_core::profile::APP_ID;

/// The service name in [`NoticeId`]s.
const SERVICE: &str = "windows";
/// The group of every toast of this process.
const GROUP: &str = "mail";
/// A button's activation argument: this, then the button's action.
const ACTION: &str = "action:";
/// The toast's default activation argument: this, then its notice number.
const NOTICE: &str = "notice:";
/// The activation argument's value for this process: a toast from an earlier run must not act on a
/// notice that happens to have the same number in this one.
const RUN: &str = "run:";
static RUN_ID: OnceLock<String> = OnceLock::new();
/// The notices of the connected [`System`], for a COM activation that arrives on its own thread.
/// `shown` keeps an id after its WinRT event, so the other activation path does not raise the
/// window a second time for a `join` button or another action.
static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);

struct Active {
    sender: mpsc::UnboundedSender<NoticeEvent>,
    shown: HashSet<u32>,
}

fn failed(what: &str, e: windows::core::Error) -> Error {
    Error(format!("Windows could not {what}: {}", e.message()))
}

fn notifier() -> windows::core::Result<ToastNotifier> {
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))
}

/// Turns the WinRT notification setting into Hyperbox's three answers. A failed query is unknown,
/// not a denial.
fn classify<E>(setting: std::result::Result<NotificationSetting, E>) -> Permission {
    match setting {
        Ok(s) if s == NotificationSetting::Enabled => Permission::Allowed,
        Ok(_) => Permission::Denied,
        Err(_) => Permission::Unknown,
    }
}

/// What Windows reports for Hyperbox's notification permission.
pub fn permission() -> Permission {
    classify(notifier().and_then(|n| n.Setting()))
}

/// What Windows reports, as the state Settings shows.
pub fn state() -> crate::system::Notifications {
    permission().state()
}

impl Permission {
    /// The state that Settings shows for the permission Windows reported.
    fn state(self) -> crate::system::Notifications {
        use crate::system::Notifications;
        match self {
            Permission::Allowed => Notifications::On,
            Permission::Denied => Notifications::Off,
            Permission::Unknown => Notifications::Unknown,
        }
    }
}

fn run_id() -> &'static str {
    RUN_ID.get_or_init(|| {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        format!("{}-{nanos}", std::process::id())
    })
}

/// The notice and button action in a toast activation argument. `None` for an older toast, or a
/// toast from an earlier process, so it only raises the window and never acts on a new notice.
fn decode_activation(arguments: &str) -> Option<(NoticeId, Option<String>)> {
    let mut id = None;
    let mut action = None;
    let mut run = None;
    for part in arguments.split('|') {
        if let Some(rest) = part.strip_prefix(ACTION) {
            action = Some(rest.to_owned());
        } else if let Some(rest) = part.strip_prefix(NOTICE) {
            id = rest.parse::<u32>().ok().map(|n| NoticeId::new(SERVICE, n));
        } else if let Some(rest) = part.strip_prefix(RUN) {
            run = Some(rest);
        }
    }
    if !run.is_some_and(|r| r == run_id()) {
        return None;
    }
    id.map(|id| (id, action))
}

/// Passes a COM toast activation to the connected notifier. Returns false when the arguments are
/// from another run or an older toast, when this process is not showing that notice, or when it
/// has no notifier. The caller then raises the window as the fallback.
pub fn toast_activated(arguments: &str) -> bool {
    let Some((id, action)) = decode_activation(arguments) else {
        return false;
    };
    let sender = {
        let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(active) = active.as_mut() else {
            return false;
        };
        if !active.shown.contains(&id.number()) {
            return false;
        }
        active.sender.clone()
    };
    sender
        .send(NoticeEvent::Activated {
            id,
            token: None,
            action,
        })
        .is_ok()
}

/// The toasts of this app identity.
pub struct System {
    notifier: ToastNotifier,
    sender: mpsc::UnboundedSender<NoticeEvent>,
    events: mpsc::UnboundedReceiver<NoticeEvent>,
    next: u32,
    /// The toasts on show: their events come only while their object lives.
    shown: HashMap<u32, ToastNotification>,
}

pub async fn connect() -> Result<System> {
    let notifier = notifier().map_err(|e| failed("open its notifications", e))?;
    let (sender, events) = mpsc::unbounded_channel();
    *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Active {
        sender: sender.clone(),
        shown: HashSet::new(),
    });
    Ok(System {
        notifier,
        sender,
        events,
        next: 1,
        shown: HashMap::new(),
    })
}

/// Text as XML character data or an attribute value.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Control characters other than line breaks are not XML.
            c if c.is_control() && c != '\n' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// The toast's XML: the summary, the body and the buttons. Both the body and each button carry
/// this run and the notice number, because a COM activation receives only the argument, never the
/// tag.
fn toast_xml(number: u32, notice: &Notice<'_>) -> String {
    let run = run_id();
    let mut xml = format!(
        "<toast launch=\"{RUN}{run}|{NOTICE}{number}\"><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text>\
         </binding></visual>",
        escape(notice.summary),
        escape(notice.body)
    );
    if !notice.buttons.is_empty() {
        xml.push_str("<actions>");
        for (action, label) in notice.buttons {
            xml.push_str(&format!(
                "<action content=\"{}\" arguments=\"{ACTION}{}|{RUN}{run}|{NOTICE}{number}\" activationType=\"foreground\"/>",
                escape(label),
                escape(action)
            ));
        }
        xml.push_str("</actions>");
    }
    xml.push_str("</toast>");
    xml
}

impl System {
    fn toast(&self, number: u32, notice: &Notice<'_>) -> windows::core::Result<ToastNotification> {
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(toast_xml(number, notice)))?;
        let toast = ToastNotification::CreateToastNotification(&document)?;
        toast.SetTag(&HSTRING::from(number.to_string()))?;
        toast.SetGroup(&HSTRING::from(GROUP))?;
        let id = NoticeId::new(SERVICE, number);
        let sender = self.sender.clone();
        toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
            move |_, args| {
                let arguments = args
                    .as_ref()
                    .and_then(|a| a.cast::<ToastActivatedEventArgs>().ok())
                    .and_then(|a| a.Arguments().ok())
                    .map(|a| a.to_string())
                    .unwrap_or_default();
                if let Some((id, action)) = decode_activation(&arguments) {
                    let _ = sender.send(NoticeEvent::Activated {
                        id,
                        token: None,
                        action,
                    });
                }
                Ok(())
            },
        ))?;
        let sender = self.sender.clone();
        toast.Dismissed(&TypedEventHandler::<
            ToastNotification,
            ToastDismissedEventArgs,
        >::new(move |_, args| {
            // A toast that timed out or that the app hid stays in the Notification Center.
            let closed = args
                .as_ref()
                .and_then(|a| a.Reason().ok())
                .is_some_and(|r| r == ToastDismissalReason::UserCanceled);
            if closed {
                let _ = sender.send(NoticeEvent::Closed(id.clone()));
            }
            Ok(())
        }))?;
        Ok(toast)
    }
}

impl Notifier for System {
    fn kind(&self) -> &'static str {
        SERVICE
    }

    async fn capabilities(&mut self) -> Result<Capabilities> {
        Ok(Capabilities {
            actions: true,
            body_markup: false,
            persistence: true,
        })
    }

    async fn show(&mut self, replaces: Option<&NoticeId>, notice: &Notice<'_>) -> Result<NoticeId> {
        let number = match replaces {
            Some(id) if id.service() == SERVICE => id.number(),
            _ => {
                let number = self.next;
                self.next += 1;
                number
            }
        };
        let toast = self
            .toast(number, notice)
            .map_err(|e| failed("make a notification", e))?;
        self.notifier
            .Show(&toast)
            .map_err(|e| failed("show a notification", e))?;
        if let Some(active) = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            active.shown.insert(number);
        }
        self.shown.insert(number, toast);
        Ok(NoticeId::new(SERVICE, number))
    }

    async fn close(&mut self, id: &NoticeId) -> Result<()> {
        if id.service() != SERVICE || self.shown.remove(&id.number()).is_none() {
            return Ok(());
        }
        if let Some(active) = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            active.shown.remove(&id.number());
        }
        ToastNotificationManager::History()
            .and_then(|h| {
                h.RemoveGroupedTagWithId(
                    &HSTRING::from(id.number().to_string()),
                    &HSTRING::from(GROUP),
                    &HSTRING::from(APP_ID),
                )
            })
            .map_err(|e| failed("remove a notification", e))
    }

    async fn close_all(&mut self) {
        self.shown.clear();
        if let Some(active) = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            active.shown.clear();
        }
        let _ = ToastNotificationManager::History()
            .and_then(|h| h.RemoveGroupWithId(&HSTRING::from(GROUP), &HSTRING::from(APP_ID)));
    }

    /// A clicked or closed toast is gone from the screen: its object goes too.
    async fn next_event(&mut self) -> Option<NoticeEvent> {
        let event = self.events.recv().await?;
        if let NoticeEvent::Activated { id, .. } | NoticeEvent::Closed(id) = &event {
            self.shown.remove(&id.number());
        }
        Some(event)
    }
}

/// A Windows app may run on with no window. `autostart` adds this executable to the person's
/// startup apps, or removes it; the answer is the state after that.
pub async fn request_background(autostart: bool) -> Result<BackgroundPermission> {
    let exe = std::env::current_exe().map_err(|e| Error(e.to_string()))?;
    crate::windows::install::set_login(&exe, autostart).map_err(Error)?;
    read_background(autostart).await
}

/// The state now: Hyperbox follows the startup apps list, where the person can turn it off.
pub async fn read_background(_stored: bool) -> Result<BackgroundPermission> {
    Ok(BackgroundPermission {
        background: true,
        autostart: crate::windows::install::starts_at_login(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notifications::Category;

    #[test]
    fn the_toast_escapes_its_text_and_lists_its_buttons() {
        let notice = Notice {
            summary: "Sam <sam@example.com>",
            body: "R&D \"plans\"\u{7}",
            category: Category::MailArrived,
            buttons: &[("archive", "Archive")],
        };
        let xml = toast_xml(1, &notice);
        assert!(
            xml.contains("<text>Sam &lt;sam@example.com&gt;</text>"),
            "{xml}"
        );
        assert!(
            xml.contains("<text>R&amp;D &quot;plans&quot; </text>"),
            "{xml}"
        );
        let run = run_id();
        assert!(
            xml.contains(&format!("launch=\"run:{run}|notice:1\"")),
            "{xml}"
        );
        assert!(
            xml.contains(&format!(
                "content=\"Archive\" arguments=\"action:archive|run:{run}|notice:1\""
            )),
            "{xml}"
        );
    }

    #[test]
    fn a_com_activation_with_the_shown_notice_reaches_the_notifier() {
        let (sender, mut events) = mpsc::unbounded_channel();
        *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Active {
            sender,
            shown: HashSet::from([7]),
        });
        let run = run_id();
        let current = format!("action:archive|run:{run}|notice:7");
        assert!(toast_activated(&current));
        assert_eq!(
            events.try_recv().unwrap(),
            NoticeEvent::Activated {
                id: NoticeId::new(SERVICE, 7),
                token: None,
                action: Some("archive".into()),
            }
        );
        assert!(!toast_activated(&format!(
            "action:archive|run:{run}|notice:8"
        )));
        // The same notice number in a new run must not receive the old toast's action.
        assert!(!toast_activated("action:archive|run:old-run|notice:7"));
        *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    #[test]
    fn activation_arguments_identify_the_notice_and_button() {
        let run = run_id();
        let (id, action) = decode_activation(&format!("run:{run}|notice:7")).unwrap();
        assert_eq!(id, NoticeId::new(SERVICE, 7));
        assert_eq!(action, None);

        let (id, action) =
            decode_activation(&format!("action:archive|run:{run}|notice:12")).unwrap();
        assert_eq!(id, NoticeId::new(SERVICE, 12));
        assert_eq!(action.as_deref(), Some("archive"));

        assert!(decode_activation("").is_none());
        assert!(decode_activation("action:archive").is_none());
        assert!(decode_activation("action:archive|run:old-run|notice:12").is_none());
    }

    #[test]
    fn notification_permission_keeps_enabled_disabled_and_failed_queries_apart() {
        assert_eq!(
            classify::<()>(Ok(NotificationSetting::Enabled)),
            Permission::Allowed
        );
        assert_eq!(
            classify::<()>(Ok(NotificationSetting::DisabledForApplication)),
            Permission::Denied
        );
        assert_eq!(classify::<()>(Err(())), Permission::Unknown);

        assert_eq!(
            classify::<()>(Ok(NotificationSetting::Enabled)).state(),
            crate::system::Notifications::On
        );
        assert_eq!(
            classify::<()>(Ok(NotificationSetting::DisabledForApplication)).state(),
            crate::system::Notifications::Off
        );
        assert_eq!(
            classify::<()>(Err(())).state(),
            crate::system::Notifications::Unknown
        );
    }
}
