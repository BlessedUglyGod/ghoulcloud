//! Skins in the rhythm game: choosing them part by part, and drawing circles with them.
use super::*;
use egui::{pos2, vec2, Painter};
use ghoulcloud::rhythm::Grade;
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
    drop: String,
}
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
impl App {
    pub(super) fn dress(&mut self, ctx: &egui::Context) -> Dress {
        let ids = self.state.game.skins.clone();
        ids.map(|id| self.look_of(&id, ctx))
    }
    pub(super) fn skins_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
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
            if self.skins.busy {
                ui.spinner();
            }
        });
        let text = tr(
            l,
            "You can also drop an .osk file on the window. Circles, digits, sounds and the cursor may come from different skins. What a skin lacks stays ours. Skins stay on this PC.",
            "Файл .osk можно просто перетащить в окно. Кружки, цифры, звуки и курсор можно брать из разных скинов. Чего в скине нет, остаётся наше. Скины никуда не отправляются.",
        );
        label(ui, text, 13.5, p.soft);
        let chosen = self.state.game.skins.clone();
        let mut set: Option<[String; 4]> = None;
        let rows = std::mem::take(&mut self.skins.list);
        let own = Entry {
            id: String::new(),
            name: tr(l, "NullCloud, glass", "NullCloud, стекло").into(),
            author: String::new(),
            has: [true; 4],
            view: None,
        };
        let mut gone = None;
        for e in std::iter::once(&own).chain(&rows) {
            panel(ui, p, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(64.), Sense::hover());
                    match &e.view {
                        Some(t) => {
                            let whole = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
                            ui.painter().image(t.id(), r, whole, C::WHITE);
                        }
                        None => {
                            let paint = ui.painter();
                            paint.circle_filled(r.center(), 27., p.hot);
                            paint.circle_stroke(r.center(), 27., Stroke::new(2_f32, p.accent));
                            let middle = egui::Align2::CENTER_CENTER;
                            fit(paint, r, "1", 26., 700, p.on, middle);
                        }
                    }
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
                                        String::new()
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
                            if e.id.is_empty() {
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
        if let Some(id) = gone {
            self.drop_skin(&id);
        }
        if let Some(next) = set {
            let sounds = next[SOUNDS] != chosen[SOUNDS];
            self.state.game.skins = next;
            self.save();
            if sounds {
                let look = self.look_of(&self.state.game.skins[SOUNDS].clone(), ui.ctx());
                self.knock(look.as_deref(), 0, 90);
            }
        }
    }
}
