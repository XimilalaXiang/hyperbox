//! macOS: [`Mac`] shows notifications through UserNotifications (`UNUserNotificationCenter`), and
//! [`request_background`] answers with the login item state (`SMAppService`).
//!
//! macOS shows notifications only for an app bundle with a bundle identifier: a bare binary
//! (`cargo run`) has no notification center, and [`connect`] says so. A request with the
//! identifier of a shown notification replaces it in place, so a [`NoticeId`]'s number is the
//! identifier `hyperbox-<number>`. The delegate reports a click (the default action), a button
//! (its action identifier) or a dismiss (every category asks for the custom dismiss action), and
//! the center shows a banner also while the app is in front: the delivery rules above the trait
//! decide what is shown.

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, define_class, msg_send};
use objc2_foundation::{NSArray, NSBundle, NSError, NSObject, NSObjectProtocol, NSSet, NSString};
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use objc2_user_notifications::{
    UNMutableNotificationContent, UNNotification, UNNotificationAction,
    UNNotificationActionOptions, UNNotificationCategory, UNNotificationCategoryOptions,
    UNNotificationDefaultActionIdentifier, UNNotificationDismissActionIdentifier,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNNotificationSound, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use tokio::sync::mpsc;

use super::{
    BackgroundPermission, Capabilities, Error, Notice, NoticeEvent, NoticeId, Notifier, Permission,
    Result,
};

const SERVICE: &str = "macos";
/// The identifier prefix of every request this process adds.
const PREFIX: &str = "hyperbox-";
/// The category of a notification with no buttons.
const PLAIN_CATEGORY: &str = "hyperbox";

/// The one delegate of the process, kept for the center, which holds it weakly.
struct DelegateCell(Retained<Delegate>);

// SAFETY: the center calls the delegate on the main thread; this process only holds the
// reference and never calls into it.
unsafe impl Send for DelegateCell {}
unsafe impl Sync for DelegateCell {}

static DELEGATE: OnceLock<DelegateCell> = OnceLock::new();
/// The events the delegate reports, for the one connected [`Mac`].
static EVENTS: Mutex<Option<mpsc::UnboundedSender<NoticeEvent>>> = Mutex::new(None);

struct Ivars;

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and `Delegate` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "HyperboxNotificationDelegate"]
    #[ivars = Ivars]
    struct Delegate;

    // SAFETY: the protocol has no safety requirements.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: the method signatures match the protocol.
    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            handler: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            handler.call((UNNotificationPresentationOptions::Banner
                | UNNotificationPresentationOptions::List
                | UNNotificationPresentationOptions::Sound,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            handler: &block2::DynBlock<dyn Fn()>,
        ) {
            let identifier = response.notification().request().identifier().to_string();
            let action = response.actionIdentifier().to_string();
            // SAFETY: the framework defines both constants for the life of the process.
            let (dismiss, default) = unsafe {
                (
                    UNNotificationDismissActionIdentifier.to_string(),
                    UNNotificationDefaultActionIdentifier.to_string(),
                )
            };
            if let Some(id) = notice_id(&identifier) {
                let event = if action == dismiss {
                    NoticeEvent::Closed(id)
                } else {
                    NoticeEvent::Activated {
                        id,
                        token: None,
                        action: (action != default).then_some(action),
                    }
                };
                if let Some(events) = EVENTS.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                    let _ = events.send(event);
                }
            }
            handler.call(());
        }
    }
);

impl Delegate {
    fn new() -> Retained<Self> {
        let this = Self::alloc().set_ivars(Ivars);
        // SAFETY: NSObject's init takes no arguments.
        unsafe { msg_send![super(this), init] }
    }
}

/// The [`NoticeId`] of a request identifier this process made.
fn notice_id(identifier: &str) -> Option<NoticeId> {
    let number = identifier.strip_prefix(PREFIX)?.parse().ok()?;
    Some(NoticeId::new(SERVICE, number))
}

/// Whether macOS lets this app show notifications. The center accepts a request even when it will
/// not show it (the person turned them off for the app), so a check of the setup asks this.
pub fn permission() -> Permission {
    use crate::system::Notifications;
    match crate::macos::system::notifications() {
        None => Permission::Unknown,
        Some(s) if matches!(s.notifications, Notifications::On | Notifications::Quiet) => {
            Permission::Allowed
        }
        Some(_) => Permission::Denied,
    }
}

