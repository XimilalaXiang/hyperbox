//! Windows toast activation: the unwrapped desktop app's COM class for toast clicks. The class
//! ID matches the Start menu shortcut and the app identity (`windows::shortcut` and `install`).
//! Windows calls `Activate` when the person clicks a toast, including while it starts Hyperbox.

use std::ffi::c_void;
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_POINTER};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoInitializeEx, CoRegisterClassObject,
    CoRevokeClassObject, IClassFactory, IClassFactory_Impl,
};
use windows::Win32::UI::Notifications::{
    INotificationActivationCallback, INotificationActivationCallback_Impl,
    NOTIFICATION_USER_INPUT_DATA,
};
use windows::core::{BOOL, GUID, IUnknown, Interface, PCWSTR, Ref, Result};

/// The activator class ID for this profile's app identity. Derived from `APP_ID` so release and
/// development profiles, and future versions of one profile, keep the same registration.
pub fn activator_clsid() -> GUID {
    let mut hash: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for byte in hyperbox_core::profile::APP_ID.bytes() {
        hash ^= u128::from(byte);
        hash = hash.wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
    }
    let mut bytes = hash.to_le_bytes();
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    GUID::from_u128(u128::from_le_bytes(bytes))
}

/// The class ID as the registry and shortcut properties spell it.
pub fn activator_clsid_string() -> String {
    format!("{{{:?}}}", activator_clsid())
}

static STATE: Mutex<State> = Mutex::new(State {
    pending: Vec::new(),
    handler: None,
});
static STARTED: OnceLock<()> = OnceLock::new();

struct State {
    pending: Vec<String>,
    handler: Option<Arc<dyn Fn(&str) + Send + Sync>>,
}

/// Calls `handler` with the COM activation arguments when Windows activates a toast. The handler
/// is set after the main window exists; an activation that Windows started this process for waits
/// until then.
pub fn set_handler(handler: impl Fn(&str) + Send + Sync + 'static) {
    let handler: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(handler);
    let pending = {
        let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        state.handler = Some(handler.clone());
        std::mem::take(&mut state.pending)
    };
    for arguments in pending {
        handler(&arguments);
    }
}

fn activated(arguments: String) {
    let handler = {
        let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        match &state.handler {
            Some(handler) => Some(handler.clone()),
            None => {
                state.pending.push(arguments);
                return;
            }
        }
    };
    if let Some(handler) = handler {
        handler(&arguments);
    }
}

#[windows::core::implement(IClassFactory, INotificationActivationCallback)]
struct Activator;

impl IClassFactory_Impl for Activator_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<'_, IUnknown>,
        iid: *const GUID,
        object: *mut *mut c_void,
    ) -> Result<()> {
        if !outer.is_null() {
            return Err(windows::core::Error::from_hresult(CLASS_E_NOAGGREGATION));
        }
        if iid.is_null() || object.is_null() {
            return Err(windows::core::Error::from_hresult(E_POINTER));
        }
        let callback: INotificationActivationCallback = Activator.into();
        // SAFETY: COM passes valid `iid` and `object` pointers to CreateInstance.
        unsafe { callback.query(iid, object) }.ok()
    }

    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        Ok(())
    }
}

impl INotificationActivationCallback_Impl for Activator_Impl {
    fn Activate(
        &self,
        _app_usermodel_id: &PCWSTR,
        invoked_args: &PCWSTR,
        _data: *const NOTIFICATION_USER_INPUT_DATA,
        _count: u32,
    ) -> Result<()> {
        // SAFETY: COM owns the NUL-terminated argument string for this call.
        let arguments = unsafe { invoked_args.to_string() }.unwrap_or_default();
        activated(arguments);
        Ok(())
    }
}

struct Registration {
    _factory: IClassFactory,
    cookie: u32,
}

impl Drop for Registration {
    fn drop(&mut self) {
        // SAFETY: the cookie came from CoRegisterClassObject on this thread.
        let _ = unsafe { CoRevokeClassObject(self.cookie) };
    }
}

/// Registers the COM toast activator on a thread of its own. Call once, for the real profile.
/// The registration does not block the caller; a failure is logged from the thread.
pub fn start() {
    STARTED.get_or_init(|| {
        let spawned = std::thread::Builder::new()
            .name("toast-activator".into())
            .spawn(move || match register() {
                Ok(registration) => {
                    // Keep the factory and this COM apartment alive for the life of the process;
                    // the main function ends the whole process explicitly.
                    std::mem::forget(registration);
                    loop {
                        std::thread::park();
                    }
                }
                Err(error) => log::warn!("the Windows toast activator did not start: {error}"),
            });
        if let Err(error) = spawned {
            log::warn!("the Windows toast activator thread did not start: {error}");
        }
    });
}

fn register() -> std::result::Result<Registration, String> {
    // SAFETY: this thread starts here and has no other COM initialization.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
        .ok()
        .map_err(|e| format!("COM initialization for toast activation: {e}"))?;
    let factory: IClassFactory = Activator.into();
    // SAFETY: `factory` lives in the returned Registration for the process's life.
    let cookie = unsafe {
        CoRegisterClassObject(
            &activator_clsid(),
            &factory,
            CLSCTX_LOCAL_SERVER,
            windows::Win32::System::Com::REGCLS_MULTIPLEUSE,
        )
    }
    .map_err(|e| format!("registering the toast activator class: {e}"))?;
    Ok(Registration {
        _factory: factory,
        cookie,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance};
    use windows::core::HSTRING;

    #[test]
    fn every_profile_has_a_stable_activator_class_id() {
        let id = activator_clsid();
        assert_eq!(id, activator_clsid());
        assert_ne!(id, GUID::from_u128(0));
        let text = activator_clsid_string();
        assert!(text.starts_with('{') && text.ends_with('}'), "{text}");
    }

    #[test]
    fn a_registered_activator_passes_the_invoked_arguments_to_the_handler() {
        let (raised, calls) = std::sync::mpsc::channel();
        set_handler(move |arguments| {
            let _ = raised.send(arguments.to_owned());
        });
        start();
        let caller = std::thread::spawn(|| {
            // SAFETY: this test thread initializes COM for its own call.
            unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                let callback: INotificationActivationCallback = loop {
                    match CoCreateInstance(
                        &activator_clsid(),
                        None::<&IUnknown>,
                        CLSCTX_LOCAL_SERVER,
                    ) {
                        Ok(callback) => break callback,
                        Err(_) if std::time::Instant::now() < deadline => {
                            std::thread::sleep(std::time::Duration::from_millis(20));
                        }
                        Err(error) => panic!("the activator was not registered: {error}"),
                    }
                };
                callback
                    .Activate(
                        PCWSTR::null(),
                        &HSTRING::from("action:archive|notice:7"),
                        &[],
                    )
                    .unwrap();
                windows::Win32::System::Com::CoUninitialize();
            }
        });
        assert_eq!(
            calls
                .recv_timeout(std::time::Duration::from_secs(5))
                .expect("the COM activation reached the handler"),
            "action:archive|notice:7"
        );
        caller.join().unwrap();
    }
}
