//! The Start menu shortcut that gives the unpackaged Hyperbox its Windows notification identity:
//! the same AUMID the toaster uses, and the toast activator class. Written at each start so a
//! moved or updated install keeps its identity; without it Windows Settings does not list Hyperbox
//! as a notification sender.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{PROPERTYKEY, RPC_E_CHANGED_MODE};
use windows::Win32::System::Com::StructuredStorage::{
    InitPropVariantFromCLSID, PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
    PropVariantClear,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemAlloc, CoTaskMemFree, CoUninitialize, IPersistFile,
};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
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

/// Writes or updates this profile's Start menu shortcut for `exe`.
pub fn ensure(exe: &Path) -> Result<(), String> {
    write_shortcut(&shortcut_path()?, exe)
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
        write_shortcut(&path, Path::new(r"C:\Program Files\Hyperbox\hyperbox.exe")).unwrap();
        write_shortcut(&path, Path::new(r"C:\Program Files\Hyperbox\hyperbox.exe")).unwrap();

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
