//! Glass surfaces and controls drawn by the native egui painter. No external UI assets or WebView.
use super::*;
use egui::{pos2, vec2, Align2, FontFamily, FontId, Painter, Shape, Ui, WidgetInfo, WidgetType};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
pub(super) fn mix(a: C, b: C, t: f32) -> C {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0., 1.)).round() as u8;
    C::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}
pub(super) fn alpha(a: C, n: u8) -> C {
    // egui_glow composites its vertex colors in gamma space.
    a.gamma_multiply(n as f32 / 255.)
}
pub(super) fn font(s: f32, w: u16) -> FontId {
    FontId::new(
        s,
        if w >= 700 {
            FontFamily::Name("desk-bold".into())
        } else if w >= 600 {
            FontFamily::Name("desk-semi".into())
        } else {
            FontFamily::Proportional
        },
    )
}
pub(super) fn fonts(ctx: &egui::Context) {
    let mut d = egui::FontDefinitions::default();
    let fallback = d
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (name, data, kind) in [
        (
            "rubik-medium",
            &include_bytes!("../../assets/rubik/Medium.ttf")[..],
            FontFamily::Proportional,
        ),
        (
            "rubik-semi",
            &include_bytes!("../../assets/rubik/SemiBold.ttf")[..],
            FontFamily::Name("desk-semi".into()),
        ),
        (
            "rubik-bold",
            &include_bytes!("../../assets/rubik/Bold.ttf")[..],
            FontFamily::Name("desk-bold".into()),
        ),
    ] {
        d.font_data
            .insert(name.into(), egui::FontData::from_static(data).into());
        let mut family = vec![name.into()];
        family.extend(fallback.clone());
        d.families.insert(kind, family);
    }
    // Fancy letters in artist names. Windows has them, the bundled fonts do not.
    if let Ok(symbols) = std::fs::read("C:/Windows/Fonts/seguisym.ttf") {
        d.font_data.insert(
            "windows-symbols".into(),
            egui::FontData::from_owned(symbols).into(),
        );
        for family in d.families.values_mut() {
            family.push("windows-symbols".into());
        }
    }
    ctx.set_fonts(d);
}
// Clip the convex rounded outline at each light stop. Every triangle stays within one
// linear color ramp, even on wide cards where a center fan would smear the middle stop.
fn outline(r: Rect, radius: f32) -> Vec<Pos2> {
    let rad = radius.min(r.width().min(r.height()) * 0.5).max(0.);
    if rad < 0.01 {
        return vec![
            r.left_top(),
            r.right_top(),
            r.right_bottom(),
            r.left_bottom(),
        ];
    }
    let mut points = Vec::with_capacity(44);
    for (center, start) in [
        (r.right_top() + vec2(-rad, rad), -FRAC_PI_2),
        (r.right_bottom() - vec2(rad, rad), 0.),
        (r.left_bottom() + vec2(rad, -rad), FRAC_PI_2),
        (r.left_top() + vec2(rad, rad), PI),
    ] {
        for i in 0..=10 {
            let t = start + FRAC_PI_2 * i as f32 / 10.;
            points.push(center + vec2(t.cos(), t.sin()) * rad);
        }
    }
    points
}
fn clip_polygon(points: &[Pos2], distance: impl Fn(Pos2) -> f32) -> Vec<Pos2> {
    let Some(&last) = points.last() else {
        return Vec::new();
    };
    let mut prev = last;
    let mut a = distance(prev);
    let mut out = Vec::with_capacity(points.len() + 2);
    for &next in points {
        let b = distance(next);
        if (a < 0.) != (b < 0.) {
            out.push(prev + (next - prev) * (a / (a - b)));
        }
        if b >= 0. {
            out.push(next);
        }
        prev = next;
        a = b;
    }
    out
}
fn blend(a: C, b: C, t: f32) -> C {
    let t = t.clamp(0., 1.);
    let a = a.to_array();
    let b = b.to_array();
    let [r, g, b, a] =
        std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8);
    C::from_rgba_premultiplied(r, g, b, a)
}
fn light_axis(angle: f32) -> Vec2 {
    let (y, x) = angle.to_radians().sin_cos();
    vec2(x, y)
}
fn material(r: Rect, radius: f32, angle: f32, stops: &[(f32, C)]) -> Shape {
    let edge = outline(r, radius);
    let axis = light_axis(angle);
    let at = |p: Pos2| (p - r.min).dot(axis) / r.size().dot(axis).max(0.01);
    let mut mesh = egui::Mesh::default();
    for pair in stops.windows(2) {
        let [(lo, a), (hi, b)] = [pair[0], pair[1]];
        let points = clip_polygon(&edge, |p| at(p) - lo);
        let points = clip_polygon(&points, |p| hi - at(p));
        let base = mesh.vertices.len() as u32;
        for point in &points {
            mesh.colored_vertex(*point, blend(a, b, (at(*point) - lo) / (hi - lo)));
        }
        for i in 2..points.len() as u32 {
            mesh.add_triangle(base, base + i - 1, base + i);
        }
    }
    Shape::mesh(mesh)
}
fn gradient(r: Rect, radius: f32, a: C, b: C, c: C) -> Shape {
    material(r, radius, 75., &[(0., a), (0.46, b), (1., c)])
}
fn rim(r: Rect, radius: f32, width: f32, p: Palette) -> Shape {
    let outer = outline(r, radius);
    let inner = outline(r.shrink(width), radius - width);
    let axis = light_axis(50.);
    let mut mesh = egui::Mesh::default();
    for (&a, &b) in outer.iter().zip(&inner) {
        let t = ((a - r.min).dot(axis) / r.size().dot(axis)).clamp(0., 1.);
        let color = if t < 0.5 {
            mix(p.soft, p.rim, t * 2.)
        } else {
            mix(p.rim, p.accent, t * 2. - 1.)
        };
        let stops = [(0., 0.75), (0.3, 0.4), (0.5, 0.65), (0.75, 0.4), (1., 0.74)];
        let v = stops.windows(2).find(|s| t <= s[1].0).unwrap();
        let opacity = egui::lerp(v[0].1..=v[1].1, (t - v[0].0) / (v[1].0 - v[0].0));
        let c = alpha(color, (opacity * 255.) as u8);
        mesh.colored_vertex(a, c);
        mesh.colored_vertex(b, c);
    }
    let len = mesh.vertices.len() as u32;
    for i in (0..len).step_by(2) {
        let j = (i + 2) % len;
        mesh.add_triangle(i, j, i + 1);
        mesh.add_triangle(i + 1, j, j + 1);
    }
    Shape::mesh(mesh)
}
fn shadow(r: Rect, radius: f32, color: C, blur: u8, y: i8, spread: u8) -> Shape {
    egui::epaint::Shadow {
        offset: [0, y],
        blur,
        spread,
        color,
    }
    .as_shape(r, radius as u8)
    .into()
}
#[derive(Clone, Copy)]
pub(super) enum Surface {
    Board,
    Card,
    Slab,
    Inset,
}
fn surface_shapes(r: Rect, p: Palette, s: Surface) -> Vec<Shape> {
    let lift = mix(p.card, p.rim, 0.27);
    let (rad, width, fill, depth) = match s {
        Surface::Board => (
            30.,
            2.,
            material(
                r,
                30.,
                68.,
                &[
                    (0., alpha(C::from_rgb(14, 13, 21), 240)),
                    (0.42, alpha(p.card, 219)),
                    (1., alpha(p.deep, 214)),
                ],
            ),
            Some((40, 16, 115)),
        ),
        Surface::Card => (
            21.,
            1.3,
            material(
                r,
                21.,
                75.,
                &[(0., alpha(lift, 179)), (1., alpha(p.card, 97))],
            ),
            Some((12, 4, 41)),
        ),
        Surface::Slab => (
            18.,
            1.5,
            material(
                r,
                18.,
                68.,
                &[
                    (0., alpha(C::from_rgb(14, 13, 21), 230)),
                    (0.42, alpha(p.card, 221)),
                    (1., alpha(p.deep, 209)),
                ],
            ),
            Some((16, 6, 97)),
        ),
        Surface::Inset => (
            13.,
            0.,
            Shape::rect_filled(r, 13, alpha(p.sidebar, 224)),
            None,
        ),
    };
    let mut shapes = Vec::with_capacity(4);
    if let Some((blur, y, a)) = depth {
        shapes.push(shadow(r, rad, alpha(p.bg, a), blur, y, 0));
    }
    shapes.push(fill);
    if width > 0. {
        shapes.push(rim(r, rad, width, p));
    } else {
        shapes.push(Shape::rect_stroke(
            r,
            13,
            Stroke::new(1_f32, alpha(p.rim, 90)),
            egui::StrokeKind::Inside,
        ));
        let inside = r.shrink2(vec2(2., 1.));
        shapes.push(Shape::line_segment(
            [
                pos2(inside.left() + 11., inside.top() + 1.),
                pos2(inside.right() - 11., inside.top() + 1.),
            ],
            Stroke::new(1_f32, alpha(p.bg, 72)),
        ));
    }
    shapes
}
pub(super) fn surface(paint: &Painter, r: Rect, p: Palette, s: Surface) {
    if !matches!(s, Surface::Board) {
        motion::block(paint, r);
    }
    paint.add(Shape::Vec(surface_shapes(r, p, s)));
}
pub(super) fn panel(ui: &mut Ui, p: Palette, content: impl FnOnce(&mut Ui)) {
    let idx = ui.painter().add(Shape::Noop);
    // One point less than the page, so that the right rim is not cut off by its clip.
    let w = ui.available_width() - 1.;
    let resp = Frame::new()
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_min_width((w - 32.).max(1.));
            content(ui);
        })
        .response;
    motion::block(ui.painter(), resp.rect);
    ui.painter()
        .set(idx, Shape::Vec(surface_shapes(resp.rect, p, Surface::Card)));
}
pub(super) fn zone<T>(
    ui: &mut Ui,
    r: Rect,
    salt: impl std::hash::Hash,
    f: impl FnOnce(&mut Ui) -> T,
) -> T {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(salt)
            .max_rect(r)
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(r.intersect(ui.clip_rect()));
    f(&mut child)
}
fn fit_bounds(
    paint: &Painter,
    r: Rect,
    txt: &str,
    s: f32,
    w: u16,
    color: C,
    align: Align2,
) -> Rect {
    let mut job = egui::text::LayoutJob::simple_singleline(txt.into(), font(s, w), color);
    job.wrap.max_width = r.width().max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let g = paint.layout_job(job);
    let rect = align.align_size_within_rect(g.size(), r);
    paint.with_clip_rect(r).galley(rect.min, g, color);
    r.intersect(rect)
}
pub(super) fn fit(paint: &Painter, r: Rect, txt: &str, s: f32, w: u16, color: C, align: Align2) {
    fit_bounds(paint, r, txt, s, w, color, align);
}
pub(super) fn header_text(
    paint: &Painter,
    r: Rect,
    txt: &str,
    s: f32,
    w: u16,
    color: C,
    align: Align2,
) {
    motion::header_label(paint, fit_bounds(paint, r, txt, s, w, color, align));
}
pub(super) fn label(ui: &mut Ui, s: impl Into<String>, size: f32, color: C) {
    let w = if size >= 18. {
        700
    } else if size <= 12. {
        600
    } else {
        500
    };
    ui.label(R::new(s).font(font(size, w)).color(color));
}
pub(super) fn key(paint: &Painter, r: Rect, p: Palette, txt: &str, active: bool) {
    let radius = (r.height() * 0.32).floor();
    paint.add(shadow(r, radius, alpha(p.bg, 71), 4, 2, 0));
    let lift = mix(p.card, p.rim, 0.27);
    paint.add(material(
        r,
        radius,
        90.,
        &[
            (0., lift),
            (
                1.,
                if active {
                    mix(p.card, p.hot, 0.25)
                } else {
                    alpha(p.card, 179)
                },
            ),
        ],
    ));
    paint.rect_stroke(
        r,
        radius as u8,
        Stroke::new(0.75_f32, alpha(p.soft, 68)),
        egui::StrokeKind::Inside,
    );
    fit(
        paint,
        r,
        txt,
        (r.height() * 0.58).floor(),
        700,
        p.text,
        Align2::CENTER_CENTER,
    );
}
pub(super) fn halo(paint: &Painter, r: Rect, rad: f32, p: Palette, t: f32) {
    if t > 0.001 {
        paint.add(shadow(r, rad, alpha(p.glow, (166. * t) as u8), 12, 0, 3));
    }
}
pub(super) fn pill_face(paint: &Painter, r: Rect, rad: f32, p: Palette, active: bool, light: f32) {
    if active {
        paint.add(shadow(r, rad, alpha(p.glow, 116), 15, 5, 0));
    } else {
        paint.add(shadow(r, rad, alpha(p.bg, 51), 8, 3, 0));
    }
    halo(paint, r, rad, p, light);
    let lift = mix(p.card, p.rim, 0.27);
    let (a, b) = if active {
        (p.accent, p.hot)
    } else {
        (mix(lift, p.soft, 0.08), mix(p.card, p.deep, 0.12))
    };
    paint.add(material(
        r,
        rad,
        if active { p.tilt } else { 90. },
        &[
            (0., mix(a, C::WHITE, if active { 0.3 } else { 0.13 })),
            (0.12, a),
            (1., b),
        ],
    ));
    paint.rect_stroke(
        r,
        rad as u8,
        Stroke::new(0.8_f32, alpha(if active { p.accent } else { p.rim }, 115)),
        egui::StrokeKind::Inside,
    );
    if r.width() > 32. {
        let l = rad.min(r.width() * 0.32);
        paint.line_segment(
            [
                pos2(r.left() + l, r.top() + 1.35),
                pos2(r.right() - l, r.top() + 1.35),
            ],
            Stroke::new(0.65_f32, alpha(C::WHITE, if active { 155 } else { 56 })),
        );
    }
}
pub(super) struct GlassButton {
    response: egui::Response,
    activated: bool,
}
impl GlassButton {
    pub fn clicked(&self) -> bool {
        self.activated
    }
    pub fn on_hover_text(mut self, text: &str) -> Self {
        self.response = self.response.on_hover_text(text);
        self
    }
}
pub(super) fn interact(ui: &mut Ui, r: Rect, id: impl std::hash::Hash, s: &str) -> egui::Response {
    let resp = ui.interact(r, ui.id().with(id), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), s));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