fn identifier(id: &NoticeId) -> Retained<NSString> {
    NSString::from_str(&format!("{PREFIX}{}", id.number()))
}

/// The notification center of this app bundle.
pub struct Mac {
    events: mpsc::UnboundedReceiver<NoticeEvent>,
    next: u32,
    /// The button sets registered as categories, by category identifier.
    categories: BTreeMap<String, Vec<(String, String)>>,
}

/// The notifier for this desktop.
pub type System = Mac;

pub async fn connect() -> Result<System> {
    Mac::connect()
}

impl Mac {
    /// Connects to the center of this app bundle. Outside a bundle (a bare binary) there is no
    /// center, and the result is an error.
    pub fn connect() -> Result<Self> {
        if NSBundle::mainBundle().bundleIdentifier().is_none() {
            return Err(Error(
                "Hyperbox runs outside an app bundle: macOS shows notifications only for an app bundle"
                    .into(),
            ));
        }
        let center = UNUserNotificationCenter::currentNotificationCenter();
        let delegate = DELEGATE.get_or_init(|| DelegateCell(Delegate::new()));
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate.0)));
        let asked = RcBlock::new(|granted: objc2::runtime::Bool, error: *mut NSError| {
            if !granted.as_bool() {
                // SAFETY: the center passes a valid NSError or null.
                let reason =
                    unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string());
                log::warn!(
                    "macOS notifications are not allowed: {}",
                    reason.unwrap_or_else(|| "the person did not allow them".into())
                );
            }
        });
        center.requestAuthorizationWithOptions_completionHandler(
            crate::macos::system::authorization_options(),
            &asked,
        );
        let (send, events) = mpsc::unbounded_channel();
        *EVENTS.lock().unwrap_or_else(|e| e.into_inner()) = Some(send);
        let mut mac = Self {
            events,
            next: 1,
            categories: BTreeMap::new(),
        };
        mac.register_category(PLAIN_CATEGORY, &[]);
        Ok(mac)
    }

    /// The category of these buttons, registered with the center when new. Every category asks
    /// for the custom dismiss action, so a close is reported.
    fn category(&mut self, buttons: &[(&str, &str)]) -> String {
        if buttons.is_empty() {
            return PLAIN_CATEGORY.into();
        }
        let id = format!(
            "{PLAIN_CATEGORY}:{}",
            buttons
                .iter()
                .map(|(action, _)| *action)
                .collect::<Vec<_>>()
                .join(",")
        );
        if !self.categories.contains_key(&id) {
            self.register_category(&id, buttons);
        }
        id
    }

    fn register_category(&mut self, id: &str, buttons: &[(&str, &str)]) {
        self.categories.insert(
            id.to_owned(),
            buttons
                .iter()
                .map(|(action, label)| (action.to_string(), label.to_string()))
                .collect(),
        );
        let categories: Vec<Retained<UNNotificationCategory>> = self
            .categories
            .iter()
            .map(|(id, buttons)| {
                let actions: Vec<Retained<UNNotificationAction>> = buttons
                    .iter()
                    .map(|(action, label)| {
                        UNNotificationAction::actionWithIdentifier_title_options(
                            &NSString::from_str(action),
                            &NSString::from_str(label),
                            UNNotificationActionOptions::Foreground,
                        )
                    })
                    .collect();
                UNNotificationCategory::categoryWithIdentifier_actions_intentIdentifiers_options(
                    &NSString::from_str(id),
                    &NSArray::from_retained_slice(&actions),
                    &NSArray::new(),
                    UNNotificationCategoryOptions::CustomDismissAction,
                )
            })
            .collect();
        UNUserNotificationCenter::currentNotificationCenter()
            .setNotificationCategories(&NSSet::from_retained_slice(&categories));
    }
}

