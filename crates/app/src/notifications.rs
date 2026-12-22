//! Desktop notifications use the real profile's sync events. Capture, demo and offline
//! profiles never contact a notification daemon or change desktop background permissions.
pub(crate) mod booking_notice;
mod calendar_watch;
mod delivery;
mod reminders;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(bool, live_profile, READ, NOTIFY, cxx_name = "liveProfile")]
        #[qproperty(bool, background_allowed, READ, NOTIFY, cxx_name = "backgroundAllowed")]
        #[qproperty(bool, background_ready, READ, NOTIFY, cxx_name = "backgroundReady")]
        #[qproperty(bool, autostart, READ, NOTIFY)]
        type DesktopNotifications = super::DesktopNotificationsRust;

        #[qinvokable]
        fn configure(
            self: &DesktopNotifications,
            scope: &QString,
            accounts: &QString,
            twelve_hour: bool,
        );
        #[qinvokable]
        #[cxx_name = "setForeground"]
        fn set_foreground(self: &DesktopNotifications, foreground: bool);
        #[qinvokable]
        #[cxx_name = "setCalendarShown"]
        fn set_calendar_shown(self: &DesktopNotifications, shown: bool);
        #[qinvokable]
        #[cxx_name = "requestBackground"]
        fn request_background(self: Pin<&mut DesktopNotifications>, autostart: bool);
        /// The state the desktop holds, with no change where the desktop can be read (macOS
        /// Login Items: the person may have removed Hyperbox there). Where it cannot (the Linux
        /// portal), it asks again for `stored`, the person's last choice.
        #[qinvokable]
        #[cxx_name = "readBackground"]
        fn read_background(self: Pin<&mut DesktopNotifications>, stored: bool);
        #[qinvokable]
        #[cxx_name = "stillRunning"]
        fn still_running(self: &DesktopNotifications);
        /// A new version of Hyperbox; `button` is the next step's label, or empty for none.
        #[qinvokable]
        #[cxx_name = "updateAvailable"]
        fn update_available(
            self: &DesktopNotifications,
            title: &QString,
            body: &QString,
            button: &QString,
        );

        #[qsignal]
        fn activated(
            self: Pin<&mut DesktopNotifications>,
            kind: QString,
            account: f64,
            target: f64,
            detail: QString,
            token: QString,
        );
    }
    impl cxx_qt::Initialize for DesktopNotifications {}
    impl cxx_qt::Threading for DesktopNotifications {}
}

use std::collections::BTreeMap;
use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use hyperbox_core::contract::model::AccountId;
use tokio::sync::{mpsc, watch};

use crate::service::service;

/// "Notify me about" (Settings › Notifications): which new mail notifies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum Scope {
    All,
    People,
    Nothing,
}

#[derive(Clone, PartialEq, Eq)]
struct Preferences {
    scope: Scope,
    /// The accounts whose choice is not "Same as all accounts".
    accounts: BTreeMap<AccountId, Scope>,
    foreground: bool,
    /// The window shows the Calendar: a change cross-fades there, no notification (CR4).
    calendar_shown: bool,
    /// The locale's clock: "2:00 PM" or "14:00" in reminder summaries.
    twelve_hour: bool,
}

impl Preferences {
    fn scope(&self, account: AccountId) -> Scope {
        self.accounts.get(&account).copied().unwrap_or(self.scope)
    }

    /// Why new mail for this account gets no notification now, or `None` when it gets one.
    fn blocked(&self, account: AccountId) -> Option<&'static str> {
        if self.foreground {
            Some("the window is active")
        } else if self.scope(account) == Scope::Nothing {
            Some("Notify me about is Nothing")
        } else {
            None
        }
    }
}

/// `hyperbox --test-notification`: one notification titled "Hyperbox test" through the
/// same notifier as new mail, to check the desktop shows Hyperbox's notifications.
pub fn send_test_notification() -> i32 {
    let platform = crate::platform::current();
    platform.prepare_process();
    match notify_once("Hyperbox test", "Desktop notifications work.") {
        Ok(sent) => {
            println!("Sent a test notification ({sent}).");
            std::thread::sleep(platform.notification_linger());
            0
        }
        Err(e) => {
            eprintln!("hyperbox: {e}");
            1
        }
    }
}

/// One notification before the app starts, through the same notifier as new mail. Returns
/// the notifier's kind and the notification's id.
pub fn notify_once(summary: &str, body: &str) -> Result<String, String> {
    use hyperbox_desktop::notifications::{self as desktop, Category, Notice, Notifier};
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(async {
        let mut notifier = desktop::connect()
            .await
            .map_err(|e| format!("no desktop notification service: {e}"))?;
        let notice = Notice {
            summary,
            body,
            category: Category::Mail,
            buttons: &[],
        };
        let id = notifier
            .show(None, &notice)
            .await
            .map_err(|e| format!("the notification failed: {e}"))?;
        // The system may accept a request it will not show. Keep a failed permission query apart
        // from an explicit denial.
        if let Some(reason) = desktop::permission().test_notification_failure() {
            return Err(reason.into());
        }
        Ok(format!("{}, id {}", notifier.kind(), id.number()))
    })
}

pub struct DesktopNotificationsRust {
    live_profile: bool,
    background_allowed: bool,
    background_ready: bool,
    autostart: bool,
    requesting: bool,
    preferences: watch::Sender<Preferences>,
    requests: Option<mpsc::Sender<delivery::Request>>,
}

