//! Transient desk effects. Only a held, lit, or settling control retains a tween.
use super::*;
use egui::{emath::TSTransform, Context, Id, Key, Painter, PointerButton, Response, Shape};
use std::collections::VecDeque;

const PRESS: f64 = 0.120;
const RELEASE: f64 = 0.240;
const SHINE: f64 = 0.800;
const LIFETIME: f64 = 3.500;
const PRINTS: usize = 40;
const FRAME: Duration = Duration::from_nanos(16_666_667);

fn fraction(age: f64, duration: f64) -> f32 {
    (age / duration).clamp(0., 1.) as f32
}
fn quad_out(t: f32) -> f32 {
    1. - (1. - t).powi(2)
}
fn back_out(t: f32) -> f32 {
    let u = t - 1.;
    1. + u * u * (2.70158 * u + 1.70158)
}
fn about(center: Pos2, scale: f32) -> TSTransform {
    TSTransform::new(center.to_vec2() * (1. - scale), scale)
}

#[derive(Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    began: f64,
    duration: f64,
    bounce: bool,
}
impl Tween {
    fn still(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            began: 0.,
            duration: 0.,
            bounce: false,
        }
    }
    fn value(self, now: f64) -> f32 {
        if !self.moving(now) {
            return self.to;
        }
        let t = fraction(now - self.began, self.duration);
        let k = if self.bounce {
            back_out(t)
        } else {
            quad_out(t)
        };
        self.from + (self.to - self.from) * k
    }
    fn moving(self, now: f64) -> bool {
        self.from != self.to && now < self.began + self.duration
    }
    fn retarget(&mut self, now: f64, to: f32, duration: f64, bounce: bool) {
        if self.to != to {
            *self = Self {
                from: self.value(now),
                to,
                began: now,
                duration,
                bounce,
            };
        }
    }
}

#[derive(Clone)]
struct Control {
    glow: Tween,
    scale: Tween,
    armed: Option<Key>,
    tap_until: Option<f64>,
    seen: u64,
}
impl Default for Control {
    fn default() -> Self {
        Self {
            glow: Tween::still(0.),
            scale: Tween::still(1.),
            armed: None,
            tap_until: None,
            seen: 0,
        }
    }
}
impl Control {
    fn moving(&self, now: f64) -> bool {
        self.glow.moving(now) || self.scale.moving(now) || self.tap_until.is_some()
    }
}
#[derive(Clone, Copy)]
struct Print {
    uv: Vec2,
    born: f64,
    angle: f32,
}
impl Print {
    fn opacity(self, now: f64) -> f32 {
        0.28 * (1. - fraction(now - self.born, LIFETIME).powi(2))
    }
    /// Pressed on with some weight.
    fn press(self, now: f64) -> f32 {
        1.25 - 0.25 * back_out(fraction(now - self.born, PRESS + PRESS))
    }
}

impl Print {
    fn shape(self, board: Rect, now: f64, p: Palette) -> Shape {
        let at = board.min + self.uv * board.size();
        let size = 40. * paws_scale(board) * self.press(now);
        print(at, size, self.angle, self.opacity(now), p)
    }
}
fn paws_scale(board: Rect) -> f32 {
    (board.width() / 1180.).min(board.height() / 676.).min(1.)
}
pub(super) fn print(at: Pos2, size: f32, angle: f32, opacity: f32, p: Palette) -> Shape {
    if lens::ready() {
        lens::paw(at, size, angle, (opacity * 3.2).min(1.), p)
    } else {
        super::glass::paw_shape(
            at,
            size,
            angle,
            alpha(p.paws, (opacity * 255.).round() as u8),
        )
    }
}

