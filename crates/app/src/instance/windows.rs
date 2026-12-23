//! The single instance on Windows. The profile's lock is a file in its data folder
//! (`launcher.lock`, `LockFileEx` through `File::try_lock`): Windows cannot lock a folder, and
//! the system drops the lock when the process ends, also when it was killed. A second start
//! hands its launch to the owner through a local named pipe (`ipc::pipe_name`), as a Unix start
//! does through the launcher socket: the same payload, read on a thread of the owner.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GetLastError, HANDLE,
    INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{PIPE_ACCESS_INBOUND, ReadFile};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_MESSAGE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_MESSAGE, PIPE_WAIT,
};

use super::{SOCKET, ffi, payload};
use hyperbox_desktop::launch::Launch;

/// The lock file's name in the profile's data folder.
const LOCK: &str = "launcher.lock";
/// The longest launch the owner reads: a payload is at most about 33 KiB (`payload`).
const MAX_PAYLOAD: usize = 64 * 1024;

pub struct Instance {
    // Keep the lock until the process ends, with the mail service and its SQLite connections.
    _lock: File,
    /// The pipe's name: `stop_accepting` connects to it to wake the reader.
    name: String,
    pipe: Pipe,
    /// A session-wide pipe for a COM server that DCOM started beside an elevated instance.
    activation_pipe: Option<Pipe>,
    /// The thread that reads the pipe, from `watch` on.
    reader: std::sync::Mutex<Option<std::thread::JoinHandle<()>>>,
    stopped: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// The pipe instance that waits for the next launch, and whether it is closed.
struct Pipe(HANDLE, std::sync::atomic::AtomicBool);

// SAFETY: a pipe handle can be used from any thread; only the launcher thread reads it.
unsafe impl Send for Pipe {}
unsafe impl Sync for Pipe {}

impl Instance {
    /// Returns None once the owner has the launch. `launch`: what this start asks for
    /// (`--compose`, a `mailto:` link).
    pub fn acquire(data: &Path, launch: &Launch) -> io::Result<Option<Self>> {
        fs::create_dir_all(data)?;
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(data.join(LOCK))?;
        let name = hyperbox_core::ipc::pipe_name(data, SOCKET);
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            match lock.try_lock() {
                Ok(()) => {
                    let pipe = Pipe::create(&name)?;
                    let activation_pipe = match Pipe::create_accessible(&activation_pipe_name()) {
                        Ok(pipe) => Some(pipe),
                        Err(e) => {
                            log::warn!("the Windows activation handoff pipe did not start: {e}");
                            None
                        }
                    };
                    return Ok(Some(Self {
                        _lock: lock,
                        name,
                        pipe,
                        activation_pipe,
                        reader: Default::default(),
                        stopped: Default::default(),
                    }));
                }
                Err(fs::TryLockError::Error(e)) => return Err(e),
                Err(fs::TryLockError::WouldBlock) => {}
            }
            match send(&name, &payload(launch)) {
                Ok(()) => return Ok(None),
                // The owner is making its pipe, exiting, or reading an earlier launch. Retry
                // the lock as well as the send, so a start can take over after a cut one.
                Err(e)
                    if (e.kind() == ErrorKind::NotFound
                        || e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32))
                        && Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// Shows the launches that come on the pipe, on this engine's main window. The pipe exists
    /// from `acquire` on, so a launch that came while the window loaded waits in it.
    pub fn watch(&self, engine: std::pin::Pin<&mut cxx_qt_lib::QQmlApplicationEngine>) {
        ffi::hyperbox_app_watch_launcher(engine, -1);
        let pipe = self.pipe.0 as usize;
        let stopped = std::sync::Arc::clone(&self.stopped);
        let reader = match std::thread::Builder::new()
            .name("launcher".into())
            .spawn(move || serve(pipe as HANDLE, &stopped))
        {
            Ok(reader) => Some(reader),
            Err(e) => {
                // With no reader, a later start would hand its launch to no one: close the pipe,
                // so that start finds none and says so.
                log::error!("the launcher thread did not start: {e}");
                self.pipe.close();
                None
            }
        };
        *self.reader.lock().unwrap_or_else(|e| e.into_inner()) = reader;
        if let Some(pipe) = &self.activation_pipe {
            let handle = pipe.0 as usize;
            let stopped = std::sync::Arc::clone(&self.stopped);
            if let Err(e) = std::thread::Builder::new()
                .name("toast-launcher".into())
                .spawn(move || serve(handle as HANDLE, &stopped))
            {
                log::warn!("the Windows notification listener thread did not start: {e}");
            }
        }
    }

    /// Takes no more launches once the windows closed: the reader stops and the pipe closes, so
    /// a later start finds no pipe, waits for the lock and becomes the owner when this process
    /// ends.
    pub fn stop_accepting(&self) {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::IO::CancelSynchronousIo;
        self.stopped
            .store(true, std::sync::atomic::Ordering::Release);
        let reader = self.reader.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(reader) = reader {
            // A cancel ends only a wait that has started, and the reader may be between two
            // (showing a launch): until it ends, cancel again and connect to the pipe, which ends
            // a wait that starts later. The reader then sees `stopped` and returns.
            let deadline = Instant::now() + Duration::from_secs(2);
            while !reader.is_finished() && Instant::now() < deadline {
                // SAFETY: the thread lives until joined below; a cancel of no I/O does nothing.
                unsafe { CancelSynchronousIo(reader.as_raw_handle()) };
                let _ = File::options().write(true).open(&self.name);
                std::thread::sleep(Duration::from_millis(5));
            }
            if reader.is_finished() {
                let _ = reader.join();
            } else {
                log::warn!("the launcher thread did not stop; the pipe closes without it");
            }
        }
        self.pipe.close();
    }
}

impl Pipe {
    /// The one instance of the pipe: message mode, local clients only. Its default access list
    /// lets only this user (and the system) write to it.
    fn create(name: &str) -> io::Result<Self> {
        Self::create_with(name, std::ptr::null())
    }

