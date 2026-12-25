//! Test-only renderer for the production egui widgets. Stubs never open files, audio or HTTP.
#![allow(dead_code, unused_imports)]
pub extern crate egui;
extern crate self as eframe;
extern crate self as open;
pub struct Frame;
pub trait App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut Frame);
}
/// Stands in for the system browser and remembers what would have been opened.
pub static OPENED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(vec![]);
pub fn that<T: ToString>(target: T) -> Result<(), ()> {
    OPENED.lock().map_err(|_| ())?.push(target.to_string());
    Ok(())
}
mod desktop;
mod raster;
fn main() {
    let a: Vec<_> = std::env::args().collect();
    if a.get(1).map(String::as_str) == Some("--self-check") {
        // A number runs one of the eight motion combinations, "use" the listening checks.
        match a.get(2).map(String::as_str) {
            Some("use") => desktop::check_use(),
            Some(n) => desktop::check_motion(None, Some(n.parse().expect("0 to 7"))),
            None => {
                desktop::check_use();
                desktop::check_motion(None, None);
            }
        }
        return;
    }
    if a.get(1).map(String::as_str) == Some("--motion-evidence") {
        let dir = a.get(2).expect("supply the evidence directory");
        desktop::check_motion(Some(std::path::Path::new(dir)), None);
        return;
    }
    if a.get(1).map(String::as_str) == Some("icon") {
        desktop::render_icon(std::path::Path::new(a.get(2).expect("output file")));
        return;
    }
    if a.len() < 3 {
        eprintln!("Use: ghoul-desk-ui-check PAGE OUTPUT.png [WIDTH HEIGHT pink|blue|amber en|ru [empty|library|full]]");
        std::process::exit(2);
    }
    let w = a.get(3).and_then(|n| n.parse().ok()).unwrap_or(1280u32);
    let h = a.get(4).and_then(|n| n.parse().ok()).unwrap_or(780u32);
    assert!(
        (940..=2500).contains(&w) && (600..=1500).contains(&h),
        "unsupported QA viewport"
    );
    desktop::render_preview(
        &a[1],
        std::path::Path::new(&a[2]),
        w,
        h,
        a.get(5).map(String::as_str).unwrap_or("pink"),
        a.get(6).map(String::as_str).unwrap_or("en"),
        a.get(7).map(String::as_str).unwrap_or("empty"),
    );
}