pub(super) fn button(ui: &mut Ui, s: impl Into<String>, p: Palette, active: bool) -> GlassButton {
    let s = s.into();
    let gal = ui
        .painter()
        .layout_no_wrap(s.clone(), font(14., 600), p.text);
    let w = (gal.size().x + 27.)
        .max(32.)
        .min(ui.available_width().max(32.));
    let (r, resp) = ui.allocate_exact_size(vec2(w, 35.), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), s.clone()));
    let feedback = motion::alive(&resp, ui.is_enabled(), None);
    feedback.paint(ui.painter(), r, || {
        pill_face(ui.painter(), r, r.height() * 0.5, p, active, feedback.light);
        if resp.has_focus() {
            focus_ring(ui.painter(), r, p);
        }
        fit(
            ui.painter(),
            r.shrink2(vec2(5., 1.)),
            &s,
            14.,
            600,
            if active { p.on } else { p.text },
            Align2::CENTER_CENTER,
        );
    });
    GlassButton {
        response: resp.on_hover_cursor(egui::CursorIcon::PointingHand),
        activated: feedback.clicked,
    }
}
pub(super) fn focus_ring(paint: &Painter, r: Rect, p: Palette) {
    paint.rect_stroke(
        r.expand(1.5),
        9,
        Stroke::new(1.6_f32, p.text),
        egui::StrokeKind::Outside,
    );
}
pub(super) fn rail_item(
    ui: &mut Ui,
    r: Rect,
    id: impl std::hash::Hash,
    place: usize,
    text: &str,
    ico: Icon,
    p: Palette,
    active: bool,
) -> (bool, egui::Response) {
    let resp = interact(ui, r, ("rail", id), text);
    let hotkey = [
        egui::Key::Num1,
        egui::Key::Num2,
        egui::Key::Num3,
        egui::Key::Num4,
        egui::Key::Num5,
    ][place.min(4)];
    let feedback = motion::alive(&resp, true, Some(hotkey));
    feedback.paint(ui.painter(), r, || {
        if active {
            pill_face(ui.painter(), r, 14., p, true, feedback.light)
        } else if feedback.light > 0.001 {
            halo(ui.painter(), r, 14., p, feedback.light);
            ui.painter()
                .rect_filled(r, 14, alpha(p.soft, (feedback.light * 24.) as u8));
        }
        if resp.has_focus() {
            focus_ring(ui.painter(), r, p);
        }
        let ink = if active { p.on } else { p.text };
        rail_words(ui, r, text, ico, ink, 34.);
        key(
            ui.painter(),
            Rect::from_center_size(pos2(r.right() - 19., r.center().y), vec2(21., 21.)),
            p,
            &(place + 1).to_string(),
            active,
        );
    });
    (feedback.clicked, resp)
}
fn rail_words(ui: &Ui, r: Rect, text: &str, ico: Icon, ink: C, right: f32) {
    icon(
        ui.painter(),
        Rect::from_center_size(pos2(r.left() + 22., r.center().y), vec2(20., 20.)),
        ico,
        ink,
    );
    fit(
        ui.painter(),
        Rect::from_min_max(
            pos2(r.left() + 42., r.top()),
            pos2(r.right() - right, r.bottom()),
        ),
        text,
        15.5,
        600,
        ink,
        Align2::LEFT_CENTER,
    );
}
/// A menu entry while its place is being edited.
pub(super) fn grip_item(
    ui: &Ui,
    r: Rect,
    text: &str,
    ico: Icon,
    p: Palette,
    held: bool,
    lit: bool,
    focus: bool,
) {
    pill_face(ui.painter(), r, 14., p, held, if lit { 0.6 } else { 0. });
    if focus {
        focus_ring(ui.painter(), r, p);
    }
    let ink = if held { p.on } else { p.text };
    rail_words(ui, r, text, ico, ink, 34.);
    icon(
        ui.painter(),
        Rect::from_center_size(pos2(r.right() - 18., r.center().y), vec2(20., 20.)),
        Icon::Grip,
        ink,
    );
}
/// One line of the playlist list.
pub(super) fn list_item(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    text: &str,
    tag: Option<&str>,
    p: Palette,
    active: bool,
) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 4., 34.), Sense::hover());
    if !ui.is_rect_visible(r) {
        return false;
    }
    let resp = interact(ui, r, ("list", id), text);
    let feedback = motion::alive(&resp, true, None);
    if active {
        pill_face(ui.painter(), r, 12., p, true, 0.);
    } else if feedback.light > 0.001 {
        ui.painter()
            .rect_filled(r, 12, alpha(p.soft, (feedback.light * 28.) as u8));
    }
    if resp.has_focus() {
        focus_ring(ui.painter(), r.shrink(2.), p);
    }
    let ink = if active { p.on } else { p.text };
    let right = if tag.is_some() { 32. } else { 8. };
    fit(
        ui.painter(),
        Rect::from_min_max(
            pos2(r.left() + 10., r.top()),
            pos2(r.right() - right, r.bottom()),
        ),
        text,
        14.5,
        500,
        ink,
        Align2::LEFT_CENTER,
    );
    if let Some(tag) = tag {
        fit(
            ui.painter(),
            Rect::from_min_max(
                pos2(r.right() - 30., r.top()),
                pos2(r.right() - 8., r.bottom()),
            ),
            tag,
            11.,
            600,
            if active { p.on } else { p.soft },
            Align2::RIGHT_CENTER,
        );
    }
    feedback.clicked
}
pub(super) fn switch(ui: &mut Ui, id: &str, name: &str, on: bool, p: Palette) -> bool {
    let text = ui
        .painter()
        .layout_no_wrap(name.to_owned(), font(14., 600), p.text);
    let (r, _) = ui.allocate_exact_size(vec2(text.size().x + 67., 35.), Sense::hover());
    let resp = ui.interact(r, egui::Id::new(id), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), on, name));
    let feedback = motion::alive(&resp, ui.is_enabled(), None);
    feedback.paint(ui.painter(), r, || {
        pill_face(ui.painter(), r, 17.5, p, false, feedback.light);
        let track = Rect::from_center_size(pos2(r.right() - 26., r.center().y), vec2(37., 21.));
        let (a, b) = if on {
            (C::from_rgb(47, 191, 124), C::from_rgb(91, 227, 164))
        } else {
            (mix(p.card, p.soft, 0.55), mix(p.card, p.soft, 0.4))
        };
        ui.painter()
            .add(material(track, 10.5, 90., &[(0., a), (1., b)]));
        let cx = if on {
            track.right() - 10.5
        } else {
            track.left() + 10.5
        };
        let knob = Rect::from_center_size(pos2(cx, track.center().y), vec2(19., 17.));
        ui.painter().add(shadow(knob, 9., alpha(p.bg, 90), 4, 2, 0));
        ui.painter().rect_filled(knob, 9, C::WHITE);
        fit(
            ui.painter(),
            Rect::from_min_max(r.min + vec2(12., 0.), pos2(track.left() - 5., r.bottom())),
            name,
            14.,
            600,
            p.text,
            Align2::LEFT_CENTER,
        );
        if resp.has_focus() {
            focus_ring(ui.painter(), r, p);
        }
    });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    feedback.clicked
}
pub(super) fn field(
    ui: &mut Ui,
    id: &str,
    value: &mut String,
    hint: &str,
    p: Palette,
    w: f32,
    password: bool,
) -> egui::Response {
    field_with(ui, id, value, hint, p, w, password, None)
}
/// A field with an icon in front and a key hint that goes away once there is text.
#[allow(clippy::too_many_arguments)]
pub(super) fn field_with(
    ui: &mut Ui,
    id: &str,
    value: &mut String,
    hint: &str,
    p: Palette,
    w: f32,
    password: bool,
    extra: Option<(Icon, &str)>,
) -> egui::Response {
    let (r, _) = ui.allocate_exact_size(vec2(w.max(52.), 39.), Sense::hover());
    surface(ui.painter(), r, p, Surface::Inset);
    let mut inner = r.shrink2(vec2(13., 3.));
    if let Some((ico, keys)) = extra {
        icon(
            ui.painter(),
            Rect::from_center_size(pos2(r.left() + 22., r.center().y), vec2(19., 19.)),
            ico,
            p.soft,
        );
        inner.min.x += 28.;
        if value.is_empty() {
            inner.max.x -= 58.;
            key(
                ui.painter(),
                Rect::from_center_size(pos2(r.right() - 36., r.center().y), vec2(54., 23.)),
                p,
                keys,
                false,
            );
        }
    }
    let response = zone(ui, r, ("field", id), |ui| {
        ui.put(
            inner,
            egui::TextEdit::singleline(value)
                .id(egui::Id::new(id))
                .frame(false)
                .font(font(15., 500))
                .vertical_align(Align::Center)
                .desired_width(inner.width())
                .hint_text(R::new(hint).color(p.soft))
                .password(password),
        )
    });
    // An empty field would have no name for a screen reader.
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label(hint);
        node.add_action(egui::accesskit::Action::SetValue);
    });
    // Voice input and other assistants put the whole text in at once.
    let given = ui.input(|i| {
        i.accesskit_action_requests(response.id, egui::accesskit::Action::SetValue)
            .filter_map(|r| match &r.data {
                Some(egui::accesskit::ActionData::Value(v)) => Some(v.to_string()),
                _ => None,
            })
            .last()
    });
    let mut response = response;
    if let Some(text) = given {
        *value = text;
        response.mark_changed();
        ui.ctx().request_repaint();
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            r,
            13,
            Stroke::new(1.2_f32, p.accent),
            egui::StrokeKind::Inside,
        );
    }
    response
}
// A mark that moves underneath a translucent card on resize or navigation must never
// tint the text/controls above it. Keep only the polygon pieces outside its clipped face.
fn cut_out(points: Vec<Pos2>, r: Rect, out: &mut Vec<Vec<Pos2>>) {
    let bounds = Rect::from_points(&points);
    if !r.intersects(bounds) {
        out.push(points);
        return;
    }
    if r.contains_rect(bounds) {
        return;
    }
    let mut inside = points;
    for (axis, origin) in [
        (vec2(1., 0.), r.left()),
        (vec2(-1., 0.), -r.right()),
        (vec2(0., 1.), r.top()),
        (vec2(0., -1.), -r.bottom()),
    ] {
        let distance = |p: Pos2| p.to_vec2().dot(axis) - origin;
        let outside = clip_polygon(&inside, |p| -distance(p));
        if outside.len() >= 3 {
            out.push(outside);
        }
        inside = clip_polygon(&inside, distance);
        if inside.len() < 3 {
            break;
        }
    }
}
pub(super) fn paw_shape(
    board: Rect,
    at: Pos2,
    size: f32,
    turn: f32,
    color: C,
    covers: &[Rect],
) -> Shape {
    let rotation = egui::emath::Rot2::from_angle(turn.to_radians());
    let edge = if board.shrink(30. + size).contains(at) {
        Vec::new()
    } else {
        outline(board, 30.)
    };
    let mut dots = Vec::with_capacity(5);
    for (x, y, w, h) in [
        (0.5, 0.69, 0.5, 0.42),
        (0.14, 0.42, 0.21, 0.27),
        (0.38, 0.2, 0.22, 0.3),
        (0.63, 0.2, 0.22, 0.3),
        (0.87, 0.42, 0.21, 0.27),
    ] {
        let mut points: Vec<_> = (0..24)
            .map(|i| {
                let t = TAU * i as f32 / 24.;
                at + rotation
                    * (vec2(x - 0.5 + w * 0.5 * t.cos(), y - 0.5 + h * 0.5 * t.sin()) * size)
            })
            .collect();
        for (a, b) in edge.iter().zip(edge.iter().cycle().skip(1)) {
            let delta = *b - *a;
            points = clip_polygon(&points, |pt| {
                delta.x * (pt.y - a.y) - delta.y * (pt.x - a.x)
            });
            if points.len() < 3 {
                break;
            }
        }
        if points.len() < 3 {
            continue;
        }
        let mut pieces = vec![points];
        for &cover in covers.iter().filter(|r| r.expand(size).contains(at)) {
            let mut visible = Vec::new();
            for piece in pieces {
                cut_out(piece, cover, &mut visible);
            }
            pieces = visible;
            if pieces.is_empty() {
                break;
            }
        }
        for piece in pieces {
            dots.push(Shape::convex_polygon(piece, color, Stroke::NONE));
        }
    }
    Shape::Vec(dots)
}
pub(super) fn shine(paint: &Painter, board: Rect, t: f32) {
    let phase = 0.5 - 0.5 * (PI * t).cos();
    let peak = -0.5 + 2. * phase;
    if peak + 0.06 > 0. && peak - 0.08 < 1. {
        paint.add(material(
            board,
            30.,
            20.,
            &[
                (peak - 0.08, C::TRANSPARENT),
                (peak, alpha(C::WHITE, 10)),
                (peak + 0.06, C::TRANSPARENT),
            ],
        ));
    }
}
pub(super) fn artwork(ui: &mut Ui, size: Vec2, p: Palette, index: usize) {
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    let a = ui.painter();
    let t = match index % 3 {
        0 => p.rim,
        1 => mix(p.rim, p.soft, 0.31),
        _ => p.hot,
    };
    a.add(gradient(
        r,
        8.,
        mix(p.card, t, 0.26),
        p.sidebar,
        mix(p.deep, p.card, 0.42),
    ));
    let k = size.x.min(size.y);
    let c = r.center();
    a.circle_filled(c, k * 0.355, p.sidebar);
    for i in [0.34, 0.28, 0.235] {
        a.circle_stroke(c, k * i, Stroke::new(0.8_f32, alpha(t, 120)));
    }
    a.circle_filled(c, k * 0.135, t);
    a.circle_filled(c, k * 0.033, p.card);
}
// Screen-printed cassette, not an album or a waveform: truthful decoration even before import.
pub(super) fn cassette(a: &Painter, r: Rect, p: Palette) {
    let sc = (r.width() / 290.).min(r.height() / 179.);
    if sc <= 0. {
        return;
    }
    let o = r.center() - vec2(290., 179.) * sc / 2.;
    let xy = |x: f32, y: f32| o + vec2(x, y) * sc;
    let rc = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(xy(x, y), vec2(w, h) * sc);
    let line = |a: &Painter, x1, y1, x2, y2, t, c| {
        a.line_segment([xy(x1, y1), xy(x2, y2)], Stroke::new(t * sc, c));
    };
    let ink = mix(p.on, p.bg, 0.6);
    let paper = mix(p.accent, C::WHITE, 0.67);
    a.rect_filled(rc(3., 11., 284., 163.), (14. * sc) as u8, alpha(p.bg, 120));
    a.add(gradient(
        rc(0., 3., 289., 164.),
        14. * sc,
        mix(p.soft, C::WHITE, 0.65),
        p.rim,
        mix(p.rim, ink, 0.52),
    ));
    a.add(gradient(
        rc(2., 5., 285., 160.),
        13. * sc,
        mix(p.card, p.accent, 0.42),
        mix(p.deep, p.soft, 0.18),
        mix(p.card, ink, 0.65),
    ));
    a.add(gradient(
        rc(11., 17., 267., 104.),
        8. * sc,
        paper,
        mix(p.accent, paper, 0.5),
        mix(p.hot, p.accent, 0.66),
    ));
    for i in 0..4 {
        let y = 82. + i as f32 * 5.;
        a.rect_filled(rc(11., y, 267., 2.4), 0, alpha(ink, 95 + (i * 24) as u8));
    }
    a.text(
        xy(21., 24.),
        Align2::LEFT_TOP,
        "SIDE  A",
        font(10. * sc, 700),
        ink,
    );
    a.text(
        xy(268., 24.),
        Align2::RIGHT_TOP,
        "GC   /   01",
        font(10. * sc, 700),
        ink,
    );
    line(a, 21., 40., 268., 40., 0.8, alpha(ink, 135));
    a.rect_filled(
        rc(48., 48., 195., 53.),
        (24. * sc) as u8,
        mix(ink, p.rim, 0.25),
    );
    a.rect_filled(rc(53., 52., 185., 45.), (21. * sc) as u8, ink);
    for (x, n) in [(79., false), (213., true)] {
        let center = xy(x, 74.);
        let rad = 18. * sc;
        a.circle_stroke(center, rad + 1.5 * sc, Stroke::new(2. * sc, p.rim));
        a.circle_filled(center, rad, paper);
        a.circle_filled(center, rad * 0.65, ink);
        for i in 0..6 {
            let theta = (i as f32 + if n { 0.35 } else { 0. }) * TAU / 6.;
            let v = vec2(theta.cos(), theta.sin());
            a.line_segment(
                [center + v * rad * 0.54, center + v * rad * 0.82],
                Stroke::new(3. * sc, paper),
            );
        }
    }
    a.rect_filled(rc(108., 60., 75., 27.), (5. * sc) as u8, p.rim);
    a.rect_filled(rc(111., 64., 69., 19.), (3. * sc) as u8, ink);
    a.circle_filled(xy(126., 77.), 8. * sc, mix(p.soft, p.card, 0.4));
    a.circle_filled(xy(169., 77.), 6. * sc, mix(p.soft, p.card, 0.35));
    line(a, 125., 70., 171., 71., 1.4, p.soft);
    for x in [8., 281.] {
        for y in [11., 154.] {
            a.circle_filled(xy(x, y), 2.5 * sc, p.soft);
            line(a, x - 1.4, y + 0.6, x + 1.4, y - 0.6, 0.8, ink);
        }
    }
    a.add(Shape::convex_polygon(
        vec![xy(45., 163.), xy(57., 133.), xy(233., 133.), xy(245., 163.)],
        mix(ink, p.rim, 0.36),
        Stroke::new(1. * sc, p.rim),
    ));
    for x in [72., 217.] {
        a.circle_filled(xy(x, 150.), 5.1 * sc, ink);
        a.circle_stroke(xy(x, 150.), 5.6 * sc, Stroke::new(sc, p.soft));
    }
    a.text(
        xy(145., 145.),
        Align2::CENTER_CENTER,
        "G H O U L   A U D I O",
        font(7.8 * sc, 700),
        mix(p.soft, C::WHITE, 0.25),
    );
}
pub(super) fn wallpaper(a: &Painter, r: Rect, p: Palette) {
    a.add(gradient(
        r,
        0.,
        mix(p.bg, p.card, 0.42),
        p.bg,
        mix(p.bg, p.deep, 0.48),
    ));
    let pts = |i: usize, w: f32| {
        let x = (i as f32) * w / 24.;
        let y = (i as f32 * 0.97).sin() * 0.26
            + (i as f32 * 1.89).cos() * 0.16
            + (i as f32 * 0.33).sin() * 0.3;
        pos2(r.left() + x, r.bottom() - 45. - y * 23.)
    };
    for n in 0..4 {
        let v: Vec<_> = (0..=24)
            .map(|i| pts(i, r.width()) + vec2(0., n as f32 * 6.))
            .collect();
        a.add(Shape::line(v, Stroke::new(1_f32, alpha(p.rim, 31 - n * 4))));
    }
}

