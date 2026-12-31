//! Liquid glass, drawn by the graphics card. What has been painted so far is copied, blurred and
//! bent by the round edge of every piece, so whatever lies behind can be seen through it.
//! Without OpenGL 3 nothing here is used and the plain painter in glass.rs does the work.
use super::*;
use eframe::{
    egui_glow::CallbackFn,
    glow::{self, HasContext as _},
};
use egui::{epaint::PaintCallbackInfo, PaintCallback, Shape};
use std::sync::Mutex;

struct Program {
    id: glow::Program,
    places: HashMap<String, glow::UniformLocation>,
}
impl Program {
    fn new(gl: &glow::Context, vertex: &str, fragment: &str) -> Result<Self, String> {
        unsafe {
            let id = gl.create_program()?;
            let mut parts = vec![];
            for (kind, text) in [
                (glow::VERTEX_SHADER, vertex),
                (glow::FRAGMENT_SHADER, fragment),
            ] {
                let s = gl.create_shader(kind)?;
                gl.shader_source(s, &format!("#version 140\n{text}"));
                gl.compile_shader(s);
                if !gl.get_shader_compile_status(s) {
                    return Err(gl.get_shader_info_log(s));
                }
                gl.attach_shader(id, s);
                parts.push(s);
            }
            gl.link_program(id);
            for s in parts {
                gl.detach_shader(id, s);
                gl.delete_shader(s);
            }
            if !gl.get_program_link_status(id) {
                return Err(gl.get_program_info_log(id));
            }
            let mut places = HashMap::new();
            for i in 0..gl.get_active_uniforms(id) {
                if let Some(u) = gl.get_active_uniform(id, i) {
                    if let Some(at) = gl.get_uniform_location(id, &u.name) {
                        places.insert(u.name, at);
                    }
                }
            }
            Ok(Self { id, places })
        }
    }
    fn set(&self, gl: &glow::Context, name: &str, v: &[f32]) {
        let at = self.places.get(name);
        unsafe {
            match *v {
                [x] => gl.uniform_1_f32(at, x),
                [x, y] => gl.uniform_2_f32(at, x, y),
                [x, y, z] => gl.uniform_3_f32(at, x, y, z),
                [x, y, z, w] => gl.uniform_4_f32(at, x, y, z, w),
                _ => {}
            }
        }
    }
    fn textures(&self, gl: &glow::Context, all: &[(&str, &Sheet)]) {
        for (i, (name, sheet)) in all.iter().enumerate() {
            unsafe {
                gl.active_texture(glow::TEXTURE0 + i as u32);
                gl.bind_texture(glow::TEXTURE_2D, Some(sheet.texture));
                gl.uniform_1_i32(self.places.get(*name), i as i32);
            }
        }
    }
}
/// A texture that can be drawn into.
struct Sheet {
    texture: glow::Texture,
    frame: glow::Framebuffer,
    size: [i32; 2],
}
impl Sheet {
    /// `kind` is how the card keeps a point. Blurred and dark, eight bits a color would show as
    /// stripes, so everything but the plain copy has finer steps.
    fn new(gl: &glow::Context, size: [i32; 2], kind: u32) -> Result<Self, String> {
        unsafe {
            let texture = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            for (name, v) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, v as i32);
            }
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                kind as i32,
                size[0],
                size[1],
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            let frame = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(frame));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );
            let whole = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            if whole != glow::FRAMEBUFFER_COMPLETE {
                return Err(format!("framebuffer {whole:x}"));
            }
            Ok(Self {
                texture,
                frame,
                size,
            })
        }
    }
    fn free(&self, gl: &glow::Context) {
        unsafe {
            gl.delete_framebuffer(self.frame);
            gl.delete_texture(self.texture);
        }
    }
}
const FINE: u32 = glow::R11F_G11F_B10F;
/// The picture behind the glass, from sharp to frosted, for one size of the window.
struct Scene {
    size: [i32; 2],
    sharp: Sheet,
    half: Sheet,
    quarter: Sheet,
    eighth: Sheet,
    soft: Sheet,
    deep: Sheet,
    waves: Sheet,
}
impl Scene {
    fn new(gl: &glow::Context, size: [i32; 2]) -> Result<Self, String> {
        let part = |n: i32| [(size[0] / n).max(1), (size[1] / n).max(1)];
        Ok(Self {
            size,
            sharp: Sheet::new(gl, size, glow::RGBA8)?,
            half: Sheet::new(gl, part(2), FINE)?,
            quarter: Sheet::new(gl, part(4), FINE)?,
            eighth: Sheet::new(gl, part(8), FINE)?,
            soft: Sheet::new(gl, part(2), FINE)?,
            deep: Sheet::new(gl, part(4), FINE)?,
            waves: Sheet::new(gl, part(2), glow::RG16F)?,
        })
    }
    fn free(&self, gl: &glow::Context) {
        for s in [
            &self.sharp,
            &self.half,
            &self.quarter,
            &self.eighth,
            &self.soft,
            &self.deep,
            &self.waves,
        ] {
            s.free(gl);
        }
    }
}
struct Workshop {
    glass: Program,
    paw: Program,
    fade: Program,
    wall: Program,
    waves: Program,
    down: Program,
    up: Program,
    empty: glow::VertexArray,
    /// Instead of the paw, and which kind of it (see paw.frag).
    mark: Option<(glow::Texture, f32)>,
    scene: Option<Scene>,
}
static WORKSHOP: Mutex<Option<Workshop>> = Mutex::new(None);
static READY: AtomicBool = AtomicBool::new(false);
/// What is drawn instead of the paw, and whether the card has it already.
static MARK: Mutex<(Option<ghoulcloud::mark::Shape>, bool)> = Mutex::new((None, true));
pub(super) fn mark(shape: Option<ghoulcloud::mark::Shape>) {
    if let Ok(mut m) = MARK.lock() {
        *m = (shape, false);
    }
}