#[derive(Clone)]
struct Motion {
    visible: bool,
    reduced: bool,
    opened: Option<f64>,
    prints: VecDeque<Print>,
    serial: u32,
    controls: HashMap<Id, Control>,
    shortcut: Option<(Key, f64)>,
    board: Rect,
    /// Where paws were asked for in this frame. True: with the right button.
    hits: Vec<(Pos2, bool)>,
    /// Places where the right button has something else to do.
    taken: Vec<Rect>,
    /// The last paw of a stroke with the right button, and the foot it was.
    stroke: Option<(Pos2, f32)>,
    /// The line of a list under the pointer.
    line: Option<Rect>,
    last_input: Option<f64>,
    pass: u64,
}
impl Motion {
    fn scale(&self) -> f32 {
        paws_scale(self.board)
    }
}
impl Default for Motion {
    fn default() -> Self {
        Self {
            visible: false,
            reduced: false,
            opened: None,
            prints: VecDeque::new(),
            serial: 0,
            controls: HashMap::new(),
            shortcut: None,
            board: Rect::ZERO,
            hits: vec![],
            taken: vec![],
            stroke: None,
            line: None,
            last_input: None,
            pass: 0,
        }
    }
}
fn state<T>(ctx: &Context, f: impl FnOnce(&mut Motion) -> T) -> T {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default(Id::new("glass-motion"))))
}

