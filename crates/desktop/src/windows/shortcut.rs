//! The Start menu shortcut that gives the unpackaged Hyperbox its Windows notification identity:
//! the same AUMID the toaster uses, and the toast activator class. Written at each start so a
//! moved or updated install keeps its identity; without it Windows Settings does not list Hyperbox
//! as a notification sender.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{PROPERTYKEY, RPC_E_CHANGED_MODE};
use windows::Win32::System::Com::StructuredStorage::{
    InitPropVariantFromCLSID, PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
    PropVariantClear, PropVariantToString,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemAlloc, CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::Win32::UI::Shell::PropertiesSystem::{
    GPS_DEFAULT, IPropertyStore, SHGetPropertyStoreFromParsingName,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Programs, IShellLinkW, KNOWN_FOLDER_FLAG, SHGetKnownFolderPath,
};
use windows::core::{GUID, HSTRING, IUnknown, Interface, PWSTR};

use hyperbox_core::profile::{APP_ID, FOLDER};

use super::toast_activator::activator_clsid;

const SHELL_LINK_CLSID: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 5,
};
const PKEY_APP_USER_MODEL_TOAST_ACTIVATOR: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 26,
};

struct ComApartment {
    initialized: bool,
}

impl ComApartment {
    fn enter() -> Result<Self, String> {
        // SAFETY: this thread uses COM for the shortcut operations below.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr.is_ok() {
            Ok(Self { initialized: true })
        } else if hr == RPC_E_CHANGED_MODE {
            // Already initialized in another apartment: use it and do not uninitialize it.
            Ok(Self { initialized: false })
        } else {
            Err(format!(
                "COM initialization for the Start menu shortcut: {}",
                windows::core::Error::from_hresult(hr).message()
            ))
        }
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.initialized {
            // SAFETY: balanced with the successful CoInitializeEx in enter().
            unsafe { CoUninitialize() };
        }
    }
}

/// The per-user Start menu shortcut for this profile.
pub fn shortcut_path() -> Result<PathBuf, String> {
    // SAFETY: the known folder API returns an allocated string that is freed below.
    let folder = unsafe { SHGetKnownFolderPath(&FOLDERID_Programs, KNOWN_FOLDER_FLAG(0), None) }
        .map_err(|e| format!("the Start menu Programs folder: {e}"))?;
    let mut len = 0usize;
    // SAFETY: the API returns a NUL-terminated string.
    while unsafe { *folder.0.add(len) } != 0 {
        len += 1;
    }
    // SAFETY: `folder` is a valid UTF-16 buffer of `len` code units.
    let path = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(folder.0, len) });
    // SAFETY: the pointer came from SHGetKnownFolderPath.
    unsafe { CoTaskMemFree(Some(folder.0.cast())) };
    Ok(PathBuf::from(path).join(format!("{FOLDER}.lnk")))
}

fn hstring(path: &Path) -> HSTRING {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    HSTRING::from_wide(&wide)
}

fn prop_variant_string(text: &str) -> Result<PROPVARIANT, String> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the allocation is owned by the PROPVARIANT and freed by PropVariantClear.
    let ptr = unsafe { CoTaskMemAlloc(wide.len() * size_of::<u16>()) } as *mut u16;
    if ptr.is_null() {
        return Err("the shortcut property string could not be allocated".into());
    }
    // SAFETY: `ptr` has room for the whole wide string and both pointers do not overlap.
    unsafe {
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
    }
    let mut variant = PROPVARIANT::default();
    // The variant is initialized as a VT_LPWSTR holding `ptr`.
    variant.Anonymous = PROPVARIANT_0 {
        Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
            vt: VT_LPWSTR,
            wReserved1: 0,
            wReserved2: 0,
            wReserved3: 0,
            Anonymous: PROPVARIANT_0_0_0 {
                pwszVal: PWSTR(ptr),
            },
        }),
    };
    Ok(variant)
}

