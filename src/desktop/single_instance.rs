//! One desktop session at a time; the explicit OAuth callback mode bypasses the guard.
use core::ffi::c_void;
#[link(name = "user32")]
extern "system" {
    fn EnumWindows(each: extern "system" fn(*mut c_void, isize) -> i32, with: isize) -> i32;
    fn SetPropW(window: *mut c_void, name: *const u16, value: *mut c_void) -> i32;
    fn GetPropW(window: *mut c_void, name: *const u16) -> *mut c_void;
    fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
    fn ShowWindow(window: *mut c_void, how: i32) -> i32;
    fn IsIconic(window: *mut c_void) -> i32;
    fn SetForegroundWindow(window: *mut c_void) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(attrs: *mut c_void, owner: i32, name: *const u16) -> *mut c_void;
    fn GetLastError() -> u32;
    fn CloseHandle(handle: *mut c_void) -> i32;
}
/// Each test profile is an instance of its own, next to the real one.
pub(super) fn suffix() -> String {
    use std::hash::{Hash, Hasher};
    super::api::other_profile().map_or(String::new(), |p| {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        p.hash(&mut h);
        format!(".Test.{:x}", h.finish())
    })
}
pub(super) struct InstanceGuard(*mut c_void);
impl InstanceGuard {
    pub(super) fn try_acquire() -> Option<Self> {
        let suffix = suffix();
        let name: Vec<u16> = format!("Local\\GhoulCloud.Desktop.Singleton{suffix}")
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let handle = CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr());
            if handle.is_null() {
                return None;
            }
            if GetLastError() == 183 {
                CloseHandle(handle);
                return None;
            }
            Some(Self(handle))
        }
    }
}
/// The title is the listener's own, so the window carries a sign nobody sees.
fn sign() -> Vec<u16> {
    let name = format!("NullCloud.Window{}", suffix());
    name.encode_utf16().chain(std::iter::once(0)).collect()
}
pub(super) fn sign_window(window: isize) {
    unsafe { SetPropW(window as *mut _, sign().as_ptr(), 1 as *mut _) };
}
extern "system" fn look(window: *mut c_void, found: isize) -> i32 {
    unsafe {
        let (name, out) = &mut *(found as *mut (Vec<u16>, *mut c_void));
        if GetPropW(window, name.as_ptr()).is_null() {
            return 1;
        }
        *out = window;
        0
    }
}
/// A second start brings the open window forward instead of doing nothing. `older`: titles of
/// versions without the sign.
pub(super) fn show_running(older: &[&str]) {
    let mut found = (sign(), std::ptr::null_mut::<c_void>());
    unsafe {
        EnumWindows(look, &mut found as *mut _ as isize);
        for title in older {
            if found.1.is_null() {
                let title: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
                found.1 = FindWindowW(std::ptr::null(), title.as_ptr());
            }
        }
        let w = found.1;
        if !w.is_null() {
            if IsIconic(w) != 0 {
                ShowWindow(w, 9);
            }
            SetForegroundWindow(w);
        }
    }
}
impl Drop for InstanceGuard {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
