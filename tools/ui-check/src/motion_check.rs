//! Timed input into the same App::update used by the Windows client. Assertions read the
//! painted paths and text bounds, not a parallel animation model.
use super::*;
use egui::{pos2, vec2, Event as Input, Key, Modifiers, PointerButton, Shape};
use std::path::Path;
const NONE: Modifiers = Modifiers::NONE;

pub(super) struct Desk<'a> {
    pub ctx: egui::Context,
    pub app: App,
    pub size: (u32, u32),
    time: f64,
    textures: crate::raster::Textures,
    out: egui::FullOutput,
    save: Option<(&'a Path, &'static str)>,
    names: Vec<(String, Rect)>,
}
impl<'a> Desk<'a> {
    pub fn new(
        size: (u32, u32),
        theme: Theme,
        lang: Language,
        save: Option<(&'a Path, &'static str)>,
    ) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        fonts(&ctx);
        let mut app = App::new();
        app.state.theme = theme;
        app.state.lang = lang;
        Self {
            ctx,
            app,
            size,
            time: 0.,
            textures: Default::default(),
            out: Default::default(),
            save,
            names: vec![],
        }
    }
    pub fn tick(&mut self, dt: f64, events: Vec<Input>) {
        self.raw(dt, events, None, false, true);
    }
    fn raw(
        &mut self,
        dt: f64,
        events: Vec<Input>,
        minimized: Option<bool>,
        close: bool,
        focused: bool,
    ) {
        use eframe::App as _;
        self.time += dt;
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                vec2(self.size.0 as f32, self.size.1 as f32),
            )),
            time: Some(self.time),
            events,
            focused,
            ..Default::default()
        };
        let vp = raw.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
        vp.minimized = minimized;
        vp.focused = Some(focused);
        if close {
            vp.events.push(egui::ViewportEvent::Close);
        }
        self.out = self
            .ctx
            .run(raw, |ctx| self.app.update(ctx, &mut eframe::Frame));
        self.textures.apply(&self.out.textures_delta);
        if let Some(tree) = &self.out.platform_output.accesskit_update {
            self.names = tree
                .nodes
                .iter()
                .filter_map(|(_, n)| {
                    let b = n.bounds()?;
                    Some((
                        n.label()?.to_owned(),
                        Rect::from_min_max(
                            pos2(b.x0 as f32, b.y0 as f32),
                            pos2(b.x1 as f32, b.y1 as f32),
                        ),
                    ))
                })
                .collect();
        }
    }
    fn capture(&self, phase: &str) {
        if let Some((dir, tag)) = self.save {
            let mesh = self
                .ctx
                .tessellate(self.out.shapes.clone(), self.out.pixels_per_point);
            crate::raster::render(
                &self.textures,
                &mesh,
                self.size.0,
                self.size.1,
                &dir.join(format!("{tag}-{phase}.png")),
            );
        }
    }
    pub fn write(&self, path: &Path) {
        let mesh = self
            .ctx
            .tessellate(self.out.shapes.clone(), self.out.pixels_per_point);
        crate::raster::render(&self.textures, &mesh, self.size.0, self.size.1, path);
    }
    pub fn plan(&self) -> desk::Plan {
        desk::Plan::new(
            Rect::from_min_size(Pos2::ZERO, vec2(self.size.0 as f32, self.size.1 as f32)),
            self.app.engine.deck().track.is_some(),
        )
    }
    fn board(&self) -> Rect {
        self.plan().board
    }
    pub fn uv(&self, x: f32, y: f32) -> Pos2 {
        let b = self.board();
        b.min + b.size() * vec2(x, y)
    }
    fn repeat_id(&self) -> Rect {
        let word = tr(
            self.app.state.lang,
            "Repeat this track",
            "Повторять этот трек",
        );
        self.named(word)
    }
    /// The control that a screen reader would call by this name.
    /// A control whose name contains this.
    pub fn named_like(&self, part: &str) -> Rect {
        let found = self.names.iter().rev().find(|(n, _)| n.contains(part));
        found
            .unwrap_or_else(|| panic!("no control like {part:?}"))
            .1
    }
    /// The highest of them. The last one of a list may be half out of sight.
    pub fn first_named(&self, word: &str) -> Rect {
        let found = self.names.iter().find(|(n, _)| n == word);
        found
            .unwrap_or_else(|| panic!("no control named {word:?}"))
            .1
    }
    /// The one with this number of all controls with the same name, from the top.
    pub fn uv_of(&self, name: &str, i: usize) -> Rect {
        let same = self.names.iter().filter(|(n, _)| n == name);
        let mut same: Vec<Rect> = same.map(|(_, r)| *r).collect();
        same.sort_by(|a, b| a.top().total_cmp(&b.top()));
        same[i]
    }
    pub fn names_with(&self, part: &str) -> Vec<&str> {
        let all = self.names.iter().map(|(n, _)| n.as_str());
        all.filter(|n| n.contains(part)).collect()
    }
    /// The upper or the lower one of two with the same name.
    pub fn named_in(&self, word: &str, lower: bool) -> Rect {
        let mut all: Vec<Rect> = self
            .names
            .iter()
            .filter(|(n, _)| n == word)
            .map(|n| n.1)
            .collect();
        all.sort_by(|a, b| a.top().total_cmp(&b.top()));
        let one = if lower { all.last() } else { all.first() };
        *one.unwrap_or_else(|| panic!("no control named {word:?}"))
    }
    pub fn named(&self, word: &str) -> Rect {
        self.names
            .iter()
            .rev()
            .find(|(n, _)| n == word)
            .unwrap_or_else(|| panic!("no control named {word:?} in {:?}", self.names))
            .1
    }
    fn queue(&self) -> Pos2 {
        self.plan().queue.center()
    }
    pub fn key(&mut self, k: Key) {
        self.tick(0.015, keyevent(k, NONE));
    }
    pub fn tap(&mut self, pt: Pos2) {
        self.tick(0.010, vec![Input::PointerMoved(pt), pointer(pt, true)]);
        self.tick(0.010, vec![pointer(pt, false)]);
    }
    /// The page moves down under the pointer, as with a wheel.
    pub fn wheel(&mut self, points: f32) {
        let over = self.plan().content.center();
        let turn = Input::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., -points),
            modifiers: egui::Modifiers::NONE,
        };
        self.tick(0.1, vec![Input::PointerMoved(over), turn]);
        for _ in 0..6 {
            self.tick(0.1, vec![]);
        }
    }
    pub fn settle(&mut self) {
        self.tick(0.3, vec![]);
        self.tick(0.3, vec![]);
    }
    fn tab_to(&mut self, pt: Pos2) {
        for _ in 0..80 {
            self.key(Key::Tab);
            if self
                .ctx
                .memory(|m| m.focused())
                .and_then(|id| self.ctx.read_response(id))
                .is_some_and(|r| r.rect.contains(pt))
            {
                return;
            }
        }
        panic!("Tab traversal did not find control at {pt:?}");
    }
    fn marks(&self) -> Vec<(Rect, u8)> {
        let mut marks = Vec::new();
        for s in &self.out.shapes {
            walk(&s.shape, &mut |shape| {
                if let Shape::Vec(dots) = shape {
                    if dots.len() == 5 && dots.iter().all(|d| matches!(d, Shape::Path(_))) {
                        let Shape::Path(dot) = &dots[0] else {
                            unreachable!()
                        };
                        marks.push((shape.visual_bounding_rect(), dot.fill.a()));
                    }
                }
            });
        }
        marks
    }
    pub fn text_bounds(&self, word: &str) -> Rect {
        let mut bounds = None;
        for s in &self.out.shapes {
            walk(&s.shape, &mut |shape| {
                if let Shape::Text(t) = shape {
                    if t.galley.job.text == word {
                        bounds = Some(Rect::from_min_size(t.pos, t.galley.rect.size()));
                    }
                }
            });
        }
        bounds.unwrap_or_else(|| panic!("Missing rendered text {word:?}"))
    }
    fn text_width(&self, word: &str) -> f32 {
        self.text_bounds(word).width()
    }
    /// Every drawn occurrence. The same word may be a menu entry and a page name.
    pub fn texts(&self, word: &str) -> Vec<Rect> {
        let mut all = vec![];
        for s in &self.out.shapes {
            walk(&s.shape, &mut |shape| {
                if let Shape::Text(t) = shape {
                    if t.galley.job.text == word {
                        all.push(Rect::from_min_size(t.pos, t.galley.rect.size()));
                    }
                }
            });
        }
        all
    }
    fn queue_width(&self, word: &str) -> f32 {
        let q = self.plan().queue;
        self.texts(word)
            .iter()
            .find(|r| q.contains(r.center()))
            .expect("queue label")
            .width()
    }
    fn halo(&self, at: Pos2) -> u8 {
        let mut alpha = 0;
        for s in &self.out.shapes {
            walk(&s.shape, &mut |shape| {
                if let Shape::Rect(r) = shape {
                    if (r.blur_width - 12.).abs() < 0.01 && r.rect.center().distance(at) < 0.5 {
                        alpha = r.fill.a();
                    }
                }
            });
        }
        alpha
    }
    fn shine(&self) -> bool {
        self.out.shapes.iter().any(|s| {
            matches!(&s.shape,Shape::Mesh(m) if
            !m.vertices.is_empty() && m.vertices.iter().map(|v|v.color.a()).max()==Some(10)
            && m.vertices.iter().any(|v| v.color.a()==0))
        })
    }
    pub fn time(&self) -> f64 {
        self.time
    }
    pub fn wake(&self) -> Duration {
        self.out.viewport_output[&egui::ViewportId::ROOT].repaint_delay
    }
    pub fn idle(&mut self) {
        self.tick(1., vec![Input::PointerGone]);
        for _ in 0..4 {
            self.tick(1., vec![]);
        }
        let delay = self.out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        assert!(
            delay > Duration::from_millis(100),
            "Unexpected idle animation wake {delay:?}"
        );
    }
}
pub(super) fn pointer(at: Pos2, pressed: bool) -> Input {
    Input::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: NONE,
    }
}
pub(super) fn key(k: Key, pressed: bool, repeat: bool) -> Input {
    Input::Key {
        key: k,
        physical_key: None,
        pressed,
        repeat,
        modifiers: NONE,
    }
}
fn walk(shape: &Shape, visit: &mut impl FnMut(&Shape)) {
    visit(shape);
    if let Shape::Vec(v) = shape {
        for s in v {
            walk(s, visit);
        }
    }
}
fn near(actual: f32, expected: f32, tolerance: f32) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} differs from {expected} (±{tolerance})"
    );
}

