//! Skins in the rhythm game: choosing them part by part, and drawing circles with them.
use super::*;
use egui::{pos2, vec2, Painter};
use ghoulcloud::rhythm::{Grade, GLASS};
use ghoulcloud::skin::Ini;
use player::Sound;

/// What can be taken from a skin by itself, and the files that belong to it.
pub(super) const PARTS: [&[&str]; 4] = [
    &[
        "hitcircle",
        "hitcircleoverlay",
        "approachcircle",
        "hit0",
        "hit50",
        "hit100",
        "hit300",
    ],
    &[
        "num-0", "num-1", "num-2", "num-3", "num-4", "num-5", "num-6", "num-7", "num-8", "num-9",
    ],
    &["hit", "miss"],
    &["cursor", "cursormiddle"],
];
pub(super) const CIRCLES: usize = 0;
pub(super) const DIGITS: usize = 1;
pub(super) const SOUNDS: usize = 2;
pub(super) const CURSOR: usize = 3;

pub(super) struct Entry {
    pub id: String,
    pub name: String,
    pub author: String,
    pub has: [bool; 4],
    pub view: Option<egui::TextureHandle>,
}
pub(super) struct Look {
    /// The picture, and how many of its points make one point of a skin.
    pub pics: HashMap<String, (egui::TextureHandle, f32)>,
    pub ini: Ini,
    pub hit: Option<Arc<Sound>>,
    pub miss: Option<Arc<Sound>>,
}
#[derive(Default)]
pub(super) struct Skins {
    pub list: Vec<Entry>,
    pub asked: bool,
    pub busy: bool,
    pub looks: HashMap<String, Arc<Look>>,
    /// Folders of skins in OSU on this PC.
    pub osu: Vec<PathBuf>,
    /// Skins that were downloaded just now.
    pub fresh: Vec<PathBuf>,
    drop: String,
}
/// What people play OSU with most, by rendered rounds on osuskins.org in 2026. Their authors have
/// not allowed others to hand them out, so the app shows where they are.
const LOVED: [(&str, &str, &str); 7] = [
    (
        "Redd Glass",
        "Haskorion",
        "https://osuskins.org/skin/danser-default-skin-redd-glass/",
    ),
    (
        "Aristia",
        "Garin, Aristia",
        "https://osuskins.org/skin/aristia-edit-trail/",
    ),
    (
        "Rafis HDDT",
        "DDK RPK",
        "https://osuskins.org/skin/rafis-hddt-2018-03-26/",
    ),
    (
        "Vaxei",
        "cyperdark",
        "https://osuskins.org/skin/vaxei-ck-bacon-boi-1-0-blue/",
    ),
    (
        "WhiteCat",
        "cyperdark",
        "https://osuskins.org/skin/whitecat-ck-1-0/",
    ),
    (
        "FREEDOM DiVE",
        "BTMC",
        "https://osuskins.org/skin/freedom-dive-btmc/",
    ),
    (
        "a t m o s p h e r e",
        "atturbo555",
        "https://osuskins.org/skin/a-t-m-o-s-p-h-e-r-e/",
    ),
];
/// The skins of one round, part by part.
pub(super) type Dress = [Option<Arc<Look>>; 4];