impl Notifier for Mac {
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
        let id = match replaces.filter(|id| id.service() == SERVICE) {
            Some(id) => id.clone(),
            None => {
                let id = NoticeId::new(SERVICE, self.next);
                self.next += 1;
                id
            }
        };
        let category = self.category(notice.buttons);
        let (done, result) = std::sync::mpsc::channel::<Option<String>>();
        // The Objective-C objects live in this block only: the future stays `Send`. The center
        // keeps its own copy of the completion block.
        {
            let content = UNMutableNotificationContent::new();
            content.setTitle(&NSString::from_str(notice.summary));
            content.setBody(&NSString::from_str(notice.body));
            content.setCategoryIdentifier(&NSString::from_str(&category));
            content.setSound(Some(&UNNotificationSound::defaultSound()));
            let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
                &identifier(&id),
                &content,
                None,
            );
            let added = RcBlock::new(move |error: *mut NSError| {
                // SAFETY: the center passes a valid NSError or null.
                let failure =
                    unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string());
                let _ = done.send(failure);
            });
            UNUserNotificationCenter::currentNotificationCenter()
                .addNotificationRequest_withCompletionHandler(&request, Some(&added));
        }
        let outcome = tokio::task::spawn_blocking(move || {
            result
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap_or_else(|_| Some("the notification center did not answer".into()))
        })
        .await
        .map_err(|e| Error(e.to_string()))?;
        match outcome {
            None => Ok(id),
            Some(reason) => Err(Error(reason)),
        }
    }

    async fn close(&mut self, id: &NoticeId) -> Result<()> {
        if id.service() != SERVICE {
            return Ok(());
        }
        let ids = NSArray::from_retained_slice(&[identifier(id)]);
        let center = UNUserNotificationCenter::currentNotificationCenter();
        center.removeDeliveredNotificationsWithIdentifiers(&ids);
        center.removePendingNotificationRequestsWithIdentifiers(&ids);
        Ok(())
    }

    async fn close_all(&mut self) {
        let center = UNUserNotificationCenter::currentNotificationCenter();
        center.removeAllDeliveredNotifications();
        center.removeAllPendingNotificationRequests();
    }

    async fn next_event(&mut self) -> Option<NoticeEvent> {
        self.events.recv().await
    }
}

/// A Mac app keeps running with no window (the Dock shows it), so the background is always
/// allowed. `autostart` registers the app as a login item (System Settings › General › Login
/// Items), or removes it; the answer is the item's state after that. A bare binary cannot be a
/// login item: the answer is then "no".
pub async fn request_background(autostart: bool) -> Result<BackgroundPermission> {
    let autostart = tokio::task::spawn_blocking(move || login_item(autostart))
        .await
        .map_err(|e| Error(e.to_string()))?;
    Ok(BackgroundPermission {
        background: true,
        autostart,
    })
}

/// The state now, with no change: Hyperbox follows what the person set in Login Items, and never
/// registers again an item the person removed there. `stored` (the app's own choice) plays no
/// part: the login items list is the truth.
pub async fn read_background(_stored: bool) -> Result<BackgroundPermission> {
    let autostart = tokio::task::spawn_blocking(|| {
        matches!(
            crate::macos::system::login(),
            crate::system::Login::On | crate::system::Login::Approval
        )
    })
    .await
    .map_err(|e| Error(e.to_string()))?;
    Ok(BackgroundPermission {
        background: true,
        autostart,
    })
}

/// Sets the login item to `wanted` and returns whether it is registered. A registered item that
/// waits for the person's approval in Login Items counts as on: Settings shows that wait.
fn login_item(wanted: bool) -> bool {
    if NSBundle::mainBundle().bundleIdentifier().is_none() {
        return false;
    }
    // SAFETY: SMAppService's main app service exists for every app bundle; register and
    // unregister only change the login items list.
    unsafe {
        let service = SMAppService::mainAppService();
        let on = matches!(
            service.status(),
            SMAppServiceStatus::Enabled | SMAppServiceStatus::RequiresApproval
        );
        if wanted && !on {
            if let Err(e) = service.registerAndReturnError() {
                log::warn!(
                    "Hyperbox could not become a login item: {}",
                    e.localizedDescription()
                );
            }
        } else if !wanted && on {
            if let Err(e) = service.unregisterAndReturnError() {
                log::warn!("Hyperbox stays a login item: {}", e.localizedDescription());
            }
        }
        matches!(
            service.status(),
            SMAppServiceStatus::Enabled | SMAppServiceStatus::RequiresApproval
        )
    }
}
