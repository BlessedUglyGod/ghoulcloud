#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
fn main() -> eframe::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    // Asked by an update: can this file start on this PC?
    if first.as_deref() == Some(std::ffi::OsStr::new("--probe")) {
        return Ok(());
    }
    if first.as_deref() == Some(std::ffi::OsStr::new("--stream-test")) {
        if let Some(path) = args.next() {
            if let Err(e) = desktop::stream_test(std::path::Path::new(&path)) {
                let _ = std::fs::write(&path, format!("FAIL: {e}"));
                std::process::exit(1);
            }
            return Ok(());
        }
    }
    if first.as_deref() == Some(std::ffi::OsStr::new("--self-test")) {
        if let Some(path) = args.next() {
            let result = desktop::self_test(
                std::path::Path::new(&path),
                &args.map(std::path::PathBuf::from).collect::<Vec<_>>(),
            );
            if let Err(e) = result {
                let _ = std::fs::write(&path, format!("FAIL: {e}"));
                std::process::exit(1);
            }
            return Ok(());
        }
    }
    // Started by the version before, which waits to hand over what it was doing.
    let resumed = first.as_deref() == Some(std::ffi::OsStr::new("--resume"));
    // Started by an invitation link.
    let code = first
        .as_deref()
        .and_then(|a| ghoulcloud::together::joined(a.to_str()?));
    desktop::run(resumed, code)
}
#[cfg(not(windows))]
fn main() {
    eprintln!("GhoulCloud desktop is built for Windows. Use cargo test for portable state tests.");
}
