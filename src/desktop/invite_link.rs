//! Lets Discord start GhoulCloud when an invitation is accepted and the app is closed.
//! Discord opens the address discord-<application>://, which Windows looks up for this user.
//! Invitation links open ghoulcloud://join/CODE. When the app runs already, the second copy hands
//! the code over through a pipe that only this Windows user can write to.
use ghoulcloud::presence::APP_ID;
use std::{
    io::{Read, Write},
    os::windows::io::FromRawHandle,
    ptr::null_mut,
};
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ},
};

#[link(name = "kernel32")]
extern "system" {
    fn CreateNamedPipeW(
        name: *const u16,
        open: u32,
        mode: u32,
        most: u32,
        out: u32,
        input: u32,
        wait: u32,
        security: *mut core::ffi::c_void,
    ) -> *mut core::ffi::c_void;
    fn ConnectNamedPipe(pipe: *mut core::ffi::c_void, over: *mut core::ffi::c_void) -> i32;
    fn DisconnectNamedPipe(pipe: *mut core::ffi::c_void) -> i32;
}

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
/// `discord`: the card is on, so Discord may start the app as well.
pub(super) fn register(discord: bool) {
    if super::api::other_profile().is_some() {
        return;
    }
    scheme("ghoulcloud");
    if discord && !APP_ID.is_empty() {
        scheme(&format!("discord-{APP_ID}"));
    }
}
fn pipe() -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    let test = super::single_instance::suffix();
    format!(r"\\.\pipe\GhoulCloud.Join.{user}{test}")
}
pub(super) fn hand_over(code: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(pipe()) {
        let _ = f.write_all(code.as_bytes());
    }
}
pub(super) fn listen(got: impl Fn(String) + Send + 'static) {
    let name: Vec<u16> = pipe().encode_utf16().chain(Some(0)).collect();
    // Inbound, first and only one of its name, bytes, nobody from the network.
    let h = unsafe { CreateNamedPipeW(name.as_ptr(), 0x8_0001, 8, 1, 64, 64, 0, null_mut()) };
    if h as isize == -1 {
        return;
    }
    let mut file = unsafe { std::fs::File::from_raw_handle(h) };
    let h = h as isize;
    std::thread::spawn(move || loop {
        let there = unsafe { ConnectNamedPipe(h as _, null_mut()) } != 0;
        // 535: somebody was faster than the question.
        if there || std::io::Error::last_os_error().raw_os_error() == Some(535) {
            let mut code = [0u8; 8];
            if file.read_exact(&mut code).is_ok() {
                let address = format!("ghoulcloud://join/{}", String::from_utf8_lossy(&code));
                if let Some(code) = ghoulcloud::together::joined(&address) {
                    got(code);
                }
            }
        } else {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        unsafe { DisconnectNamedPipe(h as _) };
    });
}
fn scheme(name: &str) {
    let Some(exe) = std::env::current_exe().ok() else {
        return;
    };
    let exe = exe.display();
    let key = format!(r"Software\Classes\{name}");
    set(&key, "", "URL:GhoulCloud");
    set(&key, "URL Protocol", "");
    set(&format!(r"{key}\DefaultIcon"), "", &format!("{exe},0"));
    set(
        &format!(r"{key}\shell\open\command"),
        "",
        &format!("\"{exe}\" \"%1\""),
    );
}
