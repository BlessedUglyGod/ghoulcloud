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
    // Fancy letters in artist names. Rarer ones come when they are needed, see letters.rs.
    if let Ok(symbols) = std::fs::read("C:/Windows/Fonts/seguisym.ttf") {
        d.font_data.insert(
            "windows-symbols".into(),
            egui::FontData::from_static(Box::leak(symbols.into_boxed_slice())).into(),
        );
        for family in d.families.values_mut() {
            family.push("windows-symbols".into());
        }
    }
    ctx.set_fonts(d);
}
// Clip the convex rounded outline at each light stop. Every triangle stays within one
// linear color ramp, even on wide cards where a center fan would smear the middle stop.
/// Always 44 points, so that rings of two outlines fit together, however thin the shape is.
fn outline(r: Rect, radius: f32) -> Vec<Pos2> {
    let rad = radius.min(r.width().min(r.height()) * 0.5).max(0.);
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
    // Half a point inwards: the other half is a ring that fades out, so round edges are smooth.
    let soft = radius >= 1.;
    let inset = if soft { 0.5 } else { 0. };
    let edge = outline(r.shrink(inset), radius - inset);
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
    if soft {
        let tint = |p: Pos2| {
            let t = at(p);
            let pair = stops.windows(2).find(|s| t <= s[1].0);
            let [(lo, a), (hi, b)] = pair.map_or([stops[stops.len() - 1]; 2], |s| [s[0], s[1]]);
            blend(a, b, (t - lo) / (hi - lo).max(0.001))
        };
        let base = mesh.vertices.len() as u32;
        let n = edge.len() as u32;
        for (i, o) in edge.iter().zip(outline(r.expand(0.5), radius + 0.5)) {
            mesh.colored_vertex(*i, tint(*i));
            mesh.colored_vertex(o, C::TRANSPARENT);
        }
        for i in 0..n {
            let (a, b) = (base + i * 2, base + (i + 1) % n * 2);
            mesh.add_triangle(a, b, a + 1);
            mesh.add_triangle(a + 1, b, b + 1);
        }
    }
    Shape::mesh(mesh)
}
fn gradient(r: Rect, radius: f32, a: C, b: C, c: C) -> Shape {
    material(r, radius, 75., &[(0., a), (0.46, b), (1., c)])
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
    Card,
    /// Floats above the rest: the player and messages.
    Slab,
    /// A hollow to type into.
    Inset,
}
/// The plain way, without the graphics card.
fn surface_shapes(r: Rect, p: Palette, s: Surface) -> Vec<Shape> {
    let (rad, body, (blur, y, dark)) = match s {
        Surface::Card => (24., 190, (22, 8, 60)),
        Surface::Slab => (28., 250, (30, 10, 110)),
        Surface::Inset => {
            let deep = mix(p.sidebar, p.bg, 0.4);
            let fill = Shape::rect_filled(r, r.height().min(42.) * 0.5, alpha(deep, 205));
            return vec![fill];
        }
    };
    let stops = [
        (0., alpha(mix(p.card, p.soft, 0.13), body)),
        (0.4, alpha(p.card, body)),
        (1., alpha(mix(p.card, p.deep, 0.6), body)),
    ];
    vec![
        shadow(r, rad, alpha(mix(p.bg, C::BLACK, 0.5), dark), blur, y, 0),
        material(r, rad, 80., &stops),
    ]
}
/// One piece of glass. Lengths are in points.
#[derive(Clone, Copy)]
pub(super) struct Glass {
    pub rect: Rect,
    pub radius: f32,
    /// The color of the glass itself, and how much of it there is.
    pub tint: C,
    /// Its other end, and which way: 90 is down, less is along the piece.
    pub tint_to: C,
    pub tilt: f32,
    pub dye: f32,
    /// How blurred things look through it: 0 clear, 1 soft, 2 frosted.
    pub frost: f32,
    /// The round edge: how wide it is and how far it bends the picture.
    pub bezel: f32,
    pub bend: f32,
    /// Reflections and their color.
    pub shine: f32,
    pub light: C,
    /// Shadow: how dark, how soft, how far below.
    pub shadow: [f32; 3],
    /// Light under the pointer.
    pub hand: f32,
    pub opacity: f32,
    /// Shows everything painted so far, not only the wallpaper: for pieces that float above others.
    pub above: bool,
    /// Another drop that this one is still joined to.
    pub twin: Option<Rect>,
}
/// Is this a light desk with dark words?
fn day(p: Palette) -> bool {
    let light = |c: C| c.r() as u32 + c.g() as u32 + c.b() as u32;
    light(p.bg) > light(p.text)
}
pub(super) fn piece(r: Rect, p: Palette, s: Surface) -> Glass {
    let day = day(p);
    let light = if day {
        C::WHITE
    } else {
        mix(p.soft, p.text, 0.6)
    };
    let dark = |n: f32| if day { n * 0.4 } else { n };
    let card = Glass {
        rect: r,
        radius: 26.,
        tint: p.card,
        tint_to: p.card,
        tilt: 90.,
        dye: 0.40,
        frost: 1.5,
        bezel: 22.,
        bend: 30.,
        shine: 1.,
        light,
        shadow: [dark(0.30), 22., 8.],
        hand: 0.05,
        opacity: 1.,
        above: false,
        twin: None,
    };
    match s {
        Surface::Card => card,
        Surface::Slab => Glass {
            radius: 32.,
            tint: mix(p.bg, p.card, 0.7),
            tint_to: mix(p.bg, p.card, 0.7),
            dye: 0.46,
            frost: 1.3,
            bezel: 28.,
            bend: 40.,
            shadow: [dark(0.46), 26., 10.],
            above: true,
            ..card
        },
        Surface::Inset => Glass {
            radius: r.height().min(42.) * 0.5,
            tint: p.bg,
            tint_to: p.bg,
            dye: 0.42,
            frost: 1.,
            bezel: 14.,
            bend: 16.,
            shine: 0.7,
            shadow: [0., 1., 0.],
            ..card
        },
    }
}
fn surface_shape(ctx: &egui::Context, r: Rect, p: Palette, s: Surface) -> Shape {
    if lens::ready() {
        lens::glass(ctx, piece(r, p, s))
    } else {
        Shape::Vec(surface_shapes(r, p, s))
    }
}
pub(super) fn surface(paint: &Painter, r: Rect, p: Palette, s: Surface) {
    paint.add(surface_shape(paint.ctx(), r, p, s));
}
/// What lies under a line of a list: nothing, until it is pointed at or plays.
pub(super) fn line_face(r: Rect, p: Palette, on: bool, opacity: f32) -> Glass {
    let day = day(p);
    let tint = if day { C::WHITE } else { p.soft };
    let dye = if on { 0.17 } else { 0.10 };
    Glass {
        radius: 20.,
        tint,
        tint_to: tint,
        dye: if day { dye * 4. } else { dye },
        frost: 0.6,
        bezel: 18.,
        bend: 26.,
        shine: 1.1,
        shadow: [if day { 0.14 } else { 0.30 }, 14., 6.],
        hand: 0.09,
        opacity,
        ..piece(r, p, Surface::Card)
    }
}
/// What lies under a line of a list: nothing, until it is pointed at or plays.
pub(super) fn row_face(paint: &Painter, r: Rect, p: Palette, light: f32, on: bool) {
    let ctx = paint.ctx();
    if !lens::ready() {
        let glass = if on { 34. } else { 0. } + light * 22.;
        paint.rect_filled(r, 16, alpha(p.soft, glass as u8));
        return;
    }
    let hand = ctx.pointer_hover_pos();
    if light > 0.01 && hand.is_some_and(|h| r.contains(h)) {
        // One piece of glass flows from line to line, below all of them.
        motion::point_at(ctx, r);
    } else if light > 0.99 && !on {
        paint.add(lens::glass(ctx, line_face(r, p, false, light)));
    }
    if on {
        paint.add(lens::glass(ctx, line_face(r, p, true, 1.)));
    }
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
    let glass = surface_shape(ui.ctx(), resp.rect, p, Surface::Card);
    ui.painter().set(idx, glass);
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
pub(super) fn fit(paint: &Painter, r: Rect, txt: &str, s: f32, w: u16, color: C, align: Align2) {
    let txt = readable(paint.ctx(), txt).into_owned();
    let mut job = egui::text::LayoutJob::simple_singleline(txt, font(s, w), color);
    job.wrap.max_width = r.width().max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let g = paint.layout_job(job);
    let rect = align.align_size_within_rect(g.size(), r);
    paint.with_clip_rect(r).galley(rect.min, g, color);
}
pub(super) fn label(ui: &mut Ui, s: impl Into<String>, size: f32, color: C) {
    let w = if size >= 18. {
        700
    } else if size <= 12. {
        600
    } else {
        500
    };
    let s: String = s.into();
    let s = readable(ui.ctx(), &s);
    ui.label(R::new(s).font(font(size, w)).color(color));
}
pub(super) fn key(paint: &Painter, r: Rect, p: Palette, txt: &str, active: bool) {
    let radius = (r.height() * 0.36).floor();
    let ink = if active { p.on } else { p.soft };
    paint.rect_filled(r, radius, alpha(ink, 28));
    fit(
        paint,
        r,
        txt,
        (r.height() * 0.56).floor(),
        600,
        ink,
        Align2::CENTER_CENTER,
    );
}
pub(super) fn halo(paint: &Painter, r: Rect, rad: f32, p: Palette, t: f32) {
    if t > 0.001 {
        paint.add(shadow(r, rad, alpha(p.glow, (166. * t) as u8), 12, 0, 3));
    }
}
/// The chosen entry of a menu on its way: a clear drop over the words, still joined to the place
/// it leaves.
pub(super) fn drop_face(paint: &Painter, r: Rect, tail: Option<Rect>, p: Palette, seen: f32) {
    if !lens::ready() || seen < 0.01 {
        return;
    }
    let h = r.height();
    let drop = Glass {
        radius: h * 0.5,
        tint: p.accent,
        tint_to: p.hot,
        tilt: p.tilt,
        dye: 0.10,
        frost: 0.,
        bezel: h * 0.5,
        bend: h * 0.62,
        shine: 2.2,
        light: C::WHITE,
        shadow: [0.34, 14., 6.],
        hand: 0.10,
        opacity: seen,
        above: true,
        twin: tail,
        ..piece(r, p, Surface::Card)
    };
    paint.add(lens::glass(paint.ctx(), drop));
}
pub(super) fn pill_face(paint: &Painter, r: Rect, rad: f32, p: Palette, active: bool, light: f32) {
    pill_seen(paint, r, rad, p, active, light, 1.);
}
pub(super) fn pill_seen(
    paint: &Painter,
    r: Rect,
    rad: f32,
    p: Palette,
    active: bool,
    light: f32,
    opacity: f32,
) {
    if lens::ready() {
        let h = r.height().min(r.width());
        let clear = if day(p) {
            C::WHITE
        } else {
            mix(p.card, p.soft, 0.4)
        };
        paint.add(lens::glass(
            paint.ctx(),
            Glass {
                radius: rad,
                tint: if active { p.accent } else { clear },
                tint_to: if active { p.hot } else { clear },
                tilt: p.tilt,
                dye: if active { 0.88 } else { 0.26 + 0.12 * light },
                frost: 0.9,
                bezel: h * 0.42,
                bend: h * 0.55,
                shine: if active { 1.4 } else { 1.2 + 0.5 * light },
                light: if active || day(p) {
                    C::WHITE
                } else {
                    mix(p.soft, p.text, 0.6)
                },
                shadow: [if day(p) { 0.14 } else { 0.26 }, 9., 3.],
                hand: 0.12,
                opacity,
                ..piece(r, p, Surface::Card)
            },
        ));
        return;
    }
    if active {
        paint.add(shadow(r, rad, alpha(p.glow, 54), 14, 4, 0));
    }
    halo(paint, r, rad, p, light);
    let stops = if active {
        [
            (0., mix(p.accent, C::WHITE, 0.16)),
            (0.3, p.accent),
            (1., p.hot),
        ]
    } else {
        [
            (0., alpha(mix(p.card, p.soft, 0.36), 190)),
            (0.4, alpha(mix(p.card, p.soft, 0.22), 180)),
            (1., alpha(mix(p.card, p.soft, 0.15), 180)),
        ]
    };
    paint.add(material(r, rad, if active { p.tilt } else { 90. }, &stops));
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
/// Menus, tooltips and pickers lie on glass too. It goes under them before they are drawn, at the
/// place they had a moment ago.
pub(super) fn under_popups(ctx: &egui::Context, p: Palette) {
    let open: Vec<_> = ctx.memory(|m| {
        let all = m.areas().visible_layer_ids().into_iter();
        all.filter(|l| matches!(l.order, egui::Order::Foreground | egui::Order::Tooltip))
            .filter_map(|l| Some((l, m.area_rect(l.id)?)))
            .collect()
    });
    for (layer, r) in open {
        let glass = Glass {
            radius: 18.,
            bezel: 18.,
            bend: 26.,
            ..piece(r, p, Surface::Slab)
        };
        ctx.layer_painter(layer).add(lens::glass(ctx, glass));
    }
}
pub(super) fn focus_ring(paint: &Painter, r: Rect, p: Palette) {
    paint.rect_stroke(
        r.expand(1.5),
        (r.height() * 0.5).min(20.) + 1.5,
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
    lit: f32,
) -> (bool, egui::Response) {
    let resp = interact(ui, r, ("rail", id), text);
    let hotkey = [
        egui::Key::Num1,
        egui::Key::Num2,
        egui::Key::Num3,
        egui::Key::Num4,
        egui::Key::Num5,
        egui::Key::Num6,
        egui::Key::Num7,
        egui::Key::Num8,
    ][place.min(7)];
    let feedback = motion::alive(&resp, true, Some(hotkey));
    feedback.paint(ui.painter(), r, || {
        hover_face(ui.painter(), r, 19., p, feedback.light * (1. - lit));
        if resp.has_focus() {
            focus_ring(ui.painter(), r, p);
        }
        let ink = mix(p.text, p.on, lit);
        rail_words(ui, r, text, ico, ink, 34.);
        key(
            ui.painter(),
            Rect::from_center_size(pos2(r.right() - 19., r.center().y), vec2(21., 21.)),
            p,
            &(place + 1).to_string(),
            lit > 0.5,
        );
    });
    (feedback.clicked, resp)
}
/// Under an entry of a menu that is pointed at.
fn hover_face(paint: &Painter, r: Rect, rad: f32, p: Palette, light: f32) {
    if light < 0.01 {
        return;
    }
    if lens::ready() {
        let glass = Glass {
            radius: rad,
            shadow: [0.18, 8., 3.],
            ..line_face(r, p, false, light)
        };
        paint.add(lens::glass(paint.ctx(), glass));
    } else {
        halo(paint, r, rad, p, light);
        paint.rect_filled(r, rad, alpha(p.soft, (light * 24.) as u8));
    }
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
    pill_face(ui.painter(), r, 19., p, held, if lit { 0.6 } else { 0. });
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
        pill_face(ui.painter(), r, 17., p, true, 0.);
    } else {
        hover_face(ui.painter(), r, 17., p, feedback.light);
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
            (p.hot, p.accent)
        } else {
            (mix(p.card, p.bg, 0.6), mix(p.card, p.bg, 0.4))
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
        ui.painter()
            .rect_filled(knob, 9, if on { p.on } else { p.soft });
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
        ui.painter()
            .rect_filled(r, r.height() * 0.5, alpha(p.accent, 24));
    }
    response
}
/// Letters or a picture instead of the paw, for a window without the graphics card.
static MARK: std::sync::Mutex<Option<(egui::TextureHandle, bool)>> = std::sync::Mutex::new(None);
pub(super) fn plain_mark(ctx: &egui::Context, shape: Option<&ghoulcloud::mark::Shape>) {
    let made = shape.filter(|_| !lens::ready()).map(|s| {
        let edge = ghoulcloud::mark::SPAN / ghoulcloud::mark::SIDE as f32;
        let point = |[r, g, b, d]: &[f32; 4]| {
            let there = (0.5 - d / edge).clamp(0., 1.);
            let c = if s.colored { [*r, *g, *b] } else { [1.; 3] };
            let [r, g, b, a] = [c[0], c[1], c[2], there].map(|v| (v * 255.) as u8);
            C::from_rgba_unmultiplied(r, g, b, a)
        };
        let image = egui::ColorImage {
            size: [ghoulcloud::mark::SIDE; 2],
            pixels: s.points.iter().map(point).collect(),
        };
        (
            ctx.load_texture("mark", image, Default::default()),
            s.colored,
        )
    });
    if let Ok(mut m) = MARK.lock() {
        *m = made;
    }
}
/// A print without the graphics card: four toes and a pad.
pub(super) fn paw_shape(at: Pos2, size: f32, turn: f32, color: C) -> Shape {
    let rotation = egui::emath::Rot2::from_angle(turn.to_radians());
    if let Some((t, colored)) = MARK.lock().ok().and_then(|m| m.clone()) {
        let mut mesh = egui::Mesh::with_texture(t.id());
        let r = Rect::from_center_size(at, Vec2::splat(size * ghoulcloud::mark::SPAN));
        let whole = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        let tint = if colored {
            C::WHITE.gamma_multiply((color.a() as f32 / 255. * 3.).min(1.))
        } else {
            color
        };
        mesh.add_rect_with_uv(r, whole, tint);
        mesh.rotate(rotation, at);
        return Shape::mesh(mesh);
    }
    let dots = [
        (0.5, 0.69, 0.5, 0.42),
        (0.14, 0.42, 0.21, 0.27),
        (0.38, 0.2, 0.22, 0.3),
        (0.63, 0.2, 0.22, 0.3),
        (0.87, 0.42, 0.21, 0.27),
    ];
    let dot = |(x, y, w, h): (f32, f32, f32, f32)| {
        let edge = (0..24).map(|i| {
            let t = TAU * i as f32 / 24.;
            at + rotation * (vec2(x - 0.5 + w * 0.5 * t.cos(), y - 0.5 + h * 0.5 * t.sin()) * size)
        });
        Shape::convex_polygon(edge.collect(), color, Stroke::NONE)
    };
    Shape::Vec(dots.map(dot).to_vec())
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
/// The handle of a line. Pointed at, it turns into a clear drop and the line shows through it.
pub(super) fn knob(paint: &Painter, at: Pos2, p: Palette, open: f32) {
    if !lens::ready() {
        paint.circle_filled(at, 5. + 2. * open, p.accent);
        return;
    }
    let size = vec2(17. + 13. * open, 12. + 8. * open);
    let r = Rect::from_center_size(at, size);
    let glass = Glass {
        radius: size.y * 0.5,
        tint: p.accent,
        tint_to: p.accent,
        dye: 0.92 - 0.82 * open,
        frost: 0.,
        bezel: size.y * 0.5,
        bend: size.y * 0.75,
        shine: 1.5,
        light: C::WHITE,
        shadow: [0.34, 6., 2.],
        hand: 0.,
        above: true,
        ..piece(r, p, Surface::Card)
    };
    paint.add(lens::glass(paint.ctx(), glass));
}
/// How round a cover is, by its size.
pub(super) fn cover_round(size: Vec2) -> f32 {
    (size.x.min(size.y) * 0.24).min(20.)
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
        cover_round(size),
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
/// A cover for what has none: its own two colors, a vinyl's rings and the first letter. The same
/// name always gets the same one.
pub(super) fn made_cover(paint: &Painter, r: Rect, name: &str, p: Palette) {
    let mut n = 0xCBF2_9CE4_8422_2325u64;
    for b in name.bytes() {
        n = (n ^ b as u64).wrapping_mul(0x100_0000_01B3);
    }
    let hue = |k: f32| egui::ecolor::Hsva::new(k.rem_euclid(1.), 0.5, 0.62, 1.).into();
    let one: C = hue((n % 360) as f32 / 360.);
    let two: C = hue((n % 360) as f32 / 360. + 0.09 + (n >> 20 & 7) as f32 * 0.012);
    let (a, b) = (mix(one, p.card, 0.28), mix(two, p.bg, 0.55));
    let round = cover_round(r.size());
    paint.add(material(r, round, 60., &[(0., a), (1., b)]));
    let clip = paint.with_clip_rect(r.shrink(1.));
    let at = r.min + r.size() * vec2(0.86, 0.9);
    for i in 1..6 {
        let far = r.width() * (0.16 + 0.15 * i as f32);
        clip.circle_stroke(at, far, Stroke::new(r.width() * 0.012, alpha(C::WHITE, 20)));
    }
    let first: String = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();
    let ink = alpha(C::WHITE, 225);
    fit(
        paint,
        r,
        &first,
        r.height() * 0.46,
        700,
        ink,
        Align2::CENTER_CENTER,
    );
}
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
/// A soft light far behind the glass.
fn lamp(a: &Painter, at: Pos2, radius: f32, c: C) {
    const RINGS: u32 = 10;
    const PARTS: u32 = 48;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(at, c);
    for i in 1..=RINGS {
        let t = i as f32 / RINGS as f32;
        let c = c.gamma_multiply((1. - t * t).powi(2));
        for j in 0..PARTS {
            let v = TAU * j as f32 / PARTS as f32;
            mesh.colored_vertex(at + vec2(v.cos(), v.sin()) * radius * t, c);
        }
    }
    for j in 0..PARTS {
        let k = (j + 1) % PARTS;
        mesh.add_triangle(0, 1 + j, 1 + k);
        for i in 0..RINGS - 1 {
            let (x, y) = (1 + i * PARTS, 1 + (i + 1) * PARTS);
            mesh.add_triangle(x + j, y + j, y + k);
            mesh.add_triangle(x + j, y + k, x + k);
        }
    }
    a.add(Shape::mesh(mesh));
}
pub(super) fn wallpaper(a: &Painter, r: Rect, p: Palette) {
    if lens::ready() {
        a.add(lens::wallpaper(r, p));
        return;
    }
    a.rect_filled(r, 0, p.bg);
    let size = r.width().max(r.height());
    for (x, y, k, n) in [
        (0.08, -0.05, 0.62, 62),
        (0.95, 0.9, 0.55, 48),
        (0.62, 0.3, 0.35, 20),
    ] {
        lamp(a, r.min + r.size() * vec2(x, y), size * k, alpha(p.rim, n));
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
