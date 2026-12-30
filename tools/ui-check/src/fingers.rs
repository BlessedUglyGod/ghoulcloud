//! The checks press keys through the window's events, there is no keyboard to look at.
use super::*;
pub(super) struct Tap {
    pub key: u16,
    pub ago: f32,
    pub at: Pos2,
}
pub(super) struct Fingers;
impl Fingers {
    pub(super) fn start(_: isize) -> Self {
        Self
    }
    pub(super) fn take(&self, ctx: &egui::Context) -> Vec<Tap> {
        ctx.input(|i| {
            let at = i.pointer.latest_pos().unwrap_or_default();
            let key = |e: &egui::Event| match e {
                egui::Event::PointerButton { pressed: true, .. } => Some(1),
                egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    ..
                } if *key != egui::Key::Escape => Some(key.name().as_bytes()[0] as u16),
                _ => None,
            };
            let taps = i.events.iter().filter_map(key);
            taps.map(|key| Tap { key, ago: 0., at }).collect()
        })
    }
}
