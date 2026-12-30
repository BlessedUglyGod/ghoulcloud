//! Drawn icons. No icon font, so nothing depends on what Windows has installed.
use super::*;
use egui::{vec2, Painter, Shape};
use std::f32::consts::{PI, TAU};
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Icon {
    Prev,
    Next,
    Play,
    Pause,
    Shuffle,
    Repeat,
    Volume,
    Mute,
    Heart,
    HeartFull,
    Plus,
    More,
    Search,
    Home,
    Library,
    User,
    Together,
    Gear,
    List,
    Grip,
    Close,
    Fresh,
    Station,
    Feed,
    Repost,
    Rhythm,
    Mail,
}
/// Icons are designed on a 24 by 24 field around the center of `r`.
pub(super) fn icon(a: &Painter, r: Rect, kind: Icon, c: C) {
    let m = r.center();
    let k = r.height().min(r.width()) / 24.;
    let p = |x: f32, y: f32| m + vec2(x, y) * k;
    let pen = Stroke::new(1.8 * k, c);
    let line = |v: &[(f32, f32)]| {
        a.add(Shape::line(v.iter().map(|&(x, y)| p(x, y)).collect(), pen));
    };
    let solid = |v: &[(f32, f32)]| {
        a.add(Shape::convex_polygon(
            v.iter().map(|&(x, y)| p(x, y)).collect(),
            c,
            Stroke::NONE,
        ));
    };
    match kind {
        Icon::Prev => {
            solid(&[(5., -6.), (5., 6.), (-4., 0.)]);
            line(&[(-6., -6.), (-6., 6.)]);
        }
        Icon::Mail => {
            line(&[
                (-8., -5.5),
                (8., -5.5),
                (8., 6.),
                (-8., 6.),
                (-8., -5.5),
                (0., 1.5),
                (8., -5.5),
            ]);
        }
        Icon::Rhythm => {
            a.circle_stroke(m, 8. * k, pen);
            a.circle_filled(m, 3.2 * k, c);
        }
        Icon::Next => {
            solid(&[(-5., -6.), (4., 0.), (-5., 6.)]);
            line(&[(6., -6.), (6., 6.)]);
        }
        Icon::Play => solid(&[(-4.5, -7.), (7., 0.), (-4.5, 7.)]),
        Icon::Pause => {
            for x in [-4., 3.] {
                a.rect_filled(Rect::from_min_max(p(x - 1.4, -6.), p(x + 1.4, 6.)), 1, c);
            }
        }
        Icon::Repeat => {
            line(&[(-7., 0.), (-6., -4.), (-3., -5.), (5., -5.)]);
            line(&[(2., -8.), (5., -5.), (2., -2.)]);
            line(&[(7., 0.), (6., 4.), (3., 5.), (-5., 5.)]);
            line(&[(-2., 8.), (-5., 5.), (-2., 2.)]);
        }
        Icon::Shuffle => {
            line(&[(-8., -5.), (-5., -5.), (4., 5.), (8., 5.)]);
            line(&[(-8., 5.), (-5., 5.), (-2., 2.)]);
            line(&[(1., -2.), (4., -5.), (8., -5.)]);
            for y in [-5., 5.] {
                line(&[(6., y - 2.), (8., y), (6., y + 2.)]);
            }
        }
        Icon::Volume | Icon::Mute => {
            a.rect_filled(Rect::from_min_max(p(-8., -3.), p(-4., 3.)), 0, c);
            solid(&[(-4., -3.), (1., -7.), (1., 7.), (-4., 3.)]);
            if kind == Icon::Volume {
                line(&[(4., -4.), (6., -2.), (6., 2.), (4., 4.)]);
            } else {
                line(&[(4., -3.), (9., 3.)]);
                line(&[(9., -3.), (4., 3.)]);
            }
        }
        Icon::Heart | Icon::HeartFull => {
            // Two round lobes that run down into one point.
            let lobe = |x: f32, i: i32| {
                let t = (150. + 180. * i as f32 / 14.).to_radians();
                (x * 3.9 + 4.1 * t.cos(), -2.3 + 4.1 * t.sin())
            };
            let mut edge = vec![p(0., 7.6)];
            edge.extend((0..=14).map(|i| lobe(-1., i)).map(|(x, y)| p(x, y)));
            edge.extend((0..=14).rev().map(|i| lobe(-1., i)).map(|(x, y)| p(-x, y)));
            if kind == Icon::HeartFull {
                let mut fan = egui::Mesh::default();
                fan.colored_vertex(p(0., 1.), c);
                for v in &edge {
                    fan.colored_vertex(*v, c);
                }
                let n = edge.len() as u32;
                for i in 0..n {
                    fan.add_triangle(0, 1 + i, 1 + (i + 1) % n);
                }
                a.add(Shape::mesh(fan));
                a.add(Shape::closed_line(edge, Stroke::new(0.8 * k, c)));
            } else {
                a.add(Shape::closed_line(edge, pen));
            }
        }
        Icon::Plus => {
            line(&[(-6., 0.), (6., 0.)]);
            line(&[(0., -6.), (0., 6.)]);
        }
        Icon::More => {
            for x in [-6., 0., 6.] {
                a.circle_filled(p(x, 0.), 1.7 * k, c);
            }
        }
        Icon::Search => {
            a.circle_stroke(p(-1.5, -1.5), 5.4 * k, pen);
            line(&[(2.6, 2.6), (7., 7.)]);
        }
        Icon::Home => {
            line(&[(-8., 0.), (0., -7.5), (8., 0.)]);
            line(&[(-5.5, -1.), (-5.5, 7.), (5.5, 7.), (5.5, -1.)]);
        }
        Icon::Library => {
            line(&[(-7., -7.), (-7., 7.)]);
            line(&[(-2.5, -7.), (-2.5, 7.)]);
            line(&[(2.5, -6.5), (7., 6.5)]);
        }
        Icon::User => {
            a.circle_stroke(p(0., -3.), 3.7 * k, pen);
            a.add(Shape::line(
                (0..=12)
                    .map(|i| {
                        let t = PI + PI * i as f32 / 12.;
                        p(7. * t.cos(), 8. + 5.5 * t.sin())
                    })
                    .collect(),
                pen,
            ));
        }
        Icon::Together => {
            // Two people, shoulder to shoulder.
            for (x, r) in [(-3.6, 3.2), (4.4, 2.6)] {
                a.circle_stroke(p(x, -3.2), r * k, pen);
            }
            let arc = |x: f32, w: f32, from: f32| {
                let v = (0..=10).map(|i| {
                    let t = PI + PI * (from + (1. - from) * i as f32 / 10.);
                    p(x + w * t.cos(), 7.4 + 5.2 * t.sin())
                });
                a.add(Shape::line(v.collect(), pen));
            };
            arc(-3.6, 5.4, 0.);
            arc(4.4, 4.4, 0.45);
        }
        Icon::Gear => {
            a.circle_stroke(m, 5. * k, pen);
            a.circle_filled(m, 1.7 * k, c);
            for i in 0..8 {
                let t = TAU * i as f32 / 8.;
                let v = vec2(t.cos(), t.sin()) * k;
                a.line_segment([m + v * 5.8, m + v * 8.3], pen);
            }
        }
        Icon::List => {
            for y in [-5., 0., 5.] {
                line(&[(-3., y), (7., y)]);
                a.circle_filled(p(-7., y), 1.2 * k, c);
            }
        }
        Icon::Grip => {
            for x in [-2.5, 2.5] {
                for y in [-5., 0., 5.] {
                    a.circle_filled(p(x, y), 1.4 * k, c);
                }
            }
        }
        Icon::Station => {
            // A dot that sends to both sides.
            a.circle_filled(m, 2. * k, c);
            for (r, side) in [(4.6, 0.), (4.6, 180.), (8., 0.), (8., 180.)] {
                let bow = (0..=8).map(|i| {
                    let t = (side - 42. + 84. * i as f32 / 8.0_f32).to_radians();
                    p(r * t.cos(), r * t.sin())
                });
                a.add(Shape::line(bow.collect(), pen));
            }
        }
        Icon::Fresh => {
            // Most of a circle that ends in an arrow.
            let at = |deg: f32| {
                let t = deg.to_radians();
                p(6.4 * t.cos(), 6.4 * t.sin())
            };
            a.add(Shape::line(
                (0..=24).map(|i| at(-40. + 290. * i as f32 / 24.)).collect(),
                pen,
            ));
            line(&[(4.9, -8.4), (5., -4.1), (0.8, -4.3)]);
        }
        Icon::Feed => {
            // A new card on top of the lines of the older ones.
            let card = Rect::from_min_max(p(-7.5, -7.5), p(7.5, 0.));
            a.rect_stroke(card, 2.5 * k, pen, egui::StrokeKind::Middle);
            line(&[(-6., 4.), (6., 4.)]);
            line(&[(-3.5, 7.8), (3.5, 7.8)]);
        }
        Icon::Repost => {
            // Two arrows that hand something on to each other.
            line(&[(3., 5.), (-5.5, 5.), (-5.5, -4.5)]);
            line(&[(-8.6, -1.6), (-5.5, -4.8), (-2.4, -1.6)]);
            line(&[(-3., -5.), (5.5, -5.), (5.5, 4.5)]);
            line(&[(2.4, 1.6), (5.5, 4.8), (8.6, 1.6)]);
        }
        Icon::Close => {
            line(&[(-4.5, -4.5), (4.5, 4.5)]);
            line(&[(-4.5, 4.5), (4.5, -4.5)]);
        }
    }
}
/// A round glass button with one icon. The name is spoken and shown on hover.
pub(super) fn icon_button(
    ui: &mut egui::Ui,
    r: Rect,
    id: impl std::hash::Hash,
    kind: Icon,
    name: &str,
    p: Palette,
    on: bool,
) -> egui::Response {
    let resp = interact(ui, r, id, name);
    let feedback = motion::alive(&resp, true, None);
    feedback.paint(ui.painter(), r, || {
        if feedback.light > 0.001 {
            pill_face(ui.painter(), r, r.height() * 0.5, p, false, feedback.light);
        }
        if resp.has_focus() {
            focus_ring(ui.painter(), r, p);
        }
        let ink = if on {
            p.hot
        } else {
            mix(p.soft, p.text, feedback.light)
        };
        icon(
            ui.painter(),
            Rect::from_center_size(r.center(), Vec2::splat(18.)),
            kind,
            ink,
        );
    });
    let mut resp = resp.on_hover_text(name);
    if feedback.clicked {
        resp.flags |= egui::response::Flags::FAKE_PRIMARY_CLICKED;
    }
    resp
}
