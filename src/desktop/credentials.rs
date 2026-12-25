//! Windows current-user DPAPI. Never log or bundle credentials.
use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize)]
pub struct SavedCredentials {
    pub client_id: String,
    pub client_secret: String,
}
#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}
#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        input: *const DataBlob,
        desc: *const u16,
        entropy: *const DataBlob,
        reserved: *mut core::ffi::c_void,
        prompt: *mut core::ffi::c_void,
        flags: u32,
        output: *mut DataBlob,
    ) -> i32;
    fn CryptUnprotectData(
        input: *const DataBlob,
        desc: *mut *mut u16,
        entropy: *const DataBlob,
        reserved: *mut core::ffi::c_void,
        prompt: *mut core::ffi::c_void,
        flags: u32,
        output: *mut DataBlob,
    ) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetUserDefaultLangID() -> u16;
    fn GetUserDefaultUILanguage() -> u16;
    fn LocalFree(mem: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
}
// Resolve the Windows user's canonical LocalAppData path, independent of a shortcut's inherited environment.
#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}
const LOCAL_APP_DATA: Guid = Guid {
    data1: 0xf1b32785,
    data2: 0x6fba,
    data3: 0x4fcf,
    data4: [0x9d, 0x55, 0x7b, 0x8e, 0x7f, 0x15, 0x70, 0x91],
};
#[link(name = "shell32")]
extern "system" {
    fn SHGetKnownFolderPath(
        id: *const Guid,
        flags: u32,
        token: *mut core::ffi::c_void,
        path: *mut *mut u16,
    ) -> i32;
}
#[link(name = "ole32")]
extern "system" {
    fn CoTaskMemFree(ptr: *mut core::ffi::c_void);
}
/// The first start speaks Russian when Windows does, in its menus or in its regional format.
pub fn windows_speaks_russian() -> bool {
    let ids = unsafe { [GetUserDefaultUILanguage(), GetUserDefaultLangID()] };
    ids.iter().any(|id| id & 0x3ff == 0x19)
}
/// Another profile folder, for tests on a PC that already has a real library.
const PROFILE: &str = "GHOULCLOUD_PROFILE";
pub fn other_profile() -> Option<std::path::PathBuf> {
    std::env::var_os(PROFILE)
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
}
/// The system browser. A test profile may collect the addresses in a file instead.
pub fn open_page(url: &str) -> Result<(), String> {
    if let Some(file) = other_profile().and_then(|_| std::env::var_os("GHOULCLOUD_OPEN_TO")) {
        return std::fs::write(file, url).map_err(|e| e.to_string());
    }
    open::that(url).map_err(|e| e.to_string())
}
pub fn local_app_data() -> Option<std::path::PathBuf> {
    if let Some(p) = other_profile() {
        return Some(p);
    }
    use std::os::windows::ffi::OsStringExt;
    let canonical = unsafe {
        let mut ptr: *mut u16 = std::ptr::null_mut();
        let hr = SHGetKnownFolderPath(&LOCAL_APP_DATA, 0, std::ptr::null_mut(), &mut ptr);
        if hr >= 0 && !ptr.is_null() {
            let mut len = 0;
            while len < 32768 && *ptr.add(len) != 0 {
                len += 1;
            }
            let path = if len > 0 && len < 32768 {
                Some(std::path::PathBuf::from(std::ffi::OsString::from_wide(
                    std::slice::from_raw_parts(ptr, len),
                )))
            } else {
                None
            };
            CoTaskMemFree(ptr.cast());
            path
        } else {
            if !ptr.is_null() {
                CoTaskMemFree(ptr.cast());
            }
            None
        }
    };
    canonical.or_else(|| std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from))
}
pub fn saved_key_path() -> Option<std::path::PathBuf> {
    Some(local_app_data()?.join("GhoulCloud").join("sc-app.dpapi"))
}
/// Encrypt for the current Windows user. Other users and other PCs cannot read the result.
fn protect(plain: &mut [u8]) -> Result<Vec<u8>, String> {
    let input = DataBlob {
        cb_data: plain.len() as u32,
        pb_data: plain.as_mut_ptr(),
    };
    let mut output = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };
    unsafe {
        let ok = CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            1,
            &mut output,
        );
        plain.fill(0);
        if ok == 0 || output.pb_data.is_null() {
            return Err("Windows could not protect the saved sign-in.".into());
        }
        let out = std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec();
        LocalFree(output.pb_data.cast());
        Ok(out)
    }
}
fn unprotect<T: serde::de::DeserializeOwned>(mut bytes: Vec<u8>) -> Result<T, String> {
    if bytes.is_empty() || bytes.len() > 65536 {
        return Err("Invalid protected credential file".into());
    }
    let input = DataBlob {
        cb_data: bytes.len() as u32,
        pb_data: bytes.as_mut_ptr(),
    };
    let mut output = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };
    unsafe {
        let ok = CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            1,
            &mut output,
        );
        if ok == 0 || output.pb_data.is_null() {
            return Err("Windows could not decrypt this profile's credentials.".into());
        }
        let result = serde_json::from_slice::<T>(std::slice::from_raw_parts(
            output.pb_data,
            output.cb_data as usize,
        ))
        .map_err(|_| "Credential file has invalid contents".to_string());
        std::ptr::write_bytes(output.pb_data, 0, output.cb_data as usize);
        LocalFree(output.pb_data.cast());
        result
    }
}
fn write_protected(name: &str, value: &impl Serialize) -> Result<(), String> {
    let dir = local_app_data()
        .ok_or_else(|| "Windows profile path unavailable".to_string())?
        .join("GhoulCloud");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut plain = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    let bytes = protect(&mut plain)?;
    let temp = dir.join(format!("{name}.tmp"));
    std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&temp, dir.join(name)).map_err(|e| e.to_string())
}
pub fn saved_credentials() -> Result<SavedCredentials, String> {
    let path = saved_key_path().ok_or_else(|| "Windows profile path unavailable".to_string())?;
    let bytes = std::fs::read(path)
        .map_err(|_| "No protected SoundCloud app credentials found.".to_string())?;
    let c: SavedCredentials = unprotect(bytes)?;
    if c.client_id.is_empty() || c.client_secret.is_empty() {
        return Err("Saved app credentials are incomplete".into());
    }
    Ok(c)
}
pub fn save_credentials(c: &SavedCredentials) -> Result<(), String> {
    write_protected("sc-app.dpapi", c)
}

