//! When exactly a key went down. The window learns of it once a frame, which is up to 17
//! milliseconds late, too much for a rhythm. So while a round runs, and only while this window is in
//! front, the state of the keys is looked at a thousand times a second. Nothing is kept or sent.
use super::*;
use std::{
    cell::{Cell, RefCell},
    time::Instant,
};
use windows::Win32::{Foundation::HWND, Foundation::POINT, UI::WindowsAndMessaging::*};

#[link(name = "user32")]
extern "system" {
    fn GetAsyncKeyState(key: i32) -> i16;
    fn ScreenToClient(window: *mut core::ffi::c_void, at: *mut POINT) -> i32;
}
#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(ms: u32) -> u32;
    fn timeEndPeriod(ms: u32) -> u32;
}
/// A key that went down so many milliseconds ago, with the pointer there.
pub(super) struct Tap {
    pub key: u16,
    pub ago: f32,
    pub at: Pos2,
}
struct Down {
    key: u16,
    when: Instant,
    x: i32,
    y: i32,
}
pub(super) struct Fingers {
    rx: mpsc::Receiver<Down>,
    stop: Arc<AtomicBool>,
    /// Some(true): the keys are heard this way. Some(false): they are not, a program in between or
    /// Windows itself keeps them, and the window's own events have to do.
    heard: Cell<Option<bool>>,
    waiting: RefCell<Vec<(Instant, Tap)>>,
}
/// Escape pauses, the Windows and volume keys belong to Windows. Shift, Ctrl and Alt are told
/// twice, once for each side: the common number is enough.
fn counts(key: u16) -> bool {
    !matches!(key, 0x03 | 0x1B | 0x2C | 0x5B..=0x5F | 0x90 | 0x91 | 0xA0..=0xB7 | 0xE5..=0xFE)
}
impl Fingers {
    pub(super) fn start(window: isize) -> Self {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let end = stop.clone();
        let look = move || unsafe {
            timeBeginPeriod(1);
            // What is held at the start was pressed for something else.
            let mut held = [true; 256];
            while !end.load(Ordering::Relaxed) {
                let front = GetForegroundWindow() == HWND(window as *mut _);
                for key in (1..=254u16).filter(|k| counts(*k)) {
                    let down = GetAsyncKeyState(key as i32) < 0;
                    if down && !held[key as usize] && front {
                        let mut at = POINT::default();
                        let _ = GetCursorPos(&mut at);
                        ScreenToClient(window as *mut _, &mut at);
                        let press = Down {
                            key,
                            when: Instant::now(),
                            x: at.x,
                            y: at.y,
                        };
                        if tx.send(press).is_err() {
                            break;
                        }
                    }
                    held[key as usize] = down;
                }
                thread::sleep(Duration::from_millis(1));
            }
            timeEndPeriod(1);
        };
        // The test variant is driven by the window's own events.
        if !cfg!(feature = "puppet") && window != 0 {
            let _ = thread::Builder::new().name("fingers".into()).spawn(look);
        }
        Self {
            rx,
            stop,
            heard: Cell::new(None),
            waiting: RefCell::default(),
        }
    }
    pub(super) fn take(&self, ctx: &egui::Context) -> Vec<Tap> {
        if cfg!(feature = "puppet") || self.heard.get() == Some(false) {
            return from_events(ctx);
        }
        let k = ctx.pixels_per_point();
        let tap = |d: Down| Tap {
            key: d.key,
            ago: d.when.elapsed().as_secs_f32() * 1000.,
            at: egui::pos2(d.x as f32 / k, d.y as f32 / k),
        };
        let taps: Vec<Tap> = self.rx.try_iter().map(tap).collect();
        if !taps.is_empty() {
            self.heard.set(Some(true));
            self.waiting.borrow_mut().clear();
        } else if self.heard.get().is_none() {
            let mut waiting = self.waiting.borrow_mut();
            let events = from_events(ctx).into_iter();
            waiting.extend(events.map(|t| (Instant::now(), t)));
            let late = waiting
                .first()
                .is_some_and(|(t, _)| t.elapsed().as_millis() > 60);
            if late {
                self.heard.set(Some(false));
                let ago = |(when, t): (Instant, Tap)| Tap {
                    ago: when.elapsed().as_secs_f32() * 1000.,
                    ..t
                };
                return waiting.drain(..).map(ago).collect();
            }
        }
        taps
    }
}
impl Drop for Fingers {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
fn from_events(ctx: &egui::Context) -> Vec<Tap> {
    ctx.input(|i| {
        let at = i.pointer.latest_pos().unwrap_or_default();
        let key = |e: &egui::Event| match e {
            egui::Event::PointerButton {
                button,
                pressed: true,
                ..
            } => Some(match button {
                egui::PointerButton::Primary => 1,
                egui::PointerButton::Secondary => 2,
                _ => 4,
            }),
            egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                ..
            } if *key != egui::Key::Escape => {
                // The letters and digits have the numbers Windows gives them.
                Some(key.name().bytes().next().unwrap_or(b'?') as u16)
            }
            _ => None,
        };
        let taps = i.events.iter().filter_map(key);
        taps.map(|key| Tap { key, ago: 0., at }).collect()
    })
}