fn property_string(store: &IPropertyStore, key: &PROPERTYKEY) -> Result<String, String> {
    // SAFETY: the key and value come from the shortcut's open property store.
    let mut value =
        unsafe { store.GetValue(key) }.map_err(|e| format!("reading a shortcut property: {e}"))?;
    let mut text = [0u16; 256];
    // SAFETY: `value` is initialized and `text` is a writable buffer of 256 UTF-16 units.
    let result = unsafe { PropVariantToString(&value, &mut text) }
        .map_err(|e| format!("reading a shortcut property: {e}"));
    // SAFETY: `value` was returned by GetValue and is cleared once.
    let _ = unsafe { PropVariantClear(&mut value) };
    result?;
    let len = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    Ok(String::from_utf16_lossy(&text[..len]))
}

fn shortcut_matches(path: &Path, exe: &Path) -> Result<bool, String> {
    if !path.exists() {
        return Ok(false);
    }
    let _com = ComApartment::enter()?;
    let path_wide = hstring(path);
    // SAFETY: COM is initialized; the link and property store are COM objects.
    unsafe {
        let link: IShellLinkW =
            CoCreateInstance(&SHELL_LINK_CLSID, None::<&IUnknown>, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("opening the Hyperbox shortcut: {e}"))?;
        let file: IPersistFile = link
            .cast()
            .map_err(|e| format!("the shortcut file interface: {e}"))?;
        file.Load(&path_wide, STGM_READ)
            .map_err(|e| format!("loading the Hyperbox shortcut: {e}"))?;
        let mut target = [0u16; 32768];
        link.GetPath(&mut target, std::ptr::null_mut(), 0)
            .map_err(|e| format!("reading the shortcut target: {e}"))?;
        let len = target.iter().position(|&c| c == 0).unwrap_or(0);
        let target = String::from_utf16_lossy(&target[..len]);
        if !target.eq_ignore_ascii_case(exe.to_string_lossy().as_ref()) {
            return Ok(false);
        }
        let store: IPropertyStore = SHGetPropertyStoreFromParsingName(
            &path_wide,
            None::<&windows::Win32::System::Com::IBindCtx>,
            GPS_DEFAULT,
        )
        .map_err(|e| format!("opening the Hyperbox shortcut properties: {e}"))?;
        if property_string(&store, &PKEY_APP_USER_MODEL_ID)? != APP_ID {
            return Ok(false);
        }
        let expected = super::toast_activator::activator_clsid_string();
        let actual = property_string(&store, &PKEY_APP_USER_MODEL_TOAST_ACTIVATOR)?;
        Ok(actual
            .trim_matches(['{', '}'])
            .eq_ignore_ascii_case(expected.trim_matches(['{', '}'])))
    }
}

fn update_shortcut(path: &Path, exe: &Path) -> Result<bool, String> {
    if shortcut_matches(path, exe)? {
        return Ok(false);
    }
    write_shortcut(path, exe)?;
    Ok(true)
}

