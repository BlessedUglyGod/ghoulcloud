//! Puts the picture into the EXE. Without a resource compiler the program still builds, only plain.
use std::{path::Path, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=assets/icon/app.ico");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu") {
        return;
    }
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("icon.o");
    let rc = out.with_extension("rc");
    std::fs::write(&rc, "1 ICON \"assets/icon/app.ico\"\n").unwrap();
    let done = Command::new("windres").arg(&rc).arg(&out).status();
    if done.is_ok_and(|s| s.success()) {
        println!("cargo:rustc-link-arg-bins={}", out.display());
    } else {
        println!("cargo:warning=windres not found: the EXE has no picture");
    }
}
