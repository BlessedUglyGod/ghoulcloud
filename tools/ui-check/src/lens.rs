//! The checks have no graphics card, so the window paints the plain way. Pictures of the real glass
//! come from the program itself, see src/desktop/puppet.rs.
use super::*;
use egui::Shape;
pub(super) fn ready() -> bool {
    false
}
pub(super) fn glass(_: &egui::Context, _: Glass) -> Shape {
    Shape::Noop
}
pub(super) fn wallpaper(_: Rect, _: Palette) -> Shape {
    Shape::Noop
}
pub(super) fn scene(_: Rect) -> Shape {
    Shape::Noop
}
pub(super) fn fade(_: Rect, _: f32, _: f32, _: f32) -> Shape {
    Shape::Noop
}
pub(super) fn paw(_: Pos2, _: f32, _: f32, _: f32, _: Palette) -> Shape {
    Shape::Noop
}

pub(super) fn matter(_: ghoulcloud::Matter) {}
