//! Lets Discord start GhoulCloud when an invitation is accepted and the app is closed.
//! Discord opens the address discord-<application>://, which Windows looks up for this user.
use ghoulcloud::presence::APP_ID;
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ},
};

fn set(key: &str, name: &str, value: &str) {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let value: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
    // Without this entry only the start from Discord is missing, so a refusal is no error.
    let _ = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &key,
            PCWSTR(name.as_ptr()),
            REG_SZ.0,
            Some(value.as_ptr().cast()),
            (value.len() * 2) as u32,
        )
    };
}
/// Written again at every start: the folder of the program may have changed.
pub(super) fn register(wanted: bool) {
    if !wanted || APP_ID.is_empty() || super::api::other_profile().is_some() {
        return;
    }
    let Some(exe) = std::env::current_exe().ok() else {
        return;
    };
    let exe = exe.display();
    let key = format!(r"Software\Classes\discord-{APP_ID}");
    set(&key, "", "URL:GhoulCloud");
    set(&key, "URL Protocol", "");
    set(&format!(r"{key}\DefaultIcon"), "", &format!("{exe},0"));
    set(
        &format!(r"{key}\shell\open\command"),
        "",
        &format!("\"{exe}\""),
    );
}