    /// A pipe whose handler can be reached by this user's unelevated processes too. DCOM starts
    /// the out-of-process COM server at medium integrity when Hyperbox itself is elevated.
    fn create_accessible(name: &str) -> io::Result<Self> {
        let sddl: Vec<u16> = "D:(A;;GRGW;;;IU)(A;;GA;;;SY)(A;;GA;;;BA)S:(ML;;NW;;;LW)"
            .encode_utf16()
            .chain([0])
            .collect();
        let mut descriptor: *mut core::ffi::c_void = std::ptr::null_mut();
        // SAFETY: `sddl` is NUL-terminated; the returned descriptor is freed below.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        // SAFETY: `attributes` and its descriptor live for this call.
        let result = Self::create_with(name, &attributes);
        // SAFETY: `descriptor` came from ConvertStringSecurityDescriptorToSecurityDescriptorW.
        unsafe { LocalFree(descriptor) };
        result
    }

    fn create_with(name: &str, attributes: *const SECURITY_ATTRIBUTES) -> io::Result<Self> {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: a NUL-terminated name and, when given, a valid security descriptor.
        let handle = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                0,
                MAX_PAYLOAD as u32,
                0,
                attributes,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(handle, Default::default()))
    }
}

impl Pipe {
    /// Closes the pipe once; a second call does nothing.
    fn close(&self) {
        if !self.1.swap(true, std::sync::atomic::Ordering::AcqRel) {
            // SAFETY: the handle is this instance's own, closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        self.close();
    }
}

/// The pipe that receives DCOM's activation for the signed-in user. Its name is independent of
/// the profile folder, because DCOM starts the server without the owner's environment.
fn activation_pipe_name() -> String {
    let identity = format!(
        "{}\\{}\\{}",
        std::env::var("USERDOMAIN").unwrap_or_default(),
        std::env::var("USERNAME").unwrap_or_default(),
        hyperbox_core::profile::APP_ID
    );
    hyperbox_core::ipc::pipe_name(Path::new(&identity), "toast")
}

/// Hands a DCOM-launched activation to the running Hyperbox. False when no owner is listening.
pub fn notify_existing_activation() -> bool {
    send(&activation_pipe_name(), b"open\n").is_ok()
}

/// A second start's side: one message with the launch. A plain start has an empty payload, and
/// a pipe carries no empty message: it sends `open`, which the owner reads as a plain launch.
fn send(name: &str, payload: &[u8]) -> io::Result<()> {
    let mut pipe = File::options().write(true).open(name)?;
    pipe.write_all(if payload.is_empty() {
        b"open\n"
    } else {
        payload
    })
}

/// Reads one launch after another until the process ends or the owner stops taking them.
fn serve(pipe: HANDLE, stopped: &std::sync::atomic::AtomicBool) {
    let mut buffer = vec![0u8; MAX_PAYLOAD];
    loop {
        // SAFETY: waits for a client on the pipe this instance made. A client that connected
        // before the call is reported as ERROR_PIPE_CONNECTED, and one that connected, wrote its
        // launch and closed before it as ERROR_NO_DATA: the read takes what is there, and the
        // pipe serves the next launch either way.
        let connected = unsafe { ConnectNamedPipe(pipe, std::ptr::null_mut()) } != 0
            || matches!(
                unsafe { GetLastError() },
                ERROR_PIPE_CONNECTED | ERROR_NO_DATA
            );
        if stopped.load(std::sync::atomic::Ordering::Acquire) {
            return;
        }
        if !connected {
            log::warn!("the launcher pipe stopped: {}", io::Error::last_os_error());
            return;
        }
        let mut read = 0u32;
        // SAFETY: reads at most the buffer's length into it.
        let ok = unsafe {
            ReadFile(
                pipe,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                &mut read,
                std::ptr::null_mut(),
            )
        } != 0;
        // SAFETY: ends this client's connection, so the next can connect.
        unsafe { DisconnectNamedPipe(pipe) };
        if ok {
            dispatch(&buffer[..read as usize]);
        }
    }
}

/// Shows the window for one launch: `compose\n` starts a new message, `mailto\n` and a JSON
/// line one from a link (the payload of `instance::payload`; Windows has no activation token),
/// anything else (`open\n`) only shows it.
fn dispatch(payload: &[u8]) {
    let text = String::from_utf8_lossy(payload);
    let (compose, mailto) = if text.starts_with("compose\n") {
        (true, String::new())
    } else if let Some(rest) = text.strip_prefix("mailto\n") {
        let Some((json, _)) = rest.split_once('\n') else {
            return;
        };
        (false, json.to_owned())
    } else {
        (false, String::new())
    };
    ffi::hyperbox_app_launch(
        &cxx_qt_lib::QString::default(),
        compose,
        &cxx_qt_lib::QString::from(&mailto),
    );
}
