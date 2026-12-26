//! Transient desk effects. Only a held, lit, or settling control retains a tween.
use super::*;
use egui::{emath::TSTransform, Context, Id, Key, Painter, PointerButton, Response, Shape};
use std::collections::VecDeque;

const PRESS: f64 = 0.120;
const RELEASE: f64 = 0.240;
const SHINE: f64 = 0.800;
const LIFETIME: f64 = 3.500;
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
}

#[derive(Clone, Default)]
struct Motion {
    visible: bool,
    reduced: bool,
    opened: Option<f64>,
    prints: VecDeque<Print>,
    serial: u32,
    controls: HashMap<Id, Control>,
    shortcut: Option<(Key, f64)>,
    // Candidate primary downs are removed as real surfaces lay out, including scrolled cards.
    hits: Vec<Pos2>,
    header_labels: Vec<Rect>,
    covers: Vec<Rect>,
    last_input: Option<f64>,
    pass: u64,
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
        m.header_labels.clear();
        m.covers.clear();
        m.hits.clear();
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
    if accept && !ctx.memory(|m| m.any_popup_open()) {
        let mut hits = ctx.input(|i| {
            i.events
                .iter()
                .rev()
                .filter_map(|e| match e {
                    egui::Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: true,
                        ..
                    } => Some(*pos),
                    _ => None,
                })
                .take(8)
                .collect::<Vec<_>>()
        });
        hits.reverse();
        hits.retain(|p| {
            ctx.layer_id_at(*p)
                .is_none_or(|layer| layer == ui.layer_id())
        });
        state(ctx, |m| {
            m.last_input = Some(now);
            m.hits.extend(
                hits.into_iter()
                    .map(|p| transform.inverse() * p)
                    .filter(|p| in_board(board, *p, 0.)),
            );
        });
    }
    transform
}
fn in_board(board: Rect, p: Pos2, margin: f32) -> bool {
    let r = board.shrink(margin);
    let radius = (30. - margin).max(0.);
    let inner = r.shrink(radius);
    r.contains(p) && inner.clamp(p).distance_sq(p) <= radius * radius
}

pub(super) fn block(paint: &Painter, r: Rect) {
    let area = r.intersect(paint.clip_rect());
    if !area.is_positive() {
        return;
    }
    state(paint.ctx(), |m| {
        m.hits.retain(|p| !area.contains(*p));
        if (!m.hits.is_empty() || !m.prints.is_empty())
            && !m.covers.iter().any(|r| r.contains_rect(area))
        {
            m.covers.retain(|r| !area.contains_rect(*r));
            m.covers.push(area);
        }
    });
}
pub(super) fn header_label(paint: &Painter, bounds: Rect) {
    let bounds = bounds.expand(2.);
    state(paint.ctx(), |m| {
        m.hits.retain(|p| !bounds.contains(*p));
        m.header_labels.push(bounds);
    });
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
    let claimed = (resp.is_pointer_button_down_on() || primary_click).then(|| {
        resp.interact_rect
            .expand(ctx.style().interaction.interact_radius)
    });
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
        if let Some(hit) = claimed {
            m.hits.retain(|pt| !hit.contains(*pt));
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
    marks: &[(Pos2, f32, f32)],
) {
    let ctx = ui.ctx();
    let shortcut = state(ctx, |m| m.shortcut);
    let (now, held) = ctx.input(|i| (i.time, shortcut.is_some_and(|(key, _)| i.key_down(key))));
    let (doodles, shine, moving) = state(ctx, |m| {
        let mut shapes = Vec::new();
        let scale = (board.width() / 1180.).min(board.height() / 676.).min(1.);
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
        for point in m.hits.drain(..) {
            if m.prints.len() == 8 {
                m.prints.pop_front();
            }
            m.serial = m.serial.wrapping_add(1);
            let hash = Id::new((m.serial, point.x.to_bits(), point.y.to_bits())).value();
            m.prints.push_back(Print {
                uv: (point - board.min) / board.size(),
                born: now,
                angle: (hash % 81) as f32 - 40.,
            });
        }
        let mut mark = |point: Pos2, size: f32, angle, opacity: f32, covers: &[Rect]| {
            if m.header_labels
                .iter()
                .any(|r| r.expand(size * 0.54).contains(point))
            {
                return;
            }
            shapes.push(super::glass::paw_shape(
                board,
                point,
                size,
                angle,
                alpha(p.paws, (opacity * 255.).round() as u8),
                covers,
            ));
        };
        for &(at, angle, opacity) in marks {
            mark(at, 23., angle, opacity, &[]);
        }
        for print in &m.prints {
            mark(
                board.min + print.uv * board.size(),
                38. * scale,
                print.angle,
                print.opacity(now),
                &m.covers,
            );
        }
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
