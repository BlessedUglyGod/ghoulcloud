//! For checks only (feature "puppet", never in a release): a script writes what to do into a folder,
//! the real window does it and photographs itself. One command a line in `do.txt`:
//! move X Y, left X Y, right X Y, down X Y, up X Y, gone, scroll DY, key NAME, text WORDS, size W H,
//! drop PATH, rdown X Y, rup X Y, wait SECONDS, shot NAME, shaders, bench SECONDS, zoom N, get PATH (asks SoundCloud, the answer goes to get-N.txt).
use super::*;
use egui::{pos2, Event as Input, PointerButton, UserData, ViewportCommand};
use std::{collections::VecDeque, sync::Mutex};

static TODO: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static UNTIL: Mutex<Option<std::time::Instant>> = Mutex::new(None);
static AGAIN: AtomicBool = AtomicBool::new(false);
/// A picture was asked for and has not come yet: it needs one more frame.
static SHOT: AtomicBool = AtomicBool::new(false);
/// As many frames as this PC can paint: until when, and how many there were.
static BENCH: Mutex<Option<(std::time::Instant, u32)>> = Mutex::new(None);
pub(super) fn shaders(gl: Option<&Arc<eframe::glow::Context>>) {
    use eframe::glow::HasContext as _;
    let Some(gl) = gl else { return };
    let wrong = unsafe { gl.get_error() };
    if wrong != 0 {
        report(&format!("OpenGL error {wrong:x}"));
    }
    if AGAIN.swap(false, Ordering::Relaxed) {
        report("");
        lens::start(gl);
    }
}
fn folder() -> Option<PathBuf> {
    std::env::var_os("GHOULCLOUD_PUPPET").map(PathBuf::from)
}
pub(super) fn report(text: &str) {
    if let Some(dir) = folder() {
        let _ = std::fs::write(dir.join("report.txt"), text);
    }
}
pub(super) fn listen(ctx: egui::Context) {
    let Some(dir) = folder() else { return };
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(15));
        let (from, taken) = (dir.join("do.txt"), dir.join("doing.txt"));
        if std::fs::rename(&from, &taken).is_ok() {
            let text = std::fs::read_to_string(&taken).unwrap_or_default();
            if let Ok(mut q) = TODO.lock() {
                q.extend(text.lines().map(str::to_owned));
            }
        }
        if SHOT.load(Ordering::Relaxed) || TODO.lock().is_ok_and(|q| !q.is_empty()) {
            ctx.request_repaint();
        }
    });
}
/// One command a frame, before the window sees its input.
pub(super) fn play(ctx: &egui::Context, raw: &mut egui::RawInput) {
    raw.focused = true;
    let mut bench = BENCH.lock().unwrap();
    if let Some((end, frames)) = bench.as_mut() {
        *frames += 1;
        ctx.request_repaint();
        if std::time::Instant::now() >= *end {
            report(&format!("{frames} frames"));
            *bench = None;
        }
    }
    drop(bench);
    raw.events.retain(|e| match e {
        Input::Screenshot {
            user_data, image, ..
        } => {
            SHOT.store(false, Ordering::Relaxed);
            let name = user_data
                .data
                .as_ref()
                .and_then(|d| d.downcast_ref::<String>())
                .cloned()
                .unwrap_or_default();
            if let Some(dir) = folder() {
                let [w, h] = image.size;
                let bytes: Vec<u8> = image
                    .pixels
                    .iter()
                    .flat_map(|c| [c.r(), c.g(), c.b()])
                    .collect();
                let file = dir.join(format!("{name}.png"));
                let _ =
                    image::save_buffer(&file, &bytes, w as u32, h as u32, image::ColorType::Rgb8);
            }
            false
        }
        _ => true,
    });
    let mut until = UNTIL.lock().unwrap();
    if until.is_some_and(|t| std::time::Instant::now() < t) {
        return;
    }
    *until = None;
    let Some(line) = TODO.lock().unwrap().pop_front() else {
        return;
    };
    let mut words = line.split_whitespace();
    let what = words.next().unwrap_or_default();
    let rest: Vec<&str> = words.collect();
    let n = |i: usize| {
        rest.get(i)
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(0.)
    };
    let at = pos2(n(0), n(1));
    if what == "drop" {
        raw.dropped_files.push(egui::DroppedFile {
            path: Some(rest.join(" ").into()),
            ..Default::default()
        });
        return;
    }
    let press = |button, pressed| Input::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers: Default::default(),
    };
    match what {
        "move" => raw.events.push(Input::PointerMoved(at)),
        "gone" => raw.events.push(Input::PointerGone),
        "left" | "right" | "down" => {
            let b = if what == "right" {
                PointerButton::Secondary
            } else {
                PointerButton::Primary
            };
            raw.events.push(Input::PointerMoved(at));
            raw.events.push(press(b, true));
            if what != "down" {
                let up = format!("{what}up {} {}", at.x, at.y);
                TODO.lock().unwrap().push_front(up);
            }
        }
        "up" | "leftup" => raw.events.push(press(PointerButton::Primary, false)),
        "rightup" | "rup" => raw.events.push(press(PointerButton::Secondary, false)),
        "rdown" => {
            raw.events.push(Input::PointerMoved(at));
            raw.events.push(press(PointerButton::Secondary, true));
        }
        "bench" => {
            let end = std::time::Instant::now() + Duration::from_secs_f32(n(0));
            *BENCH.lock().unwrap() = Some((end, 0));
            *until = Some(end);
        }
        "scroll" => raw.events.push(Input::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(0., n(0)),
            modifiers: Default::default(),
        }),
        "key" => {
            if let Some(key) = rest.first().and_then(|k| egui::Key::from_name(k)) {
                for pressed in [true, false] {
                    raw.events.push(Input::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Default::default(),
                    });
                }
            }
        }
        "text" => raw.events.push(Input::Text(rest.join(" "))),
        "size" => ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(n(0), n(1)))),
        "wait" => *until = Some(std::time::Instant::now() + Duration::from_secs_f32(n(0))),
        "shot" => {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::new(
                rest.first().copied().unwrap_or("shot").to_owned(),
            )));
            *until = Some(std::time::Instant::now() + Duration::from_millis(60));
            SHOT.store(true, Ordering::Relaxed);
        }
        "zoom" => ctx.set_zoom_factor(n(0)),
        "get" => {
            static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
            let n = COUNT.fetch_add(1, Ordering::Relaxed);
            let text = api::look(rest.first().copied().unwrap_or_default());
            if let Some(dir) = folder() {
                let _ = std::fs::write(dir.join(format!("get-{n}.txt")), text);
            }
        }
        "shaders" => AGAIN.store(true, Ordering::Relaxed),
        _ => {}
    }
}