/// Writes a Start menu shortcut at `path` for `exe` with this profile's notification identity.
pub fn write_shortcut(path: &Path, exe: &Path) -> Result<(), String> {
    let _com = ComApartment::enter()?;
    let exe_wide = hstring(exe);
    let directory = exe.parent().unwrap_or(Path::new(""));
    let directory_wide = hstring(directory);
    let path_wide = hstring(path);
    // SAFETY: COM is initialized on this thread; the link and property store are COM objects.
    unsafe {
        let link: IShellLinkW =
            CoCreateInstance(&SHELL_LINK_CLSID, None::<&IUnknown>, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("creating the Hyperbox shortcut: {e}"))?;
        link.SetPath(&exe_wide)
            .map_err(|e| format!("the shortcut target: {e}"))?;
        link.SetWorkingDirectory(&directory_wide)
            .map_err(|e| format!("the shortcut working folder: {e}"))?;
        link.SetDescription(&HSTRING::from(FOLDER))
            .map_err(|e| format!("the shortcut description: {e}"))?;
        link.SetIconLocation(&exe_wide, 0)
            .map_err(|e| format!("the shortcut icon: {e}"))?;
        let store: IPropertyStore = link
            .cast()
            .map_err(|e| format!("the shortcut property store: {e}"))?;
        let mut app_id = prop_variant_string(APP_ID)?;
        let mut toast_id = InitPropVariantFromCLSID(&activator_clsid())
            .map_err(|e| format!("the toast activator CLSID property: {e}"))?;
        let result = (|| -> windows::core::Result<()> {
            store.SetValue(&PKEY_APP_USER_MODEL_ID, &app_id)?;
            store.SetValue(&PKEY_APP_USER_MODEL_TOAST_ACTIVATOR, &toast_id)?;
            store.Commit()
        })();
        let _ = PropVariantClear(&mut app_id);
        let _ = PropVariantClear(&mut toast_id);
        result.map_err(|e| format!("writing the Hyperbox shortcut properties: {e}"))?;

        let file: IPersistFile = link
            .cast()
            .map_err(|e| format!("the shortcut file interface: {e}"))?;
        file.Save(&path_wide, true)
            .map_err(|e| format!("saving the Hyperbox shortcut: {e}"))?;
    }
    Ok(())
}

/// Writes or updates this profile's Start menu shortcut for `exe` when `create` is true. An
/// installed release owns the Start menu entry; a portable copy or a source build leaves it alone.
pub fn ensure(exe: &Path, create: bool) -> Result<(), String> {
    if !create {
        return Ok(());
    }
    update_shortcut(&shortcut_path()?, exe).map(|_| ())
}

/// Removes this profile's Start menu shortcut, when present.
pub fn remove() -> Result<(), String> {
    let path = shortcut_path()?;
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("removing {}: {e}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Shell::PropertiesSystem::{
        GPS_READWRITE, SHGetPropertyStoreFromParsingName,
    };

    #[test]
    fn a_start_menu_shortcut_carries_the_notification_identity() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Hyperbox.lnk");
        let exe = Path::new(r"C:\Program Files\Hyperbox\hyperbox.exe");
        write_shortcut(&path, exe).unwrap();
        let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert!(!update_shortcut(&path, exe).unwrap());
        assert_eq!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            modified
        );
        let moved = Path::new(r"C:\Program Files\Hyperbox\moved\hyperbox.exe");
        assert!(update_shortcut(&path, moved).unwrap());
        assert!(shortcut_matches(&path, moved).unwrap());

        let _com = ComApartment::enter().unwrap();
        let store: IPropertyStore = unsafe {
            SHGetPropertyStoreFromParsingName(
                &hstring(&path),
                None::<&windows::Win32::System::Com::IBindCtx>,
                GPS_READWRITE,
            )
        }
        .unwrap();
        let mut id = unsafe { store.GetValue(&PKEY_APP_USER_MODEL_ID) }.unwrap();
        let mut toast = unsafe { store.GetValue(&PKEY_APP_USER_MODEL_TOAST_ACTIVATOR) }.unwrap();
        let mut text = [0u16; 128];
        unsafe {
            windows::Win32::System::Com::StructuredStorage::PropVariantToString(&id, &mut text)
        }
        .unwrap();
        let len = text.iter().position(|&c| c == 0).unwrap_or(text.len());
        assert_eq!(String::from_utf16_lossy(&text[..len]), APP_ID);
        unsafe {
            windows::Win32::System::Com::StructuredStorage::PropVariantToString(&toast, &mut text)
        }
        .unwrap();
        let len = text.iter().position(|&c| c == 0).unwrap_or(text.len());
        let toast_text = String::from_utf16_lossy(&text[..len]);
        assert_eq!(
            toast_text.trim_matches(['{', '}']).to_ascii_uppercase(),
            super::super::toast_activator::activator_clsid_string()
                .trim_matches(['{', '}'])
                .to_ascii_uppercase()
        );
        let _ = unsafe { PropVariantClear(&mut id) };
        let _ = unsafe { PropVariantClear(&mut toast) };
    }
}