macro_rules! shader {
    ($name:literal) => {
        text($name, include_str!(concat!("shaders/", $name)))
    };
}
#[cfg(not(feature = "puppet"))]
fn text(_name: &str, inside: &str) -> String {
    inside.to_owned()
}
/// While the look is being worked on, the files are read again without a new build.
#[cfg(feature = "puppet")]
fn text(name: &str, inside: &str) -> String {
    let dir = std::env::var("GHOULCLOUD_PUPPET_SHADERS").unwrap_or_default();
    std::fs::read_to_string(std::path::Path::new(&dir).join(name)).unwrap_or(inside.to_owned())
}
impl Workshop {
    fn new(gl: &glow::Context) -> Result<Self, String> {
        let v = gl.version();
        if v.is_embedded || (v.major, v.minor) < (3, 1) {
            return Err(format!("OpenGL {}.{}", v.major, v.minor));
        }
        let vertex = shader!("quad.vert");
        let common = shader!("common.glsl");
        let make = |body: String| Program::new(gl, &vertex, &format!("{common}\n{body}"));
        Ok(Self {
            glass: make(shader!("glass.frag"))?,
            paw: make(shader!("paw.frag"))?,
            fade: make(shader!("fade.frag"))?,
            wall: make(shader!("wall.frag"))?,
            waves: make(shader!("waves.frag"))?,
            down: make(shader!("down.frag"))?,
            up: make(shader!("up.frag"))?,
            empty: unsafe { gl.create_vertex_array()? },
            mark: None,
            scene: None,
        })
    }
    /// Draws the rectangle (pixels from the left top) with the program that is in use.
    fn quad(&self, gl: &glow::Context, p: &Program, screen: [f32; 2], r: [f32; 4]) {
        p.set(gl, "u_screen", &screen);
        p.set(gl, "u_quad", &r);
        unsafe {
            gl.viewport(0, 0, screen[0] as i32, screen[1] as i32);
            gl.bind_vertex_array(Some(self.empty));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
        }
    }
    /// One step of the blur: `from` into `to`, only inside the region (0 to 1, from the left top).
    fn pass(&self, gl: &glow::Context, p: &Program, from: &Sheet, to: &Sheet, area: [f32; 4]) {
        let [w, h] = to.size.map(|v| v as f32);
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(to.frame));
            gl.use_program(Some(p.id));
        }
        p.textures(gl, &[("u_from", from)]);
        p.set(
            gl,
            "u_step",
            &[0.5 / from.size[0] as f32, 0.5 / from.size[1] as f32],
        );
        let [x0, y0, x1, y1] = area;
        let r = [
            (x0 * w).floor(),
            (y0 * h).floor(),
            (x1 * w).ceil(),
            (y1 * h).ceil(),
        ];
        self.quad(gl, p, [w, h], r);
    }
    /// Takes over another mark.
    fn learn(&mut self, gl: &glow::Context) {
        let Ok(mut m) = MARK.lock() else { return };
        if std::mem::replace(&mut m.1, true) {
            return;
        }
        if let Some((old, _)) = self.mark.take() {
            unsafe { gl.delete_texture(old) };
        }
        let Some(shape) = m.0.take() else { return };
        let n = ghoulcloud::mark::SIDE as i32;
        let bytes: Vec<u8> = shape
            .points
            .iter()
            .flatten()
            .flat_map(|v| v.to_ne_bytes())
            .collect();
        unsafe {
            let Ok(texture) = gl.create_texture() else {
                return;
            };
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            for (name, v) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, v as i32);
            }
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA16F as i32,
                n,
                n,
                0,
                glow::RGBA,
                glow::FLOAT,
                glow::PixelUnpackData::Slice(Some(&bytes)),
            );
            self.mark = Some((texture, if shape.colored { 2. } else { 1. }));
        }
    }
    /// The windows of the program differ in size once in a while.
    fn fit(&mut self, gl: &glow::Context, size: [i32; 2]) -> bool {
        if self.scene.as_ref().is_some_and(|s| s.size == size) {
            return true;
        }
        // A minimized window has no size at all.
        if size[0] < 1 || size[1] < 1 {
            return false;
        }
        if let Some(old) = self.scene.take() {
            old.free(gl);
        }
        let Ok(scene) = Scene::new(gl, size) else {
            READY.store(false, Ordering::Relaxed);
            return false;
        };
        let [w, h] = scene.waves.size.map(|v| v as f32);
        unsafe {
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(scene.waves.frame));
            gl.use_program(Some(self.waves.id));
            self.quad(gl, &self.waves, [w, h], [0., 0., w, h]);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.enable(glow::BLEND);
            gl.enable(glow::SCISSOR_TEST);
        }
        self.scene = Some(scene);
        true
    }
    /// Copies what is on the screen inside `r` (pixels from the left top), and blurs the copy.
    fn grab(&self, gl: &glow::Context, r: [f32; 4], blur: bool) {
        let Some(s) = &self.scene else { return };
        let [w, h] = s.size;
        let x0 = (r[0].floor() as i32).clamp(0, w);
        let y0 = (r[1].floor() as i32).clamp(0, h);
        let x1 = (r[2].ceil() as i32).clamp(x0, w);
        let y1 = (r[3].ceil() as i32).clamp(y0, h);
        if x1 == x0 || y1 == y0 {
            return;
        }
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(s.sharp.texture));
            gl.copy_tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                x0,
                h - y1,
                x0,
                h - y1,
                x1 - x0,
                y1 - y0,
            );
            if !blur {
                return;
            }
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
        }
        let area = [
            x0 as f32 / w as f32,
            y0 as f32 / h as f32,
            x1 as f32 / w as f32,
            y1 as f32 / h as f32,
        ];
        self.pass(gl, &self.down, &s.sharp, &s.half, area);
        self.pass(gl, &self.down, &s.half, &s.quarter, area);
        self.pass(gl, &self.down, &s.quarter, &s.eighth, area);
        self.pass(gl, &self.up, &s.eighth, &s.deep, area);
        self.pass(gl, &self.up, &s.quarter, &s.soft, area);
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.enable(glow::BLEND);
            gl.enable(glow::SCISSOR_TEST);
        }
    }
}
/// Makes the programs. The window falls back to the plain painter when the card cannot do it.
pub(super) fn start(gl: &glow::Context) {
    let made = Workshop::new(gl);
    READY.store(made.is_ok(), Ordering::Relaxed);
    #[cfg(feature = "puppet")]
    if let Err(e) = &made {
        puppet::report(e);
    }
    if let Ok(mut w) = WORKSHOP.lock() {
        *w = made.ok();
    }
}
pub(super) fn ready() -> bool {
    READY.load(Ordering::Relaxed)
}
fn rgb(c: C) -> [f32; 3] {
    [c.r(), c.g(), c.b()].map(|v| v as f32 / 255.)
}
/// Runs `draw` while the picture is painted, with the scale from points to pixels.
fn shape(
    rect: Rect,
    draw: impl Fn(&mut Workshop, &glow::Context, &PaintCallbackInfo, f32) + Send + Sync + 'static,
) -> Shape {
    let width = rect.width();
    let run = move |info: PaintCallbackInfo, painter: &eframe::egui_glow::Painter| {
        let Ok(mut held) = WORKSHOP.lock() else {
            return;
        };
        let (Some(w), gl) = (held.as_mut(), painter.gl()) else {
            return;
        };
        if !w.fit(gl, info.screen_size_px.map(|v| v as i32)) {
            return;
        }
        // Preparing the pictures changes the cut: bring the caller's back.
        let cut = info.clip_rect_in_pixels();
        let back = || unsafe {
            gl.scissor(cut.left_px, cut.from_bottom_px, cut.width_px, cut.height_px);
        };
        back();
        // A pressed button is drawn smaller: its glass follows.
        let k = info.viewport.width() / width.max(0.01) * info.pixels_per_point;
        draw(w, gl, &info, k);
        back();
    };
    PaintCallback {
        rect,
        callback: Arc::new(CallbackFn::new(run)),
    }
    .into()
}
fn pixels(info: &PaintCallbackInfo) -> [f32; 4] {
    let (r, k) = (info.viewport, info.pixels_per_point);
    [r.left() * k, r.top() * k, r.right() * k, r.bottom() * k]
}
fn screen(info: &PaintCallbackInfo) -> [f32; 2] {
    info.screen_size_px.map(|v| v as f32)
}
/// Dark sheets of glass far behind everything, in the colors of the desk.
pub(super) fn wallpaper(rect: Rect, p: Palette) -> Shape {
    shape(rect, move |w, gl, info, _| {
        let Some(s) = &w.scene else { return };
        unsafe { gl.use_program(Some(w.wall.id)) };
        w.wall.textures(gl, &[("u_waves", &s.waves)]);
        w.wall.set(gl, "u_ground", &rgb(p.bg));
        w.wall.set(gl, "u_wave", &rgb(p.rim));
        w.wall.set(gl, "u_crest", &rgb(p.soft));
        w.quad(gl, &w.wall, screen(info), pixels(info));
    })
}
/// From here on glass shows what has been painted until now.
pub(super) fn scene(rect: Rect) -> Shape {
    shape(rect, |w, gl, info, _| w.grab(gl, pixels(info), true))
}
/// The wallpaper once more over the page: all of it at one height of `rect`, nothing at the other.
pub(super) fn fade(rect: Rect, whole: f32, none: f32, strength: f32) -> Shape {
    shape(rect, move |w, gl, info, _| {
        let Some(s) = &w.scene else { return };
        unsafe { gl.use_program(Some(w.fade.id)) };
        w.fade.textures(gl, &[("u_sharp", &s.sharp)]);
        let r = pixels(info);
        let at = |y: f32| r[1] + (y - rect.top()) / rect.height() * (r[3] - r[1]);
        w.fade.set(gl, "u_ends", &[at(whole), at(none), strength]);
        w.quad(gl, &w.fade, screen(info), r);
    })
}
/// A paw of clear glass. What lies below it is bent by its toes.
pub(super) fn paw(at: Pos2, size: f32, turn: f32, opacity: f32, p: Palette) -> Shape {
    let rect = Rect::from_center_size(at, Vec2::splat(size * 1.6));
    shape(rect, move |w, gl, info, k| {
        let [x0, y0, x1, y1] = pixels(info);
        w.learn(gl);
        w.grab(gl, [x0, y0, x1, y1], false);
        let Some(s) = &w.scene else { return };
        let q = &w.paw;
        unsafe { gl.use_program(Some(q.id)) };
        q.textures(gl, &[("u_sharp", &s.sharp)]);
        if let Some((texture, _)) = w.mark {
            unsafe {
                gl.active_texture(glow::TEXTURE1);
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.uniform_1_i32(q.places.get("u_mark"), 1);
            }
        }
        q.set(gl, "u_kind", &[w.mark.map_or(0., |m| m.1)]);
        q.set(gl, "u_at", &[(x0 + x1) * 0.5, (y0 + y1) * 0.5, size * k]);
        let (sin, cos) = turn.to_radians().sin_cos();
        q.set(gl, "u_turn", &[cos, sin]);
        let [r, g, b] = rgb(p.paws);
        q.set(gl, "u_paw", &[r, g, b, opacity]);
        w.quad(gl, q, screen(info), [x0, y0, x1, y1]);
    })
}
/// What all glass is made of, see `ghoulcloud::Matter`.
static MATTER: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(1);
pub(super) fn matter(m: ghoulcloud::Matter) {
    MATTER.store(m as u8, Ordering::Relaxed);
}
pub(super) fn glass(ctx: &egui::Context, g: Glass) -> Shape {
    let hand = ctx
        .pointer_latest_pos()
        .filter(|_| g.hand > 0. && !ctx.input(|i| i.pointer.hover_pos().is_none()));
    shape(g.rect, move |w, gl, info, k| {
        let [x0, y0, x1, y1] = pixels(info);
        if g.above {
            let m = 48. * k;
            let far = g.twin.map_or(0., |t| {
                (t.center().y - g.rect.center().y).abs() * info.pixels_per_point
            });
            w.grab(
                gl,
                [x0 - m, y0 - m - far, x1 + m, y1 + m + far],
                g.frost > 0.,
            );
            let cut = info.clip_rect_in_pixels();
            unsafe {
                gl.scissor(cut.left_px, cut.from_bottom_px, cut.width_px, cut.height_px);
            }
        }
        let Some(s) = &w.scene else { return };
        let q = &w.glass;
        unsafe { gl.use_program(Some(q.id)) };
        q.textures(
            gl,
            &[
                ("u_sharp", &s.sharp),
                ("u_soft", &s.soft),
                ("u_deep", &s.deep),
            ],
        );
        let half = [(x1 - x0) * 0.5, (y1 - y0) * 0.5];
        q.set(gl, "u_box", &[x0 + half[0], y0 + half[1], half[0], half[1]]);
        let radius = (g.radius * k).min(half[0]).min(half[1]);
        q.set(gl, "u_radius", &[radius]);
        q.set(gl, "u_scale", &[k]);
        let [r, gr, b] = rgb(g.tint);
        q.set(gl, "u_tint", &[r, gr, b, g.dye]);
        q.set(gl, "u_tint_to", &rgb(g.tint_to));
        let (sin, cos) = g.tilt.to_radians().sin_cos();
        q.set(gl, "u_tilt", &[cos, sin]);
        q.set(gl, "u_light", &rgb(g.light));
        // The edge may not be wider than the corner is round: it would get creases.
        let bezel = (g.bezel * k).min(radius).max(1.);
        q.set(gl, "u_feel", &[g.frost, g.bend * k, bezel, g.shine]);
        let [dark, soft, drop] = g.shadow;
        q.set(gl, "u_shade", &[dark, (soft * k).max(0.5), drop * k]);
        let hand = hand.map_or([0.; 4], |p| {
            let n = info.pixels_per_point;
            [p.x * n, p.y * n, 130. * k, g.hand]
        });
        q.set(gl, "u_hand", &hand);
        q.set(gl, "u_opacity", &[g.opacity]);
        let matter = [
            [1. / 1.33, 0.03, 0., 0.62],
            [1. / 1.5, 0.07, 0., 1.],
            [1. / 2.1, 0.20, 1., 0.85],
        ];
        let kind = MATTER.load(Ordering::Relaxed).min(2) as usize;
        q.set(gl, "u_matter", &matter[kind]);
        let twin = g.twin.map(|r| {
            let n = info.pixels_per_point;
            let (c, h) = (r.center(), r.size() * 0.5);
            [c.x * n, c.y * n, h.x * n, h.y * n]
        });
        q.set(gl, "u_twin", &twin.unwrap_or([0.; 4]));
        q.set(gl, "u_join", &[if twin.is_some() { 26. * k } else { 0. }]);
        let m = if dark > 0. {
            (soft * 2. + drop) * k
        } else {
            1.
        };
        let [a, b, c, d] = twin.map_or([x0, y0, x1, y1], |[x, y, w, h]| {
            [x0.min(x - w), y0.min(y - h), x1.max(x + w), y1.max(y + h)]
        });
        w.quad(gl, q, screen(info), [a - m, b - m, c + m, d + m]);
    })
}