/// Apply the board-opening transform to the existing interactive layer. egui uses its inverse
/// for hit testing. The backdrop is painted in the inverse viewport so it fills the window.
pub(super) fn begin(ui: &egui::Ui, board: Rect, reduced: bool) -> TSTransform {
    let ctx = ui.ctx();
    let (now, visible, focused) = ctx.input(|i| {
        (
            i.time,
            !i.viewport().close_requested() && i.viewport().minimized != Some(true),
            i.focused,
        )
    });
    let pass = ctx.cumulative_pass_nr();
    let (scale, accept) = state(ctx, |m| {
        if !visible {
            *m = Motion::default();
            return (1., false);
        }
        if !m.visible && !reduced {
            m.opened = Some(now);
        }
        if reduced {
            m.opened = None;
            m.prints.clear();
        }
        m.visible = true;
        m.reduced = reduced;
        m.pass = pass;
        m.board = board;
        m.hits.clear();
        m.taken.clear();
        m.line = None;
        m.prints.retain(|p| now - p.born < LIFETIME);
        if m.opened.is_some_and(|t| now - t >= SHINE) {
            m.opened = None;
        }
        let scale = m
            .opened
            .map_or(1., |t| 0.94 + 0.06 * back_out(fraction(now - t, RELEASE)));
        (scale, !reduced && focused && m.last_input != Some(now))
    });
    let transform = about(board.center(), scale);
    ctx.set_transform_layer(ui.layer_id(), transform);
    if accept && !ctx.memory(|m| m.any_popup_open()) && !ctx.is_context_menu_open() {
        let busy = on_control(ctx);
        let hits: Vec<_> = ctx.input(|i| {
            let press = i.events.iter().filter_map(|e| match e {
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed: true,
                    ..
                } => Some((*pos, *button)),
                _ => None,
            });
            press
                .filter(|(_, b)| match b {
                    PointerButton::Primary => !busy,
                    b => *b == PointerButton::Secondary,
                })
                .map(|(at, b)| (at, b == PointerButton::Secondary))
                .collect()
        });
        let ours = |at: Pos2| ctx.layer_id_at(at).is_none_or(|l| l == ui.layer_id());
        let hits = hits.into_iter().filter(|(at, _)| ours(*at));
        let hits: Vec<_> = hits.map(|(at, r)| (transform.inverse() * at, r)).collect();
        state(ctx, |m| {
            m.last_input = Some(now);
            m.hits = hits;
        });
    }
    transform
}
/// Is there something under the pointer that answers a press? Then the press is not for a paw.
fn on_control(ctx: &Context) -> bool {
    let ids: Vec<Id> = ctx.interaction_snapshot(|s| s.contains_pointer.iter().copied().collect());
    ids.into_iter().any(|id| {
        ctx.read_response(id)
            .is_some_and(|r| r.sense.senses_click() && r.enabled())
    })
}
/// The right button opens something here.
pub(super) fn own_right_click(ctx: &Context, r: Rect) {
    state(ctx, |m| m.taken.push(r));
}
/// Covers let nothing through, so a print that falls on one is pressed on top of it as well.
pub(super) fn over(paint: &Painter, r: Rect, p: Palette) {
    let now = paint.ctx().input(|i| i.time);
    let shapes = state(paint.ctx(), |m| {
        let near = |x: &&Print| r.expand(30.).contains(m.board.min + x.uv * m.board.size());
        let near = m.prints.iter().filter(near);
        near.map(|x| x.shape(m.board, now, p)).collect::<Vec<_>>()
    });
    paint.with_clip_rect(r).extend(shapes);
}
/// A number on its way to another one: `speed` is how much of the way it makes, 0 stands at once.
pub(super) fn follow(ctx: &Context, id: Id, to: f32, speed: f32) -> f32 {
    let pass = ctx.cumulative_pass_nr();
    let dt = ctx.input(|i| i.stable_dt.min(0.05));
    let still = speed <= 0. || state(ctx, |m| m.reduced);
    let last = ctx.data(|d| d.get_temp::<(f32, u64)>(id));
    let from = last
        .filter(|(_, p)| p + 1 >= pass && !still)
        .map_or(to, |l| l.0);
    let left = (to - from) * (-dt * speed).exp();
    let now = if left.abs() < 0.7 { to } else { to - left };
    ctx.data_mut(|d| d.insert_temp(id, (now, pass)));
    if now != to {
        ctx.request_repaint();
    }
    now
}
/// A rectangle on its way to another one. The side in front hurries and the one behind follows, so
/// it stretches like a drop.
pub(super) fn glide(ctx: &Context, id: Id, to: Rect) -> Rect {
    let pass = ctx.cumulative_pass_nr();
    let dt = ctx.input(|i| i.stable_dt.min(0.1));
    let still = state(ctx, |m| m.reduced);
    let last = ctx.data(|d| d.get_temp::<(Rect, u64)>(id));
    let mut r = match last {
        Some((r, p)) if p + 1 >= pass && !still => r,
        _ => to,
    };
    let step = |from: f32, to: f32, hurry: bool| {
        let left = (to - from) * (-dt * if hurry { 30. } else { 17. }).exp();
        if left.abs() < 0.3 {
            to
        } else {
            to - left
        }
    };
    let way = to.center() - r.center();
    r.min.x = step(r.min.x, to.min.x, way.x < 0.);
    r.max.x = step(r.max.x, to.max.x, way.x > 0.);
    r.min.y = step(r.min.y, to.min.y, way.y < 0.);
    r.max.y = step(r.max.y, to.max.y, way.y > 0.);
    ctx.data_mut(|d| d.insert_temp(id, (r, pass)));
    if r != to {
        ctx.request_repaint();
    }
    r
}
/// This line of a list is under the pointer.
pub(super) fn point_at(ctx: &Context, r: Rect) {
    state(ctx, |m| m.line = Some(r));
}
/// Where the glass under the pointed line is now, and how much of it can be seen. `top` moves with
/// the list, so scrolling does not drag the glass behind.
pub(super) fn line_glass(ctx: &Context, top: f32) -> Option<(Rect, f32)> {
    let id = Id::new("line-glass");
    let up = Vec2::new(0., top);
    let line = state(ctx, |m| m.line).map(|r| r.translate(-up));
    let seen =
        ctx.animate_bool_with_time(id, line.is_some(), if line.is_some() { 0.10 } else { 0.16 });
    if seen <= 0. {
        ctx.data_mut(|d| d.remove::<(Rect, u64)>(id));
        return None;
    }
    let rest = || ctx.data(|d| d.get_temp::<(Rect, u64)>(id)).map(|v| v.0);
    let to = line.or_else(rest)?;
    Some((glide(ctx, id, to).translate(up), seen))
}
pub(super) fn shortcut(ctx: &Context, key: Key) {
    let now = ctx.input(|i| i.time);
    state(ctx, |m| m.shortcut = Some((key, now)));
}
pub(super) fn take_shortcut(ctx: &Context, key: Key) -> bool {
    let first = ctx.input_mut(|i| {
        let first = i.events.iter().any(|e| matches!(e, egui::Event::Key { key:k,pressed:true,repeat:false,modifiers,.. } if *k == key && modifiers.is_none()));
        i.consume_key(egui::Modifiers::NONE, key) && first
    });
    if first {
        shortcut(ctx, key);
    }
    first
}
pub(super) struct Feedback {
    pub light: f32,
    pub scale: f32,
    pub clicked: bool,
}
impl Feedback {
    /// Scale the complete painted control around its center, including type, keycap and icon.
    /// Its allocation, focus order and hit rectangle stay fixed.
    pub fn paint(&self, paint: &Painter, r: Rect, draw: impl FnOnce()) {
        if (self.scale - 1.).abs() < 0.00001 {
            draw();
            return;
        }
        let layer = paint.layer_id();
        let start = paint.ctx().graphics_mut(|g| g.entry(layer).next_idx());
        draw();
        paint.ctx().graphics_mut(|g| {
            let list = g.entry(layer);
            list.transform_range(start, list.next_idx(), about(r.center(), self.scale));
        });
    }
}