/// Deterministic icon geometry avoids relying on an arrow font/glyph supplied by Windows.
pub(super) fn queue_action(
    ui: &mut Ui,
    p: Palette,
    index: usize,
    op: &str,
    enabled: bool,
    name: &str,
) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(33., 32.), Sense::hover());
    let resp = ui.interact(
        r,
        egui::Id::new(("queue-action", index, op)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, name));
    let feedback = motion::alive(&resp, enabled, None);
    feedback.paint(ui.painter(), r, || {
        if enabled {
            pill_face(ui.painter(), r, 16., p, false, feedback.light);
        } else {
            ui.painter().rect_filled(r, 16, alpha(p.card, 115));
        }
        if resp.has_focus() {
            focus_ring(ui.painter(), r, p);
        }
        let c = if enabled {
            p.text
        } else {
            mix(p.card, p.rim, 0.65)
        };
        let a = ui.painter();
        let cen = r.center();
        let st = Stroke::new(1.7_f32, c);
        if op == "remove" {
            a.line_segment([cen + vec2(-3.5, -3.5), cen + vec2(3.5, 3.5)], st);
            a.line_segment([cen + vec2(-3.5, 3.5), cen + vec2(3.5, -3.5)], st);
        } else {
            let direction = if op == "up" { -1. } else { 1. };
            a.add(Shape::line(
                vec![
                    cen + vec2(-4.5, -2. * direction),
                    cen + vec2(0., 2.5 * direction),
                    cen + vec2(4.5, -2. * direction),
                ],
                st,
            ));
        }
    });
    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };
    resp.on_hover_text(name);
    feedback.clicked
}