/// A picture of a skin in the middle of `at`. A circle of a skin is 128 points wide.
fn put(paint: &Painter, look: &Look, name: &str, at: Pos2, unit: f32, tint: C) -> bool {
    let Some((t, fine)) = look.pics.get(name) else {
        return false;
    };
    let r = Rect::from_center_size(at, t.size_vec2() / *fine * unit);
    paint.image(
        t.id(),
        r,
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        tint,
    );
    true
}
pub(super) struct Drawn {
    pub at: Pos2,
    pub radius: f32,
    /// How far it has faded in.
    pub light: f32,
    pub number: u8,
    /// Which phrase it belongs to.
    pub phrase: usize,
}
fn shade(look: &Look, phrase: usize, p: Palette) -> C {
    let c = &look.ini.combo;
    match c.len() {
        0 => p.accent,
        n => C::from_rgb(c[phrase % n][0], c[phrase % n][1], c[phrase % n][2]),
    }
}
/// The circle itself. False: this skin has none, ours is drawn.
pub(super) fn circle(paint: &Painter, dress: &Dress, c: &Drawn, p: Palette) -> bool {
    let Some(look) = dress[CIRCLES].as_deref().filter(|l| {
        let there = |n: &str| l.pics.contains_key(n);
        there("hitcircle") || there("hitcircleoverlay")
    }) else {
        return false;
    };
    let unit = c.radius * 2. / 128.;
    let white = alpha(C::WHITE, (255. * c.light) as u8);
    let tint = alpha(shade(look, c.phrase, p), (255. * c.light) as u8);
    put(paint, look, "hitcircle", c.at, unit, tint);
    if look.ini.above {
        number(paint, dress, c, white);
        put(paint, look, "hitcircleoverlay", c.at, unit, white);
    } else {
        put(paint, look, "hitcircleoverlay", c.at, unit, white);
        number(paint, dress, c, white);
    }
    true
}
/// The number in digits of the skin, or in our font.
pub(super) fn number(paint: &Painter, dress: &Dress, c: &Drawn, ink: C) {
    let text = c.number.to_string();
    let look = dress[DIGITS].as_deref();
    let names: Vec<String> = text.chars().map(|n| format!("num-{n}")).collect();
    let digits = look.and_then(|l| {
        let all = names.iter().map(|n| l.pics.get(n));
        Some((l, all.collect::<Option<Vec<_>>>()?))
    });
    let Some((look, digits)) = digits else {
        let r = Rect::from_center_size(c.at, vec2(c.radius * 1.8, c.radius * 1.1));
        fit(
            paint,
            r,
            &text,
            c.radius * 0.85,
            700,
            ink,
            egui::Align2::CENTER_CENTER,
        );
        return;
    };
    let unit = c.radius * 2. / 128. * 0.8;
    let wide = |d: &(egui::TextureHandle, f32)| d.0.size_vec2().x / d.1 * unit;
    let over = look.ini.overlap * unit;
    let whole: f32 = digits.iter().map(|d| wide(d)).sum::<f32>() - over * (digits.len() - 1) as f32;
    let mut x = c.at.x - whole / 2.;
    let white = alpha(C::WHITE, (255. * c.light) as u8);
    for (d, name) in digits.iter().zip(&names) {
        let w = wide(d);
        put(paint, look, name, pos2(x + w / 2., c.at.y), unit, white);
        x += w - over;
    }
}
/// The ring that closes in. `ring` is its radius now.
pub(super) fn approach(paint: &Painter, dress: &Dress, c: &Drawn, ring: f32, p: Palette) -> bool {
    dress[CIRCLES].as_deref().is_some_and(|look| {
        let tint = alpha(shade(look, c.phrase, p), (230. * c.light) as u8);
        put(paint, look, "approachcircle", c.at, ring * 2. / 128., tint)
    })
}
/// What a skin shows for a hit. `t` goes from 0 to 1.
pub(super) fn burst(
    paint: &Painter,
    dress: &Dress,
    at: Pos2,
    radius: f32,
    g: Grade,
    t: f32,
) -> bool {
    let name = ["hit300", "hit100", "hit50", "hit0"][g as usize];
    dress[CIRCLES].as_deref().is_some_and(|look| {
        let fade = ((1. - t) * 2.5).min(1.);
        let unit = radius * 2. / 128. * (0.9 + 0.12 * (t * 6.).min(1.));
        put(
            paint,
            look,
            name,
            at,
            unit,
            alpha(C::WHITE, (255. * fade) as u8),
        )
    })
}
pub(super) fn cursor(ctx: &egui::Context, paint: &Painter, dress: &Dress, view: Rect) {
    let Some(look) = dress[CURSOR].as_deref() else {
        return;
    };
    let Some(at) = ctx.input(|i| i.pointer.latest_pos()) else {
        return;
    };
    // OSU draws them for a window 768 points high.
    let unit = view.height() / 768.;
    let whole = put(paint, look, "cursor", at, unit, C::WHITE);
    let middle = put(paint, look, "cursormiddle", at, unit, C::WHITE);
    if whole || middle {
        ctx.set_cursor_icon(egui::CursorIcon::None);
    }
}
/// A small picture of a skin. Without one: our circle, or bars for a skin of sounds only.
fn face(paint: &Painter, r: Rect, view: Option<&egui::TextureHandle>, circles: bool, p: Palette) {
    let side = r.width();
    match view {
        _ if !circles => {
            for (i, h) in [0.25, 0.55, 0.8, 0.45, 0.3].into_iter().enumerate() {
                let x = r.left() + side * (0.18 + 0.16 * i as f32);
                let size = vec2(side * 0.07, side * h);
                let bar = Rect::from_center_size(pos2(x, r.center().y), size);
                paint.rect_filled(bar, size.x / 2., p.accent);
            }
        }
        Some(t) => {
            let whole = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
            paint.image(t.id(), r, whole, C::WHITE);
        }
        None => {
            paint.circle_filled(r.center(), side * 0.42, p.hot);
            paint.circle_stroke(r.center(), side * 0.42, Stroke::new(2_f32, p.accent));
            let middle = egui::Align2::CENTER_CENTER;
            fit(paint, r, "1", side * 0.4, 700, p.on, middle);
        }
    }
}
impl App {
    pub(super) fn dress(&mut self, ctx: &egui::Context) -> Dress {
        let ids = self.state.game.worn();
        ids.map(|id| self.look_of(&id, ctx))
    }
    /// A hit as it sounds now.
    pub(super) fn try_sound(&mut self, ctx: &egui::Context) {
        let id = self.state.game.worn()[SOUNDS].clone();
        let look = self.look_of(&id, ctx);
        self.knock(look.as_deref(), 0, 90);
    }
    /// Before the first game: a few styles side by side, each is seen and heard at once.
    pub(super) fn first_style(&mut self, ui: &mut egui::Ui, p: Palette) {
        let game = &self.state.game;
        let own = |s: &String| !s.is_empty() && !s.starts_with("nc-");
        if game.styled || game.skins.iter().any(own) {
            return;
        }
        let on = game.worn()[CIRCLES].clone();
        self.list_skins(ui.ctx());
        let l = self.state.lang;
        let built = self.skins.list.iter();
        let built = built.filter(|e| e.has[CIRCLES] && e.id.starts_with("nc-"));
        let all: Vec<_> = built
            .map(|e| (e.id.clone(), e.name.clone(), e.view.clone()))
            .collect();
        if all.is_empty() {
            return;
        }
        let (mut set, mut done) = (None, false);
        panel(ui, p, |ui| {
            let text = tr(l, "Choose how the game looks", "Выбери, как выглядит игра");
            label(ui, text, 17., p.text);
            ui.horizontal_wrapped(|ui| {
                for (id, name, view) in &all {
                    let (r, _) = ui.allocate_exact_size(vec2(146., 118.), Sense::hover());
                    let resp = interact(ui, r, ("style", id), name);
                    let feedback = motion::alive(&resp, true, None);
                    row_face(ui.painter(), r, p, feedback.light, on == *id);
                    if resp.has_focus() {
                        focus_ring(ui.painter(), r.shrink(2.), p);
                    }
                    let middle = r.center_top() + vec2(0., 48.);
                    let art = Rect::from_center_size(middle, Vec2::splat(76.));
                    face(ui.painter(), art, view.as_ref(), true, p);
                    let line = pos2(r.left() + 8., r.bottom() - 28.);
                    let line = Rect::from_min_max(line, r.max - vec2(8., 6.));
                    let middle = egui::Align2::CENTER_CENTER;
                    fit(ui.painter(), line, name, 13.5, 600, p.text, middle);
                    if feedback.clicked {
                        set = Some(id.clone());
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                done = button(ui, tr(l, "Done", "Готово"), p, true).clicked();
                let text = tr(
                    l,
                    "More looks and sounds are in Skins.",
                    "Другой вид и звуки можно выбрать в «Скинах».",
                );
                label(ui, text, 13., p.soft);
            });
        });
        if let Some(id) = set {
            self.state.game.skins = std::array::from_fn(|_| id.clone());
            self.save();
            self.try_sound(ui.ctx());
        }
        if done {
            self.state.game.styled = true;
            self.save();
        }
    }
    pub(super) fn skins_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        // Back from the browser: something may have been downloaded.
        let back = egui::Event::WindowFocused(true);
        if ui.input(|i| i.events.contains(&back)) {
            self.skins.asked = false;
        }
        self.list_skins(ui.ctx());
        ui.horizontal_wrapped(|ui| {
            let name = tr(l, "Add a skin (.osk)", "Добавить скин (.osk)");
            if button(ui, name, p, true).clicked() {
                self.pick_skin();
            }
            let n = self.skins.osu.len();
            if n > 0 {
                let name = format!("{}: {n}", tr(l, "Take all from OSU", "Забрать все из OSU"));
                if button(ui, name, p, false).clicked() {
                    self.take_skins(self.skins.osu.clone());
                }
            }
            let n = self.skins.fresh.len();
            if n > 0 {
                let name = tr(l, "Take from Downloads", "Взять из загрузок");
                if button(ui, format!("{name}: {n}"), p, true).clicked() {
                    let fresh = std::mem::take(&mut self.skins.fresh);
                    self.take_skins(fresh);
                }
            }
            if self.skins.busy {
                ui.spinner();
            }
        });
        let text = tr(
            l,
            "You can also drop an .osk file on the window. Circles, digits, sounds and the cursor may come from different skins. What a skin lacks stays as it was. Skins stay on this PC.",
            "Файл .osk можно просто перетащить в окно. Кружки, цифры, звуки и курсор можно брать из разных скинов. Чего в скине нет, остаётся как было. Скины никуда не отправляются.",
        );
        label(ui, text, 13.5, p.soft);
        let chosen = self.state.game.worn();
        let mut set: Option<[String; 4]> = None;
        let rows = std::mem::take(&mut self.skins.list);
        let own = Entry {
            id: GLASS.into(),
            name: tr(l, "NullCloud, glass", "NullCloud, стекло").into(),
            author: String::new(),
            has: [true; 4],
            view: None,
        };
        let mut gone = None;
        // Those that come with the app, then our glass, then those that were added.
        let (built, added): (Vec<_>, Vec<_>) = rows.iter().partition(|e| e.id.starts_with("nc-"));
        for e in built.into_iter().chain([&own]).chain(added) {
            panel(ui, p, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(64.), Sense::hover());
                    face(ui.painter(), r, e.view.as_ref(), e.has[CIRCLES], p);
                    ui.vertical(|ui| {
                        let name = if e.author.is_empty() {
                            e.name.clone()
                        } else {
                            format!("{}  ·  {}", e.name, e.author)
                        };
                        label(ui, name, 15.5, p.text);
                        ui.horizontal_wrapped(|ui| {
                            let all = (0..4).all(|i| !e.has[i] || chosen[i] == e.id);
                            if button(ui, tr(l, "Everything", "Всё"), p, all).clicked() {
                                set = Some(std::array::from_fn(|i| {
                                    if e.has[i] {
                                        e.id.clone()
                                    } else {
                                        chosen[i].clone()
                                    }
                                }));
                            }
                            for (i, name) in [
                                tr(l, "Circles", "Кружки"),
                                tr(l, "Digits", "Цифры"),
                                tr(l, "Sounds", "Звуки"),
                                tr(l, "Cursor", "Курсор"),
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                if !e.has[i] {
                                    continue;
                                }
                                if button(ui, name, p, chosen[i] == e.id).clicked() {
                                    let mut next = chosen.clone();
                                    next[i] = e.id.clone();
                                    set = Some(next);
                                }
                            }
                            if e.id == GLASS || e.id.starts_with("nc-") {
                                return;
                            }
                            let sure = self.skins.drop == e.id;
                            let name = if sure {
                                tr(l, "Really delete?", "Точно удалить?")
                            } else {
                                tr(l, "Delete", "Удалить")
                            };
                            if button(ui, name, p, false).clicked() {
                                if sure {
                                    gone = Some(e.id.clone());
                                }
                                self.skins.drop = if sure { String::new() } else { e.id.clone() };
                            }
                        });
                    });
                });
            });
        }
        self.skins.list = rows;
        pages::part(ui, p, tr(l, "Loved in OSU", "Любимые скины в OSU"));
        let text = tr(
            l,
            "Most played with. We have no leave of their authors to put them into the app, so download from the page and come back here: a button for the file appears above.",
            "С ними играют чаще всего. Разрешения авторов встроить их в приложение нет, поэтому скачай на странице скина и вернись сюда: вверху появится кнопка для этого файла.",
        );
        label(ui, text, 13.5, p.soft);
        ui.horizontal_wrapped(|ui| {
            for (name, by, page) in LOVED {
                if button(ui, format!("{name}  ·  {by}"), p, false).clicked()
                    && api::open_page(page).is_err()
                {
                    self.say("The browser did not open.", "Браузер не открылся.");
                }
            }
        });
        let text = tr(
            l,
            "Skins in the app: Project Minimalist by PopCat19 (Unlicense), Slate by XetThe and Rainby by deytenit (CC BY 4.0), yr32 by yanorei32 (BSD 2-Clause), Classic and Argon by ppy (CC BY-NC 4.0). Sounds were shortened. Not affiliated with osu!.",
            "Скины в приложении: Project Minimalist, PopCat19 (Unlicense); Slate, XetThe и Rainby, deytenit (CC BY 4.0); yr32, yanorei32 (BSD 2-Clause); Classic и Argon, ppy (CC BY-NC 4.0). Звуки укорочены. Приложение не связано с osu!.",
        );
        label(ui, text, 12., p.soft);
        if let Some(id) = gone {
            self.drop_skin(&id);
        }
        if let Some(next) = set {
            let sounds = next[SOUNDS] != chosen[SOUNDS];
            self.state.game.skins = next;
            self.save();
            if sounds {
                self.try_sound(ui.ctx());
            }
        }
    }
}