/// Pointer, focused Space/Enter, accessibility clicks and the desk's own shortcut share a face.
/// A held keyboard key activates once on release. Leaving a pressed target cancels its bounce.
pub(super) fn alive(resp: &Response, enabled: bool, hotkey: Option<Key>) -> Feedback {
    let ctx = &resp.ctx;
    let focus = resp.has_focus();
    let (now, window_focus, primary, held, key_events) = ctx.input(|i| {
        let keys = if focus {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key {
                        key: key @ (Key::Space | Key::Enter),
                        pressed,
                        repeat,
                        modifiers,
                        ..
                    } => Some((*key, *pressed, *repeat, modifiers.is_none())),
                    _ => None,
                })
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        (
            i.time,
            i.focused,
            i.pointer.primary_down(),
            hotkey.is_some_and(|k| i.key_down(k)),
            keys,
        )
    });
    let hovered = resp.hovered();
    let primary_click = resp.clicked_by(PointerButton::Primary);
    let pointer_down = resp.is_pointer_button_down_on() && resp.contains_pointer() && primary;
    let generic_click = primary_click || resp.clicked() && key_events.is_empty();
    state(ctx, |m| {
        if !m.visible || !enabled || !resp.enabled() {
            m.controls.remove(&resp.id);
            return Feedback {
                light: 0.,
                scale: 1.,
                clicked: false,
            };
        }
        let lit = hovered || focus;
        let shortcut = m.shortcut.filter(|(key, _)| hotkey == Some(*key));
        let quick_shortcut = shortcut.is_some_and(|(_, when)| when == now && !held);
        if !lit
            && !pointer_down
            && shortcut.is_none()
            && !generic_click
            && !m.controls.contains_key(&resp.id)
        {
            return Feedback {
                light: 0.,
                scale: 1.,
                clicked: false,
            };
        }
        let c = m.controls.entry(resp.id).or_default();
        c.seen = m.pass;
        let mut released = false;
        let key_cancelled = c.armed.is_some() && (!focus || !window_focus);
        if focus && window_focus {
            for &(key, pressed, repeat, plain) in &key_events {
                if pressed && plain && !repeat && c.armed.is_none() {
                    c.armed = Some(key);
                }
                if !pressed && c.armed == Some(key) {
                    c.armed = None;
                    released = true;
                }
            }
        } else {
            c.armed = None;
        }
        // A screen reader may press a control while another window has the focus.
        let clicked = generic_click || window_focus && released;
        let down =
            window_focus && (pointer_down || c.armed.is_some() || held && shortcut.is_some());
        if m.reduced {
            c.glow = Tween::still(if lit { 1. } else { 0. });
            c.scale = Tween::still(1.);
            c.tap_until = None;
        } else {
            c.glow
                .retarget(now, if lit { 1. } else { 0. }, PRESS, false);
            // A complete tap can arrive in one OS input packet. Keep its press visible.
            if !down && (clicked || quick_shortcut) && (c.scale.value(now) - 1.).abs() < 0.001 {
                c.tap_until = Some(now + PRESS);
            }
            if down || c.tap_until.is_some_and(|t| t > now) {
                c.scale.retarget(now, 0.96, PRESS, false);
            } else {
                let at = c.tap_until.take().unwrap_or(now);
                let cancel = key_cancelled || !window_focus || primary && !pointer_down;
                c.scale
                    .retarget(at, 1., if cancel { PRESS } else { RELEASE }, !cancel);
            }
        }
        let result = Feedback {
            light: c.glow.value(now),
            scale: c.scale.value(now),
            clicked,
        };
        if !lit && !down && !c.moving(now) {
            m.controls.remove(&resp.id);
        }
        result
    })
}