/// The listener's own SoundCloud sign-in, so that likes are there after a restart.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedAccount {
    pub client_id: String,
    pub access: String,
    pub refresh: Option<String>,
    pub expires_unix: u64,
    /// Set together when the sign-in went through the server.
    pub server: Option<String>,
    pub session: Option<String>,
}
const ACCOUNT: &str = "sc-account.dpapi";
fn account_path() -> Option<std::path::PathBuf> {
    Some(local_app_data()?.join("GhoulCloud").join(ACCOUNT))
}
pub fn saved_account() -> Option<SavedAccount> {
    unprotect(std::fs::read(account_path()?).ok()?).ok()
}
pub fn save_account(a: &SavedAccount) -> Result<(), String> {
    write_protected(ACCOUNT, a)
}
pub fn forget_account() {
    if let Some(p) = account_path() {
        let _ = std::fs::remove_file(p);
    }
}
/// Protect, unprotect and compare a made-up value. Touches no saved file.
pub fn self_test() -> Result<(), String> {
    let mut plain = br#"{"client_id":"fixture","client_secret":"fixture-value"}"#.to_vec();
    let sealed = protect(&mut plain)?;
    if sealed.windows(7).any(|w| w == b"fixture") {
        return Err("Protected data is readable".into());
    }
    let back: SavedCredentials = unprotect(sealed)?;
    if back.client_secret != "fixture-value" {
        return Err("Protected data did not survive".into());
    }
    Ok(())
}