fn opening(d: &mut Desk) {
    d.tick(0., vec![]);
    let first = d.text_width("NullCloud");
    d.tick(0.4, vec![]);
    assert!(d.shine(), "opening sweep");
    d.capture("01-open-400ms");
    let full = d.text_width("NullCloud");
    near(first / full, 0.94, 0.001);
    d.tick(0.401, vec![]);
    assert!(!d.shine());
    d.settle();
    assert_eq!(d.marks().len(), 2, "two quiet header marks");
    d.capture("02-home-settled");
}
fn prints(d: &mut Desk) {
    d.key(Key::Num3);
    d.settle();
    assert_eq!(d.app.page, Page::Likes);
    let point = d.uv(0.43, 0.60);
    let static_marks = d.marks();
    assert_eq!(static_marks.len(), 2);
    assert_eq!((static_marks[0].1, static_marks[1].1), (33, 26));
    d.capture("03-empty");
    d.tick(0.1, vec![Input::PointerMoved(point), pointer(point, true)]);
    let born = d.time;
    let fresh = d.marks();
    assert_eq!(fresh.len(), 3, "primary down on empty glass");
    near(fresh[2].1 as f32, 71., 1.);
    assert!(fresh[2].0.center().distance(point) < 6.);
    let pressed = fresh[2].0.width();
    d.capture("04-paw-0000ms");
    d.tick(0.25, vec![pointer(point, false)]);
    let fresh = d.marks();
    near(pressed / fresh[2].0.width(), 1.25, 0.02);
    d.key(Key::Num8);
    d.tick(0.01, vec![]);
    assert_eq!(
        d.marks().len(),
        4,
        "glass does not hide the print behind it, and Settings show a sample"
    );
    d.key(Key::Num3);
    d.tick(0.01, vec![]);
    assert_eq!(d.marks().len(), 3);
    let original = d.size;
    d.size = if original.0 == 940 {
        (1280, 780)
    } else {
        (940, 600)
    };
    d.tick(0.04, vec![]);
    let resized = d.marks();
    assert_eq!(resized.len(), 3);
    assert!(resized[2].0.center().distance(d.uv(0.43, 0.60)) < 5.);
    d.capture(&format!("04b-resized-{}x{}", d.size.0, d.size.1));
    let ratio = if original.0 == 940 {
        1180. / 940.
    } else {
        940. / 1180.
    };
    near(resized[2].0.width() / fresh[2].0.width(), ratio, 0.016);
    d.size = original;
    d.tick(born + 1.75 - d.time, vec![]);
    let middle = d.marks();
    near(middle[2].1 as f32, 54., 1.);
    d.capture("05-paw-1750ms");
    let delay = d.out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    assert!(
        delay <= Duration::from_millis(17),
        "missing animation frame"
    );
    d.tick(1.65, vec![]);
    near(d.marks()[2].1 as f32, 4., 1.);
    d.tick(0.101, vec![]);
    assert_eq!(d.marks(), static_marks);
    d.capture("06-paw-3501ms");
    // More input than the history capacity. Check eviction order by positions.
    let mut points = Vec::new();
    for i in 0..44 {
        let p = d.uv(0.30 + (i % 11) as f32 * 0.04, 0.62 + (i % 4) as f32 * 0.04);
        d.tap(p);
        points.push(p);
    }
    let all = d.marks();
    assert_eq!(all.len(), 42);
    for (mark, p) in all[2..].iter().zip(&points[4..]) {
        assert!(mark.0.center().distance(*p) < 6.);
    }
    d.capture("07-last-forty");
    d.tick(3.6, vec![]);
    assert_eq!(d.marks().len(), 2);
}
fn excluded(d: &mut Desk) {
    let plan = d.plan();
    let q = d.queue();
    for pt in [
        plan.search.center(),
        plan.player.center() + vec2(0., 6.),
        plan.player.left_center() + vec2(4., 0.),
    ] {
        d.tap(pt);
        assert_eq!(d.marks().len(), 2, "a control answers the press {pt:?}");
    }
    for (i, pt) in [
        plan.menu.min + vec2(60., -40.),
        plan.menu.min + vec2(3., 3.),
        plan.lists.left_bottom() + vec2(12., -5.),
    ]
    .into_iter()
    .enumerate()
    {
        d.tap(pt);
        assert_eq!(d.marks().len(), 3 + i, "nothing else happens here {pt:?}");
    }
    d.tick(3.6, vec![]);
    // The right button leaves a paw everywhere, on a control as well, except where it opens a menu.
    let right = |at, pressed| Input::PointerButton {
        pos: at,
        pressed,
        button: PointerButton::Secondary,
        modifiers: NONE,
    };
    for (i, pt) in [d.uv(0.43, 0.60), q, plan.player.center()]
        .into_iter()
        .enumerate()
    {
        let before = d.app.page.clone();
        d.tick(0.02, vec![Input::PointerMoved(pt), right(pt, true)]);
        d.tick(0.02, vec![right(pt, false)]);
        assert_eq!(d.marks().len(), 3 + i, "right button {pt:?}");
        assert_eq!(d.app.page, before);
    }
    let entry = plan.menu.center();
    d.tick(0.02, vec![Input::PointerMoved(entry), right(entry, true)]);
    d.tick(0.02, vec![right(entry, false)]);
    d.tick(0.02, vec![]);
    assert!(d.ctx.is_context_menu_open());
    assert_eq!(d.marks().len(), 5, "the menu opens instead");
    d.key(Key::Escape);
    d.tick(3.6, vec![]);
    // Held and moved, it walks.
    let from = d.uv(0.35, 0.65);
    d.tick(0.02, vec![Input::PointerMoved(from), right(from, true)]);
    for i in 1..=5 {
        let to = from + vec2(50. * i as f32, 0.);
        d.tick(0.02, vec![Input::PointerMoved(to)]);
    }
    let end = from + vec2(250., 0.);
    d.tick(0.02, vec![right(end, false)]);
    let steps = d.marks();
    assert_eq!(steps.len(), 8);
    let feet = steps[3].0.center().y - steps[4].0.center().y;
    assert!(feet.abs() > 8., "left foot, right foot: {feet}");
    d.tick(3.6, vec![]);
    let field = d
        .ctx
        .read_response(egui::Id::new("desk-query"))
        .unwrap()
        .rect;
    d.tap(field.center());
    d.tick(0.02, vec![]);
    d.tick(0.04, vec![Input::Text("ёж 42".into())]);
    assert_eq!(d.app.query, "ёж 42");
    assert_eq!(d.app.page, Page::Search, "typing opens the results");
    d.tick(
        0.02,
        vec![Input::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
    );
    d.key(Key::Backspace);
    assert_eq!(d.app.query, "");
    assert_eq!(d.app.page, Page::Likes, "an empty search goes back");
    assert_eq!(d.marks().len(), 2);
    d.tap(q);
    assert_eq!(d.app.page, Page::Queue);
    assert_eq!(d.marks().len(), 2);
    d.tap(q);
    d.settle();
    assert_eq!(d.app.page, Page::Likes);
}
fn presses(d: &mut Desk) {
    let q = d.queue();
    let label = tr(d.app.state.lang, "Queue", "Очередь").to_string();
    d.tick(0.02, vec![Input::PointerGone]);
    d.settle();
    assert_eq!(d.halo(q), 0);
    d.tick(0.01, vec![Input::PointerMoved(q)]);
    d.tick(0.060, vec![]);
    near(d.halo(q) as f32, 124., 2.);
    d.tick(0.061, vec![]);
    assert_eq!(d.halo(q), 166);
    let width = d.queue_width(&label);
    d.capture("08-queue-hover");
    d.tick(0.02, vec![pointer(q, true)]);
    d.tick(0.060, vec![]);
    near(d.queue_width(&label) / width, 0.97, 0.001);
    d.tick(0.061, vec![]);
    near(d.queue_width(&label) / width, 0.96, 0.001);
    assert_eq!(d.app.page, Page::Likes);
    d.capture("09-mouse-held-121ms");
    d.tick(0.02, vec![pointer(q, false)]);
    assert_eq!(d.app.page, Page::Queue);
    d.tick(0.145, vec![]);
    let overshoot = d.queue_width(&label) / width;
    assert!(
        overshoot > 1.002 && overshoot < 1.006,
        "painted release ratio {overshoot}"
    );
    d.capture("10-release-145ms");
    d.tick(0.10, vec![]);
    near(d.queue_width(&label) / width, 1., 0.0001);
    d.capture("10b-return-245ms");
    // Mouse leaves during a hold. Cancellation must restore scale and leave the route alone.
    d.tick(0.02, vec![pointer(q, true)]);
    d.tick(0.13, vec![]);
    let away = d.uv(0.43, 0.60);
    d.tick(0.02, vec![Input::PointerMoved(away)]);
    d.tick(0.13, vec![]);
    near(d.queue_width(&label) / width, 1., 0.001);
    d.tick(0.01, vec![pointer(away, false)]);
    assert_eq!(d.app.page, Page::Queue);
    d.tick(0.01, vec![Input::PointerGone]);
    d.tab_to(q);
    d.settle();
    assert_eq!(d.halo(q), 166, "keyboard focus halo");
    for k in [Key::Space, Key::Enter] {
        let before = d.app.page.clone();
        d.tick(0.02, vec![key(k, true, false)]);
        d.tick(0.125, vec![]);
        near(d.queue_width(&label) / width, 0.96, 0.001);
        d.tick(0.02, vec![key(k, true, true)]);
        assert_eq!(d.app.page, before);
        if k == Key::Space {
            d.capture("11-keyboard-held");
        }
        d.tick(0.02, vec![key(k, false, false)]);
        assert_ne!(d.app.page, before);
        d.settle();
        near(d.queue_width(&label) / width, 1., 0.0001);
    }
    let before = d.app.page.clone();
    d.tick(0.01, vec![key(Key::Space, true, false)]);
    d.raw(0.03, vec![], None, false, false);
    d.raw(0.03, vec![key(Key::Space, false, false)], None, false, true);
    assert_eq!(d.app.page, before, "focus loss cancels the armed key");
    d.tick(0.01, vec![key(Key::Q, true, false)]);
    assert_ne!(d.app.page, before);
    d.tick(0.121, vec![key(Key::Q, true, true)]);
    assert_ne!(d.app.page, before);
    near(d.queue_width(&label) / width, 0.96, 0.001);
    d.tick(0.01, vec![key(Key::Q, false, false)]);
    d.settle();
    // Exercise a genuine stateful deck control with the same input model.
    let rep = d.repeat_id().center();
    let old = d.app.state.repeat;
    d.tab_to(rep);
    d.tick(0.01, vec![key(Key::Enter, true, false)]);
    assert_eq!(d.app.state.repeat, old);
    d.tick(0.13, vec![key(Key::Enter, true, true)]);
    d.tick(0.02, vec![key(Key::Enter, false, false)]);
    assert_ne!(d.app.state.repeat, old);
    assert_eq!(d.marks().len(), 2);
}
fn routes_and_inputs(d: &mut Desk) {
    for (key, page) in [
        (Key::Num1, Page::Home),
        (Key::Num2, Page::Feed),
        (Key::Num3, Page::Likes),
        (Key::Num4, Page::Library),
        (Key::Num5, Page::Together),
        (Key::Num7, Page::CloudLibrary),
        (Key::Num8, Page::Settings),
    ] {
        d.key(key);
        assert_eq!(d.app.page, page);
        assert!(!d.shine());
    }
    d.wheel(140.);
    let original = d.app.state.lang;
    let target = if original == Language::English {
        "Русский"
    } else {
        "English"
    };
    d.tap(d.text_bounds(target).center());
    assert_ne!(d.app.state.lang, original);
    d.settle();
    d.tap(
        d.text_bounds(if original == Language::English {
            "English"
        } else {
            "Русский"
        })
        .center(),
    );
    assert_eq!(d.app.state.lang, original);
    d.settle();
    d.wheel(-600.);
    let theme = d.app.state.theme;
    for (name, t) in [
        (tr(original, "Blue", "Синее"), Theme::Blue),
        (tr(original, "Pink", "Розовое"), Theme::Pink),
    ] {
        d.tap(d.text_bounds(name).center());
        assert_eq!(d.app.state.theme, t);
        d.settle();
    }
    d.app.state.theme = theme;
    populate(&mut d.app);
    d.key(Key::Num4);
    d.settle();
    let sort = tr(original, "Newest first", "Сначала новые");
    d.tap(d.text_bounds(sort).center());
    assert!(d.ctx.memory(|m| m.any_popup_open()), "sort popup opens");
    d.key(Key::Escape);
    d.settle();
    let plus = d.named(tr(original, "New playlist", "Новый плейлист"));
    d.tap(plus.center());
    d.settle();
    let name = d
        .ctx
        .read_response(egui::Id::new("new-playlist"))
        .unwrap()
        .rect;
    d.tap(name.center());
    d.tick(0.03, vec![Input::Text("QA".into())]);
    d.key(Key::Enter);
    assert!(matches!(d.app.page, Page::Playlist(_)));
    d.key(Key::Q);
    assert_eq!(d.app.page, Page::Queue);
    d.key(Key::Escape);
    assert!(matches!(d.app.page, Page::Playlist(_)));
    d.app.state = State {
        lang: original,
        theme,
        ..State::default()
    };
    d.app.save();
    d.key(Key::Num3);
    d.settle();
    let point = d.uv(0.43, 0.60);
    let touch = |phase| Input::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(1),
        phase,
        pos: point,
        force: None,
    };
    // egui-winit emits both the touch and primary-pointer events for the first finger.
    d.tick(
        0.01,
        vec![
            touch(egui::TouchPhase::Start),
            Input::PointerMoved(point),
            pointer(point, true),
        ],
    );
    d.tick(
        0.01,
        vec![
            touch(egui::TouchPhase::End),
            pointer(point, false),
            Input::PointerGone,
        ],
    );
    assert_eq!(d.marks().len(), 3, "one mark per primary touch");
    d.tick(3.6, vec![]);
}
fn reduced_and_visibility(d: &mut Desk) {
    d.key(Key::Num3);
    d.settle();
    d.tap(d.uv(0.43, 0.60));
    assert_eq!(d.marks().len(), 3);
    d.key(Key::Num8);
    d.settle();
    d.wheel(160.);
    let switch = d
        .ctx
        .read_response(egui::Id::new("reduced-motion"))
        .unwrap()
        .rect;
    d.tap(switch.center());
    assert!(d.app.state.reduced_motion);
    d.settle();
    d.capture("12-reduced-motion");
    d.key(Key::Num3);
    d.settle();
    d.tap(d.uv(0.43, 0.60));
    assert_eq!(d.marks().len(), 2);
    let q = d.queue();
    let label = tr(d.app.state.lang, "Queue", "Очередь").to_string();
    let width = d.queue_width(&label);
    d.tick(0.01, vec![Input::PointerMoved(q), pointer(q, true)]);
    d.tick(0.125, vec![]);
    near(d.queue_width(&label) / width, 1., 0.0001);
    d.tick(0.01, vec![pointer(q, false)]);
    assert_eq!(d.app.page, Page::Queue);
    d.raw(0.1, vec![], Some(true), false, true);
    d.raw(0.4, vec![], Some(false), false, true);
    d.tick(0.4, vec![]);
    assert!(!d.shine());
    d.key(Key::Num8);
    d.settle();
    let sid = egui::Id::new("reduced-motion");
    for _ in 0..120 {
        if d.ctx.memory(|m| m.focused()) == Some(sid) {
            break;
        }
        d.key(Key::Tab);
    }
    assert_eq!(
        d.ctx.memory(|m| m.focused()),
        Some(sid),
        "Tab traversal to switch"
    );
    d.tick(0.02, vec![key(Key::Space, true, false)]);
    assert!(d.app.state.reduced_motion);
    d.tick(0.13, vec![key(Key::Space, false, false)]);
    assert!(
        !d.app.state.reduced_motion,
        "keyboard toggles reduced motion"
    );
    d.key(Key::Num3);
    d.settle();
    d.tap(d.uv(0.43, 0.60));
    assert_eq!(d.marks().len(), 3);
    d.raw(0.04, vec![], Some(true), false, true);
    assert_eq!(d.marks().len(), 2);
    d.raw(0.4, vec![], Some(false), false, true);
    d.tick(0.4, vec![]);
    assert!(d.shine());
    d.tick(1., vec![]);
    assert!(!d.shine());
    d.tap(d.uv(0.43, 0.60));
    assert_eq!(d.marks().len(), 3);
    d.raw(0.1, vec![], Some(false), true, true);
    assert_eq!(d.marks().len(), 2);
    assert!(!d.shine());
    d.raw(0.1, vec![], Some(false), false, true);
    d.idle();
}
pub(super) fn run(dir: Option<&Path>, part: Option<usize>) {
    let mut at = 0;
    if let Some(dir) = dir {
        std::fs::create_dir_all(dir).unwrap();
    }
    for size in [(940, 600), (1280, 780)] {
        for lang in [Language::English, Language::Russian] {
            for theme in [Theme::Pink, Theme::Blue] {
                at += 1;
                if part.is_some_and(|p| p != at - 1) {
                    continue;
                }
                let tag = match (size.0, lang, theme) {
                    (940, Language::English, Theme::Pink) => Some("pink-en-940"),
                    (1280, Language::Russian, Theme::Blue) => Some("blue-ru-1280"),
                    _ => None,
                };
                let mut d = Desk::new(size, theme, lang, dir.zip(tag));
                opening(&mut d);
                prints(&mut d);
                excluded(&mut d);
                presses(&mut d);
                routes_and_inputs(&mut d);
                reduced_and_visibility(&mut d);
                println!("PASS motion {}x{} {:?} {:?}: opening, hover, mouse + keyboard press/release/repeat/cancel, Q, deck, field, 5 routes, popup, primary touch, fixed marks, right button, walk, 40-print cap, 0/1750/3501 ms, resize, prints behind glass, reduced motion, minimize/restore, close, idle",size.0,size.1,lang,theme);
            }
        }
    }
}