pub(super) fn finish(
    ui: &egui::Ui,
    board: Rect,
    p: Palette,
    under: egui::layers::ShapeIdx,
    reduced: bool,
    marks: &[(Pos2, f32, f32, f32)],
) {
    let ctx = ui.ctx();
    let shortcut = state(ctx, |m| m.shortcut);
    let (now, held, hand) = ctx.input(|i| {
        (
            i.time,
            shortcut.is_some_and(|(key, _)| i.key_down(key)),
            i.pointer
                .latest_pos()
                .filter(|_| i.pointer.secondary_down()),
        )
    });
    let (doodles, shine, moving) = state(ctx, |m| {
        let mut shapes = Vec::new();
        let scale = m.scale();
        if reduced {
            m.prints.clear();
            m.hits.clear();
            m.opened = None;
            // Keep keyboard ownership so an active reduced-motion control still releases.
            for c in m.controls.values_mut() {
                c.scale = Tween::still(1.);
                c.tap_until = None;
            }
        }
        let mut fresh: Vec<(Pos2, Option<f32>)> = vec![];
        for (at, right) in std::mem::take(&mut m.hits) {
            if right && m.taken.iter().any(|r| r.contains(at)) {
                continue;
            }
            if right {
                m.stroke = Some((at, 1.));
            }
            fresh.push((at, None));
        }
        // The right button held and moved: the cat walks along.
        match (m.stroke, hand) {
            (Some((last, foot)), Some(at)) => {
                let way = at - last;
                if way.length() > 42. * scale && !reduced {
                    let ahead = way.normalized();
                    let side = Vec2::new(-ahead.y, ahead.x) * foot * 9. * scale;
                    fresh.push((at + side, Some(way.x.atan2(-way.y).to_degrees())));
                    m.stroke = Some((at, -foot));
                }
            }
            _ => m.stroke = None,
        }
        for (point, way) in fresh {
            if m.prints.len() == PRINTS {
                m.prints.pop_front();
            }
            m.serial = m.serial.wrapping_add(1);
            let hash = Id::new((m.serial, point.x.to_bits(), point.y.to_bits())).value();
            m.prints.push_back(Print {
                uv: (point - board.min) / board.size(),
                born: now,
                angle: way.unwrap_or((hash % 81) as f32 - 40.),
            });
        }
        for &(at, size, angle, opacity) in marks {
            shapes.push(print(at, size, angle, opacity, p));
        }
        shapes.extend(m.prints.iter().map(|x| x.shape(board, now, p)));
        m.controls.retain(|_, c| c.seen == m.pass);
        if !held {
            m.shortcut = None;
        }
        let sweep = m.opened.map(|t| fraction(now - t, SHINE));
        let moving = m.visible
            && !reduced
            && (sweep.is_some()
                || !m.prints.is_empty()
                || m.controls.values().any(|c| c.moving(now)));
        (shapes, sweep, moving)
    });
    ui.painter().set(under, Shape::Vec(doodles));
    if let Some(t) = shine {
        super::glass::shine(ui.painter(), board, t);
    }
    if moving {
        ctx.request_repaint_after(FRAME);
    }
}