impl Default for DesktopNotificationsRust {
    fn default() -> Self {
        Self {
            live_profile: service().desktop_enabled(),
            background_allowed: false,
            background_ready: false,
            autostart: false,
            requesting: false,
            // Nothing notifies before the settings arrive.
            preferences: watch::channel(Preferences {
                scope: Scope::Nothing,
                accounts: BTreeMap::new(),
                foreground: true,
                calendar_shown: false,
                twelve_hour: false,
            })
            .0,
            requests: None,
        }
    }
}

// The QML engine drops the singleton before the executable exits. Give the worker
// a short chance to withdraw its native alerts while its D-Bus connection is alive.
static STOPPED: std::sync::Mutex<Option<std::sync::mpsc::Receiver<()>>> =
    std::sync::Mutex::new(None);

pub(crate) fn finish() {
    if let Some(done) = STOPPED.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = done.recv_timeout(std::time::Duration::from_millis(300));
    }
}

impl cxx_qt::Initialize for qobject::DesktopNotifications {
    fn initialize(mut self: Pin<&mut Self>) {
        if !self.live_profile {
            hyperbox_desktop::notifications::debug(|| {
                "off: demo, offline or tool profile (no desktop side effects)".into()
            });
            return;
        }
        let (send, receive) = mpsc::channel(4);
        self.as_mut().rust_mut().requests = Some(send);
        let (finished, done) = std::sync::mpsc::channel();
        *STOPPED.lock().unwrap_or_else(|e| e.into_inner()) = Some(done);
        let worker = delivery::run(
            self.qt_thread(),
            self.preferences.subscribe(),
            receive,
            service().engine.events(),
            crate::service::booking::bookings().notices(),
            hyperbox_desktop::notifications::connect,
        );
        service().spawn(async move {
            worker.await;
            let _ = finished.send(());
        });
    }
}

impl qobject::DesktopNotifications {
    /// `scope` is "all", "people" or "nothing"; `accounts` is a JSON list of
    /// `[account id, scope]` for the accounts with their own choice.
    fn configure(&self, scope: &QString, accounts: &QString, twelve_hour: bool) {
        let scope = serde_json::Value::String(scope.to_string());
        let (Ok(scope), Ok(accounts)) = (
            serde_json::from_value(scope),
            serde_json::from_str::<Vec<(AccountId, Scope)>>(&accounts.to_string()),
        ) else {
            log::warn!("notification settings ignored: they are not valid");
            return;
        };
        self.preferences.send_modify(|prefs| {
            prefs.scope = scope;
            prefs.accounts = accounts.into_iter().collect();
            prefs.twelve_hour = twelve_hour;
        });
    }

    fn set_foreground(&self, foreground: bool) {
        self.preferences
            .send_modify(|prefs| prefs.foreground = foreground);
    }

    fn set_calendar_shown(&self, shown: bool) {
        self.preferences
            .send_modify(|prefs| prefs.calendar_shown = shown);
    }

    fn still_running(&self) {
        self.request(delivery::Request::StillRunning);
    }

    fn update_available(&self, title: &QString, body: &QString, button: &QString) {
        let button = button.to_string();
        self.request(delivery::Request::AppUpdate {
            title: title.to_string(),
            body: body.to_string(),
            button: (!button.is_empty()).then_some(button),
        });
    }

    fn request(&self, request: delivery::Request) {
        if let Some(send) = &self.requests {
            let _ = send.try_send(request);
        }
    }

    fn request_background(self: Pin<&mut Self>, autostart: bool) {
        self.ask_background(hyperbox_desktop::notifications::request_background(
            autostart,
        ));
    }

    fn read_background(self: Pin<&mut Self>, stored: bool) {
        self.ask_background(hyperbox_desktop::notifications::read_background(stored));
    }

    /// Runs `ask` (a request or a read of the desktop's background permission) and shows its
    /// answer in `backgroundAllowed`, `autostart` and `backgroundReady`.
    fn ask_background<E: std::fmt::Display>(
        mut self: Pin<&mut Self>,
        ask: impl std::future::Future<
            Output = Result<hyperbox_desktop::notifications::BackgroundPermission, E>,
        > + Send
        + 'static,
    ) {
        if !self.live_profile || self.requesting {
            return;
        }
        self.as_mut().rust_mut().requesting = true;
        self.as_mut().rust_mut().background_ready = false;
        self.as_mut().background_ready_changed();
        let qt = self.qt_thread();
        service().spawn(async move {
            use hyperbox_desktop::notifications::debug;
            // The notifier never waits for this. A portal that does not answer (stopped,
            // restarting) must not leave the request open for the rest of the run.
            let permission =
                match tokio::time::timeout(std::time::Duration::from_secs(30), ask).await {
                    Ok(Ok(permission)) => {
                        debug(|| {
                            format!(
                                "background portal: background {}, autostart {}",
                                permission.background, permission.autostart
                            )
                        });
                        Some(permission)
                    }
                    Ok(Err(e)) => {
                        debug(|| format!("background portal failed: {e}"));
                        None
                    }
                    Err(_) => {
                        debug(|| "background portal did not answer in 30 s".into());
                        None
                    }
                };
            let _ = qt.queue(move |mut bridge| {
                {
                    let mut data = bridge.as_mut().rust_mut();
                    data.requesting = false;
                    data.background_allowed = permission.as_ref().is_some_and(|p| p.background);
                    data.autostart = permission.as_ref().is_some_and(|p| p.autostart);
                    data.background_ready = true;
                }
                bridge.as_mut().background_allowed_changed();
                bridge.as_mut().autostart_changed();
                bridge.as_mut().background_ready_changed();
            });
        });
    }
}
