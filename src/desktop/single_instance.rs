//! One desktop session at a time; the explicit OAuth callback mode bypasses the guard.
use core::ffi::c_void;
#[link(name = "user32")]
extern "system" {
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
pub(super) struct InstanceGuard(*mut c_void);
impl InstanceGuard {
    pub(super) fn try_acquire() -> Option<Self> {
        // A test profile may run next to the real one.
        let suffix = super::api::other_profile().map_or(String::new(), |p| {
            // Each test profile is an instance of its own.
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            p.hash(&mut h);
            format!(".Test.{:x}", h.finish())
        });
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
/// A second start brings the open window forward instead of doing nothing.
pub(super) fn show_running(title: &str) {
    let title: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let w = FindWindowW(std::ptr::null(), title.as_ptr());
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
