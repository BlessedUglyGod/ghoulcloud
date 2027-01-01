//! The rhythm game: its tab, the round on the whole window, recording a rhythm of one's own.
//! The rules are in rhythm.rs, the exact moments of the keys come from fingers.rs.
use super::*;
use dress::{Drawn, Dress, Look, SOUNDS};
use egui::{pos2, vec2, Align2, Painter, Shape};
use fingers::{Fingers, Tap};
use ghoulcloud::ghost::{self, Ghost, Run, Shade};
use ghoulcloud::rhythm::{self, Chart, Circle, Grade, Hit, Kit, Level, Maker, Round};
use ghoulcloud::rhythm::{FIRST_SKIN, GLASS, HIGH, WIDE};

/// Silence before the first sound, to get ready.
const LEAD: f64 = 2200.;
const TAPS: usize = 8;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Play,
    Record,
    Tempo,
}
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Run,
    Pause,
    Over,
}
struct Burst {
    at: Pos2,
    born: f64,
    grade: Grade,
    circle: usize,
}
/// How many phrases begin before this circle does, for the colors of a skin.
fn phrase(all: &[Circle], i: usize) -> usize {
    let first = all[..=i].iter().filter(|c| c.number == 1);
    first.count().saturating_sub(1)
}
/// A key and how often it was pressed.
struct Finger {
    key: u16,
    count: u32,
    last: f64,
}
pub(super) struct Game {
    mode: Mode,
    stage: Stage,
    pub track: Track,
    pub chart: u64,
    pub level: Level,
    pub round: Round,
    /// Where the track is for the ear, in milliseconds, and the window's time of the last frame.
    pub ms: f64,
    last: f64,
    started: bool,
    /// When the deck was last told to play. It takes a moment to obey.
    woke: f64,
    fingers: Fingers,
    keys: Vec<Finger>,
    taps: Vec<(u32, u16)>,
    bursts: Vec<Burst>,
    /// Lines of the song with their moments, when the file has them.
    lyrics: Vec<(u32, String)>,
    combo_at: f64,
    /// Lengths of the last frames in seconds, and the number that is shown for a while.
    frames: std::collections::VecDeque<f64>,
    rate: (f64, String),
    record: bool,
    was_full: bool,
    dress: Dress,
    pub run: Run,
    pub since: u64,
    pub shade: Option<Shade>,
}
#[derive(Clone, Copy, Default, PartialEq)]
enum Tab {
    #[default]
    Tracks,
    Popular,
    Top,
    Maps,
    Skins,
}
/// What the tab shows.
#[derive(Default)]
pub(super) struct Rhythm {
    pub charts: Vec<Chart>,
    pub loaded: bool,
    pick: Option<String>,
    chart: Option<u64>,
    /// The sound of a few tracks, already listened to.
    pub ears: Vec<(String, Arc<rhythm::Ear>)>,
    /// Tracks of SoundCloud that were listened to, well or not, since the start.
    pub tried: Vec<String>,
    pub busy: Option<String>,
    pub trouble: String,
    drop: Option<u64>,
    tab: Tab,
    pub ghosts: Vec<Ghost>,
    /// The friends to challenge are shown.
    pub sending: bool,
    /// Whose ghost to play against. Empty: one's own.
    pub rival: String,
    /// Stars of the levels of the rhythm that is open: its number, how many hits, the stars.
    stars: Option<(u64, usize, Vec<f32>)>,
    /// The track of SoundCloud that was sent here from its menu.
    guest: Option<Track>,
}
fn cloud(t: &Track) -> bool {
    matches!(t.source, Source::SoundCloud(_))
}

fn key_name(l: Language, key: u16) -> String {
    match key {
        1 => tr(l, "LMB", "ЛКМ").into(),
        2 => tr(l, "RMB", "ПКМ").into(),
        4 => tr(l, "Wheel", "Колесо").into(),
        5 | 6 => format!("M{key}"),
        0x08 => "⌫".into(),
        0x09 => "Tab".into(),
        0x0D => "Enter".into(),
        0x10 => "Shift".into(),
        0x11 => "Ctrl".into(),
        0x12 => "Alt".into(),
        0x20 => tr(l, "Space", "Пробел").into(),
        0x25 => "←".into(),
        0x26 => "↑".into(),
        0x27 => "→".into(),
        0x28 => "↓".into(),
        0x30..=0x39 | 0x41..=0x5A => (key as u8 as char).to_string(),
        0x60..=0x69 => format!("N{}", key - 0x60),
        0x70..=0x7B => format!("F{}", key - 0x6F),
        _ => format!("#{key}"),
    }
}
/// "[01:23.45] words", as many music files carry them.
fn timed_lines(text: &str) -> Vec<(u32, String)> {
    let mut out = vec![];
    for line in text.trim_start_matches('\u{feff}').lines() {
        let mut rest = line.trim();
        let mut at = vec![];
        while let Some((stamp, more)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let time = stamp.split_once(':').and_then(|(m, s)| {
                Some(m.parse::<f32>().ok()? * 60. + s.replace(':', ".").parse::<f32>().ok()?)
            });
            rest = more.trim();
            match time {
                Some(t) => at.push((t * 1000.) as u32),
                None => break,
            }
        }
        out.extend(at.into_iter().map(|t| (t, rest.to_owned())));
    }
    out.sort();
    out
}
fn grade_color(g: Grade, p: Palette) -> C {
    match g {
        Grade::Great => p.accent,
        Grade::Good => mix(p.accent, p.text, 0.5),
        Grade::Late => p.soft,
        Grade::Miss => C::from_rgb(235, 72, 72),
    }
}
/// From the field of the rules to the window.
#[derive(Clone, Copy)]
struct Field {
    from: Pos2,
    k: f32,
}
impl Field {
    fn of(view: Rect) -> Self {
        let k = (view.width() * 0.84 / WIDE).min((view.height() - 170.).max(120.) / HIGH);
        let size = vec2(WIDE, HIGH) * k;
        let middle = view.center() + vec2(0., 6.);
        Self {
            from: middle - size * 0.5,
            k,
        }
    }
    fn at(&self, c: &Circle) -> Pos2 {
        self.from + vec2(c.x, c.y) * self.k
    }
    fn back(&self, p: Pos2) -> (f32, f32) {
        let v = (p - self.from) / self.k;
        (v.x, v.y)
    }
}

impl Game {
    fn sync(&mut self, now: f64, deck: &Deck, lag: f64) {
        let dt = (now - self.last).clamp(0., 0.25) * 1000.;
        self.frames.push_back(dt);
        if self.frames.len() > 120 {
            self.frames.pop_front();
        }
        // Four times a second is as often as anybody can read it.
        if now - self.rate.0 > 0.25 {
            let mean = self.frames.iter().sum::<f64>() / self.frames.len() as f64;
            let worst = self.frames.iter().copied().fold(0., f64::max);
            let fps = 1000. / mean.max(0.1);
            self.rate = (
                now,
                format!("{fps:.0} FPS  ·  {mean:.1} ms  ·  max {worst:.0}"),
            );
        }
        self.last = now;
        if self.stage != Stage::Run {
            return;
        }
        // A stream that is not there yet: the countdown waits before its last half second.
        let waits = cloud(&self.track)
            && if self.started {
                !deck.playing
            } else {
                !deck.ready && self.ms + dt > -500.
            };
        if waits {
            return;
        }
        self.ms += dt;
        if self.started && deck.playing {
            // The sound leads. Its clock moves in small steps, so it is followed gently.
            let off = deck.position().as_secs_f64() * 1000. - lag - self.ms;
            self.ms += if off.abs() > 90. { off } else { off * 0.08 };
        }
    }
    fn count(&mut self, key: u16, now: f64) {
        match self.keys.iter_mut().find(|k| k.key == key) {
            Some(k) => {
                k.count += 1;
                k.last = now;
            }
            None => self.keys.push(Finger {
                key,
                count: 1,
                last: now,
            }),
        }
    }
}
impl App {
    pub(super) fn rhythm_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        self.load_charts();
        pages::head(ui, p, tr(l, "Rhythm", "Ритм"), |ui| {
            if button(ui, tr(l, "Add files", "Добавить файлы"), p, false).clicked() {
                self.import();
            }
        });
        let text = tr(
            l,
            "Aim at a circle and hit it on the beat with a mouse button or any key. The app finds the beat by itself, or you tap your own. For a track of SoundCloud press the three dots next to it and choose Rhythm.",
            "Наводишься на кружочек и бьёшь в ритм кнопкой мыши или любой клавишей. Ритм приложение найдёт само, или настучи свой. Для трека из SoundCloud нажми три точки рядом с ним и выбери «Ритм».",
        );
        label(ui, text, 14., p.soft);
        ui.horizontal(|ui| {
            for (tab, name) in [
                (Tab::Tracks, tr(l, "My tracks", "Мои треки")),
                (Tab::Popular, tr(l, "Popular", "Популярное")),
                (Tab::Top, tr(l, "Top", "Топ")),
                (Tab::Maps, tr(l, "Maps of OSU", "Карты OSU")),
                (Tab::Skins, tr(l, "Skins", "Скины")),
            ] {
                if button(ui, name, p, self.rhythm.tab == tab).clicked() {
                    self.rhythm.tab = tab;
                }
            }
        });
        match self.rhythm.tab {
            Tab::Tracks => {}
            Tab::Popular => return self.popular(ui, p),
            Tab::Top => return self.top_page(ui, p),
            Tab::Maps => return self.maps_page(ui, p),
            Tab::Skins => return self.skins_page(ui, p),
        }
        self.first_style(ui, p);
        let mut rows: Vec<Track> = vec![];
        // Tracks of SoundCloud: the one that was just sent here, and those that have a rhythm.
        if self.cloud_game() {
            let made = self.rhythm.charts.iter().rev();
            let made = made.filter_map(|c| c.of.as_deref());
            for t in self.rhythm.guest.iter().chain(made) {
                if !rows.iter().any(|x| x.id == t.id) {
                    rows.push(t.clone());
                }
            }
        }
        let files = self.state.tracks.iter().rev();
        rows.extend(
            files
                .filter(|t| matches!(t.source, Source::Local(_)))
                .cloned(),
        );
        if rows.is_empty() {
            let text = tr(
                l,
                "No music files yet.",
                "Пока нет ни одного файла с музыкой.",
            );
            let more = tr(
                l,
                "Add some, or drop them on the window.",
                "Добавь их или просто перетащи в окно.",
            );
            pages::empty(ui, p, text, more);
            return;
        }
        let picked = self.rhythm.pick.clone();
        if let Some(t) = rows.iter().find(|t| Some(&t.id) == picked.as_ref()) {
            if cloud(t) {
                self.want_wave(t);
                self.listen_to(t);
            }
            self.round_card(ui, p, t);
        }
        let name = tr(l, "Your tracks", "Твои треки");
        pages::part(ui, p, name);
        for (i, t) in rows.iter().enumerate() {
            let (r, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), track_rows::ROW), Sense::hover());
            if !ui.is_rect_visible(r) {
                continue;
            }
            let on = picked.as_ref() == Some(&t.id);
            let maps = self.rhythm.charts.iter().filter(|c| c.track == t.id);
            let maps = maps.count();
            let about = format!(
                "{}  ·  {}: {maps}",
                self.artist(t),
                tr(l, "rhythms", "ритмов")
            );
            let resp = interact(ui, r, ("rhythm", i), &format!("{}. {about}", t.title));
            let feedback = motion::alive(&resp, true, None);
            row_face(ui.painter(), r, p, feedback.light, on);
            if resp.has_focus() {
                focus_ring(ui.painter(), r.shrink(2.), p);
            }
            let art = Rect::from_min_size(r.min + vec2(8., 6.), Vec2::splat(42.));
            zone(ui, art, ("rhythm-art", i), |ui| {
                self.track_art(ui, art.size(), p, i, t)
            });
            let line = Rect::from_min_max(
                pos2(art.right() + 14., r.top() + 6.),
                pos2(r.right() - 14., r.top() + 29.),
            );
            let left = Align2::LEFT_CENTER;
            fit(ui.painter(), line, &t.title, 15.5, 600, p.text, left);
            let below = line.translate(vec2(0., 20.));
            fit(ui.painter(), below, &about, 13., 500, p.soft, left);
            if feedback.clicked {
                self.rhythm.pick = Some(t.id.clone());
                self.rhythm.chart = None;
                self.rhythm.trouble.clear();
                self.listen_to(t);
                self.ask_maps_for(t);
            }
        }
    }
    /// Tracks of SoundCloud are open for the game unless the owner of the server has closed it.
    pub(super) fn cloud_game(&self) -> bool {
        !self.club.off.iter().any(|x| x == "rhythm")
    }
    pub(super) fn show_maps(&mut self) {
        self.rhythm.tab = Tab::Maps;
        self.jump(Page::Rhythm);
    }
    pub(super) fn show_skins(&mut self) {
        self.rhythm.tab = Tab::Skins;
        self.jump(Page::Rhythm);
    }
    pub(super) fn rhythm_pick(&mut self, chart: u64) {
        self.rhythm.chart = Some(chart);
    }
    /// From the three dots of a track.
    pub(super) fn round_for(&mut self, t: &Track) {
        self.load_charts();
        self.rhythm.pick = Some(t.id.clone());
        self.rhythm.chart = None;
        self.rhythm.tab = Tab::Tracks;
        self.rhythm.trouble.clear();
        if cloud(t) {
            self.rhythm.guest = Some(t.clone());
        } else {
            self.listen_to(t);
        }
        self.ask_maps_for(t);
        if self.page != Page::Rhythm {
            self.back.push(self.page.clone());
            self.jump(Page::Rhythm);
        }
    }
    /// The track that was picked: its rhythms, the levels, and what can be made.
    fn round_card(&mut self, ui: &mut egui::Ui, p: Palette, t: &Track) {
        let l = self.state.lang;
        let all: Vec<Chart> = self
            .rhythm
            .charts
            .iter()
            .filter(|c| c.track == t.id && !c.hits.is_empty())
            .cloned()
            .collect();
        let chosen = all.iter().find(|c| Some(c.id) == self.rhythm.chart);
        let chosen = chosen.or(all.last()).cloned();
        let level = self.level_for(chosen.as_ref());
        let busy = self.rhythm.busy.as_deref() == Some(&t.id);
        let mut start = None;
        panel(ui, p, |ui| {
            label(ui, format!("{} · {}", t.title, self.artist(t)), 20., p.text);
            if cloud(t) {
                let text = tr(
                    l,
                    "Beta. SoundCloud has not approved this, and it may be switched off. Others see your rhythm only when you share it. The app listens to the track in memory to find its beats and keeps nothing.",
                    "Бета. Функция не согласована со SoundCloud и может быть отключена. Другие увидят твой ритм, только если ты им поделишься. Чтобы найти удары, приложение слушает трек в памяти и ничего не сохраняет.",
                );
                label(ui, text, 12., p.soft);
                if !self.state.game.cloud {
                    let name = tr(l, "Turn it on", "Включить");
                    if button(ui, name, p, true).clicked() {
                        self.state.game.cloud = true;
                        self.save();
                    }
                    return;
                }
            }
            if busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    let text = tr(l, "Listening for the beat…", "Слушаю, где тут удары…");
                    label(ui, text, 14., p.soft);
                });
            }
            if !self.rhythm.trouble.is_empty() {
                label(ui, self.rhythm.trouble.as_str(), 14., p.accent);
            }
            if let Some(c) = &chosen {
                ui.horizontal_wrapped(|ui| {
                    for (i, x) in all.iter().enumerate() {
                        // All levels of a map are one button: the one that is on, or the newest.
                        let kin: Vec<u64> = atlas::relatives(&all, x).map(|c| c.id).collect();
                        let face = kin.iter().find(|id| **id == c.id).or(kin.last());
                        if face.is_some_and(|id| *id != x.id) {
                            continue;
                        }
                        let name = match x.maker {
                            _ if x.osu.is_some() => {
                                let name = x.osu.as_ref().map_or("", |o| o.creator.as_str());
                                format!("OSU: {}", name.chars().take(28).collect::<String>())
                            }
                            _ if !x.by.is_empty() => {
                                format!("{}: {}", tr(l, "From", "От"), x.by)
                            }
                            Maker::Auto => tr(l, "Auto (beta)", "Авто (бета)").into(),
                            Maker::Tempo => {
                                format!("{} {}", tr(l, "By my tempo", "По моему темпу"), i + 1)
                            }
                            Maker::Own => {
                                format!("{} {}", tr(l, "My rhythm", "Мой ритм"), i + 1)
                            }
                        };
                        if button(ui, name, p, x.id == c.id).clicked() {
                            self.rhythm.chart = Some(x.id);
                        }
                    }
                });
                self.osu_levels(ui, p, c, t);
                let fresh = |s: &(u64, usize, Vec<f32>)| (s.0, s.1) == (c.id, c.hits.len());
                if c.osu.is_none() && !self.rhythm.stars.as_ref().is_some_and(fresh) {
                    let all = Level::ALL.map(|v| rhythm::stars(&c.round(v)));
                    self.rhythm.stars = Some((c.id, c.hits.len(), all.to_vec()));
                }
                if c.osu.is_none() {
                    ui.horizontal_wrapped(|ui| {
                        for (v, n) in [
                            (Level::Easy, tr(l, "Easy", "Легко")),
                            (Level::Normal, tr(l, "Normal", "Нормально")),
                            (Level::Hard, tr(l, "Hard", "Сложно")),
                            (Level::Insane, tr(l, "Insane", "Жесть")),
                            (Level::Expert, tr(l, "Expert", "Эксперт")),
                            (Level::Master, tr(l, "Master", "Мастер")),
                            (Level::Beyond, tr(l, "Beyond", "За гранью")),
                        ] {
                            let all = self.rhythm.stars.as_ref();
                            let stars = all.map_or(0., |s| s.2[v as usize]);
                            if button(ui, format!("{n}  ★ {stars}"), p, v == level).clicked() {
                                self.state.game.level = v;
                                self.save();
                            }
                        }
                    });
                }
                let best = *c.clone().best(level);
                let mut about = format!("{}: {}", tr(l, "Hits", "Ударов"), c.hits.len());
                if c.bpm > 0. {
                    about += &format!("  ·  {:.0} BPM", c.bpm);
                }
                if best > 0 {
                    about += &format!("  ·  {}: {best}", tr(l, "Best", "Рекорд"));
                }
                ui.horizontal_wrapped(|ui| {
                    if button(ui, tr(l, "Play", "Играть"), p, true).clicked() {
                        start = Some((Mode::Play, c.id));
                    }
                    label(ui, about, 14., p.soft);
                });
                if c.osu.is_some() {
                    ui.horizontal_wrapped(|ui| self.osu_line(ui, p, c));
                }
                self.rivals_line(ui, p, c, t);
            }
            let want = self.rhythm.stars.as_ref();
            let want = want.map_or(3., |s| s.2[self.state.game.level as usize]);
            self.maps_line(ui, p, t, want);
            self.club_trouble(ui, p);
            ui.horizontal_wrapped(|ui| {
                if !busy {
                    let name = tr(l, "Tap the tempo", "Настучать темп");
                    if button(ui, name, p, false)
                        .on_hover_text(tr(
                            l,
                            "Tap 8 beats, the app places the rest",
                            "Стукни 8 раз в такт, остальное приложение расставит само",
                        ))
                        .clicked()
                    {
                        start = Some((Mode::Tempo, 0));
                    }
                    let name = tr(l, "Record my rhythm", "Записать свой ритм");
                    if button(ui, name, p, false)
                        .on_hover_text(tr(
                            l,
                            "Tap through the track with any keys, several at once if you like",
                            "Стучи весь трек любыми клавишами, можно несколькими сразу",
                        ))
                        .clicked()
                    {
                        start = Some((Mode::Record, 0));
                    }
                }
                let fresh = |c: &&Chart| {
                    let named = c.osu.as_ref().is_none_or(|o| o.map > 0 && o.set > 0);
                    c.maker != Maker::Auto && c.shared.is_empty() && named
                };
                if let Some(c) = chosen.as_ref().filter(fresh).filter(|_| self.in_club()) {
                    let name = tr(l, "Share", "Поделиться");
                    let hint = tr(
                        l,
                        "Everybody will see the rhythm among the popular ones, without the music itself. Of a map from OSU only its name, its author and a link are shown",
                        "Ритм увидят все в популярных. Сама музыка никуда не уходит. Для карты из OSU там будут название, автор и ссылка",
                    );
                    if button(ui, name, p, false).on_hover_text(hint).clicked() {
                        self.share_chart(&c.clone(), t);
                    }
                }
                if let Some(c) = chosen
                    .as_ref()
                    .filter(|c| c.maker != Maker::Auto || !c.by.is_empty())
                {
                    let sure = self.rhythm.drop == Some(c.id);
                    let kin = atlas::relatives(&all, c).map(|x| x.id);
                    let kin: Vec<u64> = kin.chain([c.id]).collect();
                    let name = match sure {
                        true if kin.len() > 2 => {
                            tr(l, "Really delete all levels?", "Точно удалить все сложности?")
                        }
                        true => tr(l, "Really delete?", "Точно удалить?"),
                        false => tr(l, "Delete", "Удалить"),
                    };
                    if button(ui, name, p, false).clicked() {
                        if sure {
                            self.rhythm.charts.retain(|x| !kin.contains(&x.id));
                            kin.iter().for_each(|id| self.drop_ghosts(*id));
                            self.rhythm.chart = None;
                            self.save_charts();
                        }
                        self.rhythm.drop = (!sure).then_some(c.id);
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                let name = tr(l, "Hit sounds", "Звуки ударов");
                if switch(ui, "game-sounds", name, self.state.game.sounds, p) {
                    self.state.game.sounds = !self.state.game.sounds;
                    self.save();
                }
                if self.state.game.sounds {
                    let mut tried = false;
                    let worn = self.state.game.worn();
                    let ours = worn[dress::SOUNDS] == GLASS;
                    if button(ui, tr(l, "From the skin", "Из скина"), p, !ours).clicked() && ours
                    {
                        let circles = worn[dress::CIRCLES].clone();
                        let none = circles == GLASS;
                        self.state.game.skins = worn.clone();
                        self.state.game.skins[dress::SOUNDS] =
                            if none { FIRST_SKIN.into() } else { circles };
                        tried = true;
                    }
                    for (kit, name) in [
                        (Kit::Keys, tr(l, "Keyboard", "Клавиатура")),
                        (Kit::Red, tr(l, "Red switches", "Красные свитчи")),
                        (Kit::Blue, tr(l, "Blue switches", "Синие свитчи")),
                        (Kit::Brown, tr(l, "Brown switches", "Коричневые свитчи")),
                        (Kit::Black, tr(l, "Black switches", "Чёрные свитчи")),
                        (Kit::Soft, tr(l, "Soft drum", "Мягкий бас")),
                        (Kit::Wood, tr(l, "Wood", "Дерево")),
                    ] {
                        if button(ui, name, p, ours && self.state.game.kit == kit).clicked() {
                            self.state.game.skins = worn.clone();
                            self.state.game.skins[dress::SOUNDS] = GLASS.into();
                            self.state.game.kit = kit;
                            tried = true;
                        }
                    }
                    let loud = self.state.game.loud;
                    label(ui, tr(l, "Their volume", "Их громкость"), 14., p.soft);
                    for (n, by) in [("−", -10), ("+", 10)] {
                        if by > 0 {
                            label(ui, format!("{loud} %"), 14., p.text);
                        }
                        let name = if by > 0 {
                            tr(l, "Louder hits", "Удары громче")
                        } else {
                            tr(l, "Quieter hits", "Удары тише")
                        };
                        if button(ui, n, p, false).on_hover_text(name).clicked() {
                            self.state.game.loud = (loud as i32 + by).clamp(10, 100) as u8;
                            tried = true;
                        }
                    }
                    if tried {
                        self.save();
                        self.try_sound(ui.ctx());
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                let lag = self.state.game.lag;
                label(ui, tr(l, "Sound delay", "Задержка звука"), 14., p.soft);
                for (n, by) in [("−", -5), ("+", 5)] {
                    if by > 0 {
                        label(ui, format!("{lag} ms"), 14., p.text);
                    }
                    if button(ui, n, p, false).clicked() {
                        self.state.game.lag = (lag + by).clamp(-150, 300);
                        self.save();
                    }
                }
            });
        });
        if self.club.maps.get(&t.id).is_some_and(|m| !m.is_empty()) {
            let name = tr(l, "Shared for this track", "Общие ритмы для этого трека");
            pages::part(ui, p, name);
            self.map_rows(ui, p, &t.id);
        }
        if let Some((mode, chart)) = start {
            self.start_game(ui.ctx(), t, mode, chart);
        }
    }
    pub(super) fn knock(&self, look: Option<&Look>, grade: u8, key: u16) {
        let s = &self.state.game;
        let own = look.and_then(|k| {
            if grade == 3 {
                k.miss.clone()
            } else {
                k.hit.clone()
            }
        });
        match own {
            Some(sound) => self.engine.sound(sound, s.loud),
            None => self.engine.knock(grade, s.kit, key, s.loud),
        }
    }
    /// On the deck from its start. A stream is fetched now, so that it can start on time.
    fn lay_on(&self, t: &Track) {
        if cloud(t) {
            self.engine.prepare(t.clone());
        } else {
            self.engine.show(t.clone());
        }
    }
    pub(super) fn play_chart(&mut self, ctx: &egui::Context, t: &Track, chart: u64) {
        self.start_game(ctx, t, Mode::Play, chart);
    }
    /// Those who played these circles: the listener first, then friends by their points.
    fn rivals(&self, round: &Round, chart: u64, level: Level) -> Vec<&Ghost> {
        let print = ghost::print(&round.circles);
        let all = self.rhythm.ghosts.iter();
        let here = |g: &&Ghost| g.chart == chart && g.level == level && g.print == print;
        let mut all: Vec<&Ghost> = all.filter(here).collect();
        all.sort_by_key(|g| (!g.by.is_empty(), std::cmp::Reverse(g.score)));
        all
    }
    /// The one that was chosen, or the first there is.
    fn rival<'a>(&self, all: &[&'a Ghost]) -> Option<&'a Ghost> {
        let one = all.iter().find(|g| g.by == self.rhythm.rival);
        one.or(all.first()).copied()
    }
    fn level_for(&self, c: Option<&Chart>) -> Level {
        let own = self.state.game.level;
        c.and_then(|c| {
            c.levels()
                .iter()
                .find(|l| **l == own)
                .or(c.levels().first())
        })
        .copied()
        .unwrap_or(own)
    }
    fn shade(&self, round: &Round, chart: u64, level: Level) -> Option<Shade> {
        let on = self.state.game.ghost;
        let all = self.rivals(round, chart, level);
        Shade::new(self.rival(&all).filter(|_| on)?, round)
    }
    fn rivals_line(&mut self, ui: &mut egui::Ui, p: Palette, c: &Chart, t: &Track) {
        let l = self.state.lang;
        let level = self.level_for(Some(c));
        let circles = c.round(level);
        let all: Vec<Ghost> = self
            .rivals(&circles, c.id, level)
            .into_iter()
            .cloned()
            .collect();
        if all.is_empty() {
            return;
        }
        let on = self.state.game.ghost;
        let now = self
            .rival(&all.iter().collect::<Vec<_>>())
            .map(|g| g.by.clone());
        ui.horizontal_wrapped(|ui| {
            if switch(ui, "game-ghost", tr(l, "Ghost", "Призрак"), on, p) {
                self.state.game.ghost = !on;
                self.save();
            }
            for g in all.iter().filter(|_| on) {
                let who = if g.by.is_empty() {
                    tr(l, "My best", "Мой рекорд")
                } else {
                    &g.by
                };
                let name = format!("{who}: {}", g.score);
                if button(ui, name, p, now.as_ref() == Some(&g.by)).clicked() {
                    self.rhythm.rival = g.by.clone();
                }
            }
            if all.iter().any(|g| g.by.is_empty()) {
                let name = tr(l, "Challenge a friend", "Бросить вызов другу");
                if button(ui, name, p, self.rhythm.sending).clicked() {
                    self.rhythm.sending = !self.rhythm.sending;
                }
            }
        });
        let own = all.iter().find(|g| g.by.is_empty());
        let Some(g) = own.filter(|_| self.rhythm.sending) else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            label(ui, tr(l, "Send to", "Отправить"), 14., p.soft);
            let friends = self.club.talks.iter().filter(|t| !t.blocked).take(12);
            let friends: Vec<_> = friends.map(|t| t.with.clone()).collect();
            for f in &friends {
                if button(ui, &f.name, p, false).clicked() {
                    self.challenge_in_talk(&f.id, g, t);
                }
            }
            let hint = tr(
                l,
                "The file lands in the clipboard. Press Ctrl+V in any chat, your friend drops it on the window",
                "Файл окажется в буфере. Нажми Ctrl+V в любом чате, а друг перетащит его в окно",
            );
            let name = tr(l, "As a file", "Файлом");
            if button(ui, name, p, false).on_hover_text(hint).clicked() {
                self.rhythm.sending = false;
                self.send_ghost(g, t);
            }
            if friends.is_empty() {
                let text = tr(
                    l,
                    "Those you have written to will be here.",
                    "Здесь появятся те, с кем ты переписываешься.",
                );
                label(ui, text, 13., p.soft);
            }
        });
    }
    fn start_game(&mut self, ctx: &egui::Context, t: &Track, mode: Mode, chart: u64) {
        if self.in_room() {
            self.say(
                "Leave the session first: the others would hear the game stop and start.",
                "Сначала выйди из общего сеанса: игра останавливает и запускает музыку.",
            );
            return;
        }
        // Whoever plays has seen the choice of skins.
        self.state.game.styled = true;
        let on = self.rhythm.charts.iter().find(|c| c.id == chart);
        let level = self.level_for(on);
        let round = on.map(|c| c.round(level));
        let round = round.unwrap_or_else(|| Round::new(vec![], level));
        self.engine.alone();
        self.lay_on(t);
        let (now, full) = ctx.input(|i| (i.time, i.viewport().fullscreen == Some(true)));
        if !full {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
        let since = unix_ms();
        self.tell_round(t, since);
        self.game = Some(Box::new(Game {
            shade: self
                .shade(&round, chart, level)
                .filter(|_| mode == Mode::Play),
            run: Run::default(),
            since,
            mode,
            stage: Stage::Run,
            chart,
            level,
            round,
            lyrics: self
                .words_of(t)
                .map(|w| timed_lines(&w))
                .unwrap_or_default(),
            track: t.clone(),
            ms: -LEAD,
            last: now,
            started: false,
            woke: now,
            fingers: Fingers::start(self.window),
            keys: vec![],
            taps: vec![],
            bursts: vec![],
            combo_at: 0.,
            frames: Default::default(),
            rate: (0., String::new()),
            record: false,
            was_full: full,
            dress: self.dress(ctx),
        }));
    }
    /// The card on Discord while the game is open.
    pub(super) fn tell_round(&self, t: &Track, since: u64) {
        self.discord.round(Some(ghoulcloud::presence::Round {
            title: t.title.clone(),
            artist: self.artist(t).to_owned(),
            cover_url: t.cover_url.clone(),
            link: match &t.source {
                Source::SoundCloud(url) => Some(url.clone()),
                _ => None,
            },
            started_ms: since,
            rank: self.club.rank.as_ref().map(|r| r.line()),
        }));
    }
    /// Without a word to the deck: it is not ours any more.
    pub(super) fn drop_game(&mut self, ctx: &egui::Context) {
        let Some(g) = self.game.take() else { return };
        self.discord.round(None);
        if !g.was_full {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
    }
    fn leave_game(&mut self, ctx: &egui::Context) {
        let Some(g) = self.game.take() else { return };
        self.discord.round(None);
        self.engine.pause();
        if !g.was_full {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        // The deck goes on with the listener's own list.
        self.send_plan();
    }
    /// The recording is over: make a chart of it.
    fn keep_recording(&mut self, g: &Game) {
        let ear = self.rhythm.ears.iter().find(|(id, _)| *id == g.track.id);
        let ear = ear.map(|(_, e)| e.clone());
        let l = self.state.lang;
        let of = cloud(&g.track).then(|| Box::new(g.track.clone()));
        let (maker, bpm, hits) = if g.mode == Mode::Tempo {
            let taps: Vec<u32> = g.taps.iter().map(|t| t.0).collect();
            let found = if of.is_some() {
                let wave = self.social.waves.get(&g.track.id).cloned().flatten();
                let length = self.deck.length.map(|n| n.as_millis() as u32);
                let length = length.or(g.track.seconds.map(|s| s as u32 * 1000));
                rhythm::steady(
                    &taps,
                    length.unwrap_or_default(),
                    wave.as_ref().map(|w| &w[..]),
                )
            } else {
                ear.and_then(|e| e.follow(&taps))
            };
            let Some((bpm, hits)) = found else {
                self.rhythm.trouble = tr(
                    l,
                    "The tempo could not be made out. Tap evenly, once a beat.",
                    "Темп не разобрать. Стучи ровно, один раз на удар.",
                )
                .into();
                return;
            };
            (Maker::Tempo, bpm, hits)
        } else {
            let mut hits: Vec<Hit> = rhythm::recorded(&g.taps);
            if let Some(e) = &ear {
                for h in &mut hits {
                    h.ms = e.settle(h.ms);
                }
                hits.dedup_by_key(|h| h.ms);
                hits.sort_by_key(|h| h.ms);
            }
            (Maker::Own, 0., hits)
        };
        if hits.len() < 4 {
            self.rhythm.trouble = tr(
                l,
                "Too few taps for a rhythm.",
                "Слишком мало ударов для ритма.",
            )
            .into();
            return;
        }
        let id = unix_ms();
        self.rhythm.trouble.clear();
        self.rhythm.charts.push(Chart {
            id,
            track: g.track.id.clone(),
            title: g.track.title.clone(),
            artist: g.track.artist.clone(),
            maker,
            bpm,
            hits,
            of,
            ..Chart::default()
        });
        self.rhythm.chart = Some(id);
        self.save_charts();
    }
    /// The whole window while a round runs.
    pub(super) fn game_screen(&mut self, ctx: &egui::Context) -> bool {
        let Some(mut g) = self.game.take() else {
            return false;
        };
        let (now, focused) = ctx.input(|i| (i.time, i.focused));
        let own = self.palette(now);
        let p = self.adapted(now).unwrap_or(own);
        let lag = self.state.game.lag as f64;
        g.sync(now, &self.deck, lag);
        if g.stage == Stage::Run && !g.started && g.ms + lag >= 0. {
            g.started = true;
            g.woke = now;
            self.engine.play();
        }
        let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let mut leave = false;
        let mut finish = false;
        if escape || !focused && g.stage == Stage::Run {
            match g.stage {
                Stage::Run if g.mode != Mode::Play && escape => finish = true,
                Stage::Run => {
                    g.stage = Stage::Pause;
                    self.engine.pause();
                }
                Stage::Pause | Stage::Over => leave = escape,
            }
        }
        // The track is at its end.
        let silent = !self.deck.playing && !self.deck.loading;
        // The stream did not come. The deck has already said why.
        if !g.started && cloud(&g.track) && now - g.woke > 2. && silent && !self.deck.ready {
            leave = true;
        }
        if g.stage == Stage::Run && g.started && now - g.woke > 1.2 && silent {
            match g.mode {
                Mode::Play => g.stage = Stage::Over,
                _ => finish = true,
            }
        }
        let mut knocks: Vec<(u8, u16)> = vec![];
        egui::CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                let view = ui.max_rect();
                let field = Field::of(view);
                let taps = g.fingers.take(ctx);
                #[cfg(feature = "puppet")]
                let taps = robot(&g, field, taps);
                if g.stage == Stage::Run {
                    self.play_taps(&mut g, field, now, &taps, &mut knocks);
                    if let Some(at) = ctx.input(|i| i.pointer.latest_pos()) {
                        let (ms, at) = (g.ms, field.back(at));
                        g.run.see(ms, at);
                    }
                    if let Some(s) = &mut g.shade {
                        s.step(g.ms);
                    }
                }
                let paint = ui.painter().clone();
                wallpaper(&paint, view, p);
                // Darker than the desk: only the circles should call.
                paint.rect_filled(view, 0, alpha(p.bg, 120));
                if lens::ready() {
                    paint.add(lens::scene(view));
                }
                self.words_behind(&paint, view, &g, p);
                match g.mode {
                    Mode::Play => draw_round(ctx, &paint, field, &g, now, p),
                    _ => self.draw_recording(&paint, view, &g, now, p),
                }
                self.draw_counters(&paint, view, &g, now, p);
                if let Some(s) = g.shade.as_ref().filter(|_| g.stage != Stage::Over) {
                    draw_shade(&paint, field, s, g.ms, p);
                }
                if g.stage == Stage::Run {
                    dress::cursor(ctx, &paint, &g.dress, view);
                }
                match g.stage {
                    Stage::Run => {}
                    Stage::Pause => leave |= self.pause_card(ui, view, &mut g, now, p),
                    Stage::Over => leave |= self.result_card(ui, view, &mut g, now, p),
                }
            });
        if self.state.game.sounds {
            for (grade, key) in knocks {
                self.knock(g.dress[SOUNDS].as_deref(), grade, key);
            }
        }
        if g.mode == Mode::Tempo && g.taps.len() >= TAPS && g.stage == Stage::Run {
            finish = true;
        }
        if g.mode == Mode::Play && g.stage == Stage::Run && g.round.over() && g.started {
            let end = g.round.circles.last().map_or(0., |c| c.ms as f64);
            if g.ms > end + 1600. {
                g.stage = Stage::Over;
                self.engine.pause();
            }
        }
        if g.stage == Stage::Over && !g.record && g.mode == Mode::Play {
            g.record = true;
            let shared = self.rhythm.charts.iter().find(|c| c.id == g.chart);
            let shared = shared.map(|c| c.shared.clone()).unwrap_or_default();
            self.count_play(&shared);
            if let Some(c) = self.rhythm.charts.iter_mut().find(|c| c.id == g.chart) {
                c.played += 1;
                let best = c.best(g.level);
                *best = g.round.score.max(*best);
            }
            self.save_charts();
            self.send_score(&g);
            let mut own = self.rivals(&g.round, g.chart, g.level).into_iter();
            let own = own.find(|x| x.by.is_empty()).map_or(0, |x| x.score);
            if g.round.score > own {
                self.keep_ghost(g.run.ghost(g.chart, g.level, &g.round));
            }
        }
        if finish {
            self.keep_recording(&g);
            leave = true;
        }
        if g.stage == Stage::Run {
            ctx.request_repaint();
        }
        self.game = Some(g);
        if leave {
            self.leave_game(ctx);
        }
        true
    }
    fn play_taps(
        &mut self,
        g: &mut Game,
        field: Field,
        now: f64,
        taps: &[Tap],
        knocks: &mut Vec<(u8, u16)>,
    ) {
        for t in taps {
            let ms = g.ms - t.ago as f64;
            g.count(t.key, now);
            if g.mode != Mode::Play {
                if g.started && ms >= 0. {
                    g.taps.push((ms as u32, t.key));
                    g.combo_at = now;
                    knocks.push((1, t.key));
                }
                continue;
            }
            let (x, y) = ghost::snap(field.back(t.at));
            let hit = g.round.press(ms as i64, t.key, x, y);
            if hit.is_some() {
                g.run.tap(ms as i64, t.key, (x, y));
            }
            match hit {
                Some((i, Some(grade))) => {
                    g.combo_at = now;
                    knocks.push((grade as u8, t.key));
                    let at = field.at(&g.round.circles[i]);
                    g.bursts.push(Burst {
                        at,
                        born: now,
                        circle: i,
                        grade,
                    });
                }
                Some((_, None)) => knocks.push((2, t.key)),
                None => {}
            }
        }
        if g.mode == Mode::Play {
            let before = g.round.combo;
            let missed = g.round.pass(g.ms as i64);
            if !missed.is_empty() && before >= 10 {
                knocks.push((3, 0));
            }
            for i in missed {
                let at = field.at(&g.round.circles[i]);
                g.bursts.push(Burst {
                    at,
                    born: now,
                    circle: i,
                    grade: Grade::Miss,
                });
            }
        }
        g.bursts.retain(|b| now - b.born < 0.6);
    }
    /// The words of the song, large and faint, behind everything.
    fn words_behind(&self, paint: &Painter, view: Rect, g: &Game, p: Palette) {
        let now = g.ms.max(0.) as u32;
        let Some((at, line)) = g.lyrics.iter().rev().find(|(ms, _)| *ms <= now) else {
            return;
        };
        let age = (now - at) as f32 / 1000.;
        let seen = (age / 0.25).min(1.) * (1. - ((age - 7.) / 1.5).clamp(0., 1.));
        let r = Rect::from_center_size(view.center(), vec2(view.width() * 0.9, 90.));
        let c = alpha(p.text, (70. * seen) as u8);
        fit(paint, r, line, 46., 700, c, Align2::CENTER_CENTER);
    }
    fn draw_counters(&self, paint: &Painter, view: Rect, g: &Game, now: f64, p: Palette) {
        let l = self.state.lang;
        // How far the track is.
        let whole = self.deck.length.map_or(1., |n| n.as_secs_f64() * 1000.);
        let part = (g.ms / whole).clamp(0., 1.) as f32;
        let bar = Rect::from_min_size(view.min, vec2(view.width() * part, 3.));
        paint.rect_filled(bar, 0, p.accent);
        let (left, right) = (Align2::LEFT_CENTER, Align2::RIGHT_CENTER);
        let name = Rect::from_min_size(view.min + vec2(26., 16.), vec2(view.width() * 0.45, 24.));
        fit(paint, name, &g.track.title, 16., 600, p.text, left);
        let below = name.translate(vec2(0., 22.));
        fit(paint, below, self.artist(&g.track), 13., 500, p.soft, left);
        if g.mode == Mode::Play {
            let top = Rect::from_min_max(
                pos2(view.right() - 330., view.top() + 14.),
                pos2(view.right() - 26., view.top() + 46.),
            );
            let score = format!("{:07}", g.round.score);
            fit(paint, top, &score, 28., 700, p.text, right);
            let acc = format!("{:.2} %", g.round.accuracy() * 100.);
            let below = top.translate(vec2(0., 28.));
            fit(paint, below, &acc, 16., 600, p.soft, right);
            if let Some(s) = &g.shade {
                let ahead = g.round.score as i64 - s.round.score as i64;
                let who = if s.by.is_empty() {
                    tr(l, "ghost", "призрак")
                } else {
                    &s.by
                };
                let ink = if ahead < 0 { p.soft } else { p.accent };
                let r = below.translate(vec2(0., 26.));
                fit(paint, r, &format!("{who}  {ahead:+}"), 16., 700, ink, right);
            }
            if g.round.combo > 1 {
                let jump = 1. + 0.22 * (1. - ((now - g.combo_at) / 0.16).clamp(0., 1.)) as f32;
                let r = Rect::from_min_size(
                    pos2(view.left() + 26., view.bottom() - 76.),
                    vec2(260., 56.),
                );
                let text = format!("{}×", g.round.combo);
                fit(paint, r, &text, 38. * jump, 700, p.text, left);
            }
        }
        let r = Rect::from_min_max(
            pos2(view.right() - 300., view.bottom() - 26.),
            pos2(view.right() - 26., view.bottom() - 8.),
        );
        fit(paint, r, &g.rate.1, 12.5, 600, p.soft, right);
        // Every key that was used, and how often.
        let mut x = view.right() - 26.;
        for k in g.keys.iter().rev().take(10) {
            let lit = (1. - (now - k.last) / 0.16).clamp(0., 1.) as f32;
            let r = Rect::from_min_size(
                pos2(x - 58., view.bottom() - 84. + 3. * lit),
                vec2(58., 50.),
            );
            paint.rect_filled(r, 13, mix(alpha(p.card, 235), p.accent, lit * 0.8));
            let ink = mix(p.text, p.on, lit);
            let middle = Align2::CENTER_CENTER;
            let (a, b) = (
                r.with_max_y(r.center().y + 1.),
                r.with_min_y(r.center().y - 1.),
            );
            fit(paint, a, &key_name(l, k.key), 12.5, 600, ink, middle);
            fit(paint, b, &k.count.to_string(), 15., 700, ink, middle);
            x -= 64.;
        }
        if g.ms < 0. && g.stage == Stage::Run && g.mode == Mode::Play {
            let text = tr(
                l,
                "Aim with the mouse, hit with a button or any key. Esc: pause",
                "Наводись мышкой, бей кнопкой мыши или любой клавишей. Esc: пауза",
            );
            let r = Rect::from_center_size(
                pos2(view.center().x, view.bottom() - 50.),
                vec2(view.width() * 0.6, 26.),
            );
            let waits = cloud(&g.track) && g.ms > -560. && !self.deck.ready;
            let text = if waits {
                tr(l, "Loading…", "Загружаю…")
            } else {
                text
            };
            fit(paint, r, text, 15., 500, p.soft, Align2::CENTER_CENTER);
        }
    }
    fn draw_recording(&self, paint: &Painter, view: Rect, g: &Game, now: f64, p: Palette) {
        let l = self.state.lang;
        let c = view.center();
        let hit = (1. - (now - g.combo_at) / 0.28).clamp(0., 1.) as f32;
        paint.circle_filled(c, 86. + 10. * hit, alpha(p.hot, (40. + 120. * hit) as u8));
        paint.circle_stroke(c, 86. + 10. * hit, Stroke::new(4. + 2. * hit, p.accent));
        if hit > 0. {
            let r = 96. + 70. * (1. - hit);
            paint.circle_stroke(
                c,
                r,
                Stroke::new(3. * hit, alpha(p.accent, (200. * hit) as u8)),
            );
        }
        let middle = Align2::CENTER_CENTER;
        let r = Rect::from_center_size(c, vec2(160., 60.));
        let tempo = g.mode == Mode::Tempo;
        let count = if g.ms < 0. {
            format!("{}", (-g.ms / 1000.).ceil() as i32)
        } else if tempo {
            format!("{}/{TAPS}", g.taps.len().min(TAPS))
        } else {
            g.taps.len().to_string()
        };
        fit(paint, r, &count, 44., 700, p.text, middle);
        let (what, how) = if tempo {
            (
                tr(l, "Tap on every beat", "Стучи на каждый удар"),
                tr(
                    l,
                    "8 even taps with any key. Wait for the beat if the track starts quietly. Esc: stop",
                    "8 ровных ударов любой клавишей. Если трек начинается тихо, дождись бита. Esc: закончить",
                ),
            )
        } else {
            (
                tr(l, "Tap the rhythm you hear", "Стучи ритм, который слышишь"),
                tr(
                    l,
                    "Any keys, several at once make one circle for several keys. Esc: finish and keep it",
                    "Любые клавиши. Несколько сразу станут одним кружочком на несколько кнопок. Esc: закончить и сохранить",
                ),
            )
        };
        let r = Rect::from_center_size(c + vec2(0., 150.), vec2(view.width() * 0.8, 34.));
        fit(paint, r, what, 24., 700, p.text, middle);
        let r = r.translate(vec2(0., 34.));
        fit(paint, r, how, 15., 500, p.soft, middle);
    }
    fn pause_card(
        &mut self,
        ui: &mut egui::Ui,
        view: Rect,
        g: &mut Game,
        now: f64,
        p: Palette,
    ) -> bool {
        let l = self.state.lang;
        let mut leave = false;
        let r = Rect::from_center_size(view.center(), vec2(430., 120.));
        surface(ui.painter(), r, p, Surface::Slab);
        zone(ui, r.shrink2(vec2(24., 18.)), "game-pause", |ui| {
            label(ui, tr(l, "Pause", "Пауза"), 24., p.text);
            ui.horizontal(|ui| {
                if button(ui, tr(l, "Go on", "Продолжить"), p, true).clicked() {
                    g.stage = Stage::Run;
                    g.last = now;
                    // Presses on this card are not part of the round.
                    g.fingers.take(ui.ctx());
                    if g.started {
                        g.woke = now;
                        self.engine.play();
                    }
                }
                if button(ui, tr(l, "Again", "Заново"), p, false).clicked() {
                    self.again(g, now, ui.ctx());
                }
                leave = button(ui, tr(l, "Leave", "Выйти"), p, false).clicked();
            });
        });
        leave
    }
    fn again(&mut self, g: &mut Game, now: f64, ctx: &egui::Context) {
        self.lay_on(&g.track);
        g.woke = now;
        g.round = g.round.fresh();
        g.stage = Stage::Run;
        (g.ms, g.last, g.started, g.record) = (-LEAD, now, false, false);
        g.keys.clear();
        g.taps.clear();
        g.bursts.clear();
        g.run = Run::default();
        // The last round may have made a better one.
        g.shade = self.shade(&g.round, g.chart, g.level);
        g.fingers.take(ctx);
    }
    fn result_card(
        &mut self,
        ui: &mut egui::Ui,
        view: Rect,
        g: &mut Game,
        now: f64,
        p: Palette,
    ) -> bool {
        let l = self.state.lang;
        let mut leave = false;
        let r = Rect::from_center_size(view.center(), vec2(640., 310.));
        surface(ui.painter(), r, p, Surface::Slab);
        let mark = Rect::from_min_size(r.min + vec2(24., 30.), vec2(150., 130.));
        let rank = g.round.rank();
        let middle = Align2::CENTER_CENTER;
        fit(ui.painter(), mark, rank, 104., 700, p.accent, middle);
        let rest = Rect::from_min_max(
            pos2(mark.right() + 16., r.top() + 22.),
            r.max - vec2(24., 18.),
        );
        zone(ui, rest, "game-over", |ui| {
            label(ui, format!("{:07}", g.round.score), 30., p.text);
            let best = self.rhythm.charts.iter().find(|c| c.id == g.chart);
            if best.is_some_and(|c| *c.clone().best(g.level) == g.round.score && g.round.score > 0)
            {
                label(
                    ui,
                    tr(l, "Your best here", "Твой рекорд здесь"),
                    14.,
                    p.accent,
                );
            }
            let line = format!(
                "{:.2} %  ·  {}: {}×",
                g.round.accuracy() * 100.,
                tr(l, "longest", "серия"),
                g.round.longest
            );
            label(ui, line, 16., p.text);
            if let Some(s) = &g.shade {
                let ahead = g.round.score as i64 - s.score as i64;
                let who = if s.by.is_empty() {
                    tr(l, "Your ghost", "Твой призрак")
                } else {
                    &s.by
                };
                let end = match ahead {
                    1.. => format!("{} +{ahead}", tr(l, "beaten,", "побеждён,")),
                    0 => tr(l, "a draw", "ничья").into(),
                    _ => format!("{} {}", tr(l, "is ahead by", "впереди на"), -ahead),
                };
                let ink = if ahead > 0 { p.accent } else { p.soft };
                label(ui, format!("{who}: {}, {end}", s.score), 14.5, ink);
            }
            self.gain_line(ui, p);
            let [a, b, c, d] = g.round.counts;
            let line = format!(
                "{}: {a}  ·  {}: {b}  ·  {}: {c}  ·  {}: {d}",
                tr(l, "great", "точно"),
                tr(l, "good", "хорошо"),
                tr(l, "late", "неточно"),
                tr(l, "missed", "пропущено"),
            );
            label(ui, line, 14., p.soft);
            if let Some(slip) = g.round.slip().filter(|s| s.abs() >= 12) {
                ui.horizontal_wrapped(|ui| {
                    let how = if slip > 0 {
                        tr(l, "late", "позже")
                    } else {
                        tr(l, "early", "раньше")
                    };
                    let text = format!(
                        "{} {} ms {how}",
                        tr(l, "You usually hit", "Обычно ты бьёшь на"),
                        slip.abs()
                    );
                    label(ui, text, 14., p.soft);
                    if button(ui, tr(l, "Adjust", "Подстроить"), p, false).clicked() {
                        self.state.game.lag = (self.state.game.lag + slip).clamp(-150, 300);
                        g.round.offs.clear();
                        self.save();
                    }
                });
            }
            ui.add_space(6.);
            ui.horizontal(|ui| {
                if button(ui, tr(l, "Again", "Заново"), p, true).clicked() {
                    self.again(g, now, ui.ctx());
                }
                leave = button(ui, tr(l, "Leave", "Выйти"), p, false).clicked();
            });
        });
        leave
    }
}
/// The hand of the ghost with the way it just came, and a ring when it presses.
fn draw_shade(paint: &Painter, field: Field, s: &Shade, ms: f64, p: Palette) {
    if ms < 0. {
        return;
    }
    let at = |ms: f64| {
        let (x, y) = s.place(ms);
        field.from + vec2(x, y) * field.k
    };
    let size = 9. * field.k.clamp(1., 2.);
    for i in (1..12).rev() {
        let old = 1. - i as f32 / 12.;
        let c = alpha(p.text, (60. * old) as u8);
        paint.circle_filled(at(ms - i as f64 * 16.), size * (0.3 + 0.5 * old), c);
    }
    let now = at(ms);
    let press = (1. - (ms - s.hit) / 160.).clamp(0., 1.) as f32;
    paint.circle_filled(now, size, alpha(p.text, 70));
    paint.circle_stroke(now, size, Stroke::new(2_f32, alpha(p.text, 150)));
    if press > 0. {
        let c = alpha(p.text, (150. * press) as u8);
        paint.circle_stroke(now, size * (2.2 - press), Stroke::new(2_f32, c));
    }
}
/// For pictures and measurements: a hand that is a little off, now and then not there at all.
#[cfg(feature = "puppet")]
fn robot(g: &Game, field: Field, mut taps: Vec<Tap>) -> Vec<Tap> {
    if g.mode != Mode::Play || g.stage != Stage::Run {
        return taps;
    }
    for (i, c) in g.round.circles.iter().enumerate() {
        let due = c.ms as f64 + (i * 37 % 60) as f64 - 20.;
        if g.round.done[i].is_none() && i % 19 != 18 && g.ms >= due && g.ms < due + 90. {
            for k in 0..c.keys as u16 {
                taps.push(Tap {
                    key: [90, 88, 1, 2, 67, 72, 74, 75]
                        [(i + k as usize) % 4 + (k as usize / 4) * 4],
                    ago: 0.,
                    at: field.at(c),
                });
            }
        }
    }
    taps
}
fn draw_round(ctx: &egui::Context, paint: &Painter, field: Field, g: &Game, now: f64, p: Palette) {
    let approach = g.round.approach as f64;
    let radius = g.round.radius * field.k;
    let seen: Vec<(usize, &Circle)> = g
        .round
        .circles
        .iter()
        .enumerate()
        .skip_while(|(i, _)| g.round.done[*i].is_some())
        .take_while(|(_, c)| c.ms as f64 <= g.ms + approach)
        .collect();
    let light = |c: &Circle| {
        let age = (g.ms - (c.ms as f64 - approach)) / (approach * 0.35);
        age.clamp(0., 1.) as f32
    };
    // The way of the hand: a line that draws itself to the next circle.
    for w in seen.windows(2) {
        let ((_, a), (_, b)) = (w[0], w[1]);
        if b.number == 1 {
            continue;
        }
        let (from, to) = (field.at(a), field.at(b));
        let way = to - from;
        let far = way.length();
        if far < radius * 2.2 {
            continue;
        }
        let dir = way / far;
        let (s, e) = (from + dir * radius * 1.12, to - dir * radius * 1.12);
        let k = light(b);
        let e = s + (e - s) * k;
        paint.line_segment([s, e], Stroke::new(3_f32, alpha(p.soft, (170. * k) as u8)));
    }

    // The next one lies on top.
    for (i, c) in seen.iter().rev() {
        if g.round.done[*i].is_some() {
            continue;
        }
        let (at, k) = (field.at(c), light(c));
        let left = ((c.ms as f64 - g.ms) / approach).clamp(0., 1.) as f32;
        let body = Rect::from_center_size(at, Vec2::splat(radius * 2.));
        let drawn = Drawn {
            at,
            radius,
            light: k,
            number: c.number,
            phrase: phrase(&g.round.circles, *i),
        };
        let dressed = dress::circle(paint, &g.dress, &drawn, p);
        if dressed {
        } else if lens::ready() {
            let glass = Glass {
                radius,
                tint: p.accent,
                tint_to: p.hot,
                tilt: 90.,
                dye: 0.62,
                bezel: radius * 0.42,
                bend: radius * 0.5,
                shine: 1.3,
                shadow: [0.35, 12., 4.],
                hand: 0.,
                opacity: k,
                ..piece(body, p, Surface::Card)
            };
            paint.add(lens::glass(ctx, glass));
        } else {
            paint.circle_filled(at, radius, alpha(p.hot, (190. * k) as u8));
            let edge = Stroke::new(3_f32, alpha(p.text, (235. * k) as u8));
            paint.circle_stroke(at, radius - 1.5, edge);
        }
        let ink = if dressed { C::WHITE } else { p.on };
        let ink = alpha(ink, (255. * k) as u8);
        let r = Rect::from_center_size(at, vec2(radius * 1.8, radius * 1.1));
        let middle = Align2::CENTER_CENTER;
        if !dressed {
            dress::number(paint, &g.dress, &drawn, ink);
        }
        if c.keys > 1 {
            let r = r.translate(vec2(0., radius * 0.58));
            let text = format!("×{}", c.keys);
            fit(paint, r, &text, radius * 0.36, 700, ink, middle);
        }
        let ring = radius * (1. + 2.4 * left);
        if !dress::approach(paint, &g.dress, &drawn, ring, p) {
            let color = alpha(p.accent, (220. * k) as u8);
            paint.circle_stroke(at, ring, Stroke::new((1.6 * field.k).max(2.5), color));
        }
    }
    for b in &g.bursts {
        let t = ((now - b.born) / 0.42) as f32;
        if t >= 1. {
            continue;
        }
        let (c, fade) = (grade_color(b.grade, p), (1. - t).powi(2));
        // A hit circle of a skin grows and fades, as in OSU.
        let grown = (t * 1.75).min(1.);
        let drawn = Drawn {
            at: b.at,
            radius: radius * (1. + 0.4 * grown * (2. - grown)),
            light: 1. - grown,
            number: g.round.circles[b.circle].number,
            phrase: phrase(&g.round.circles, b.circle),
        };
        let dressed = b.grade != Grade::Miss && dress::circle(paint, &g.dress, &drawn, p);
        let shown = dress::burst(paint, &g.dress, b.at, radius, b.grade, t);
        if shown && b.grade == Grade::Miss || dressed && (shown || b.grade == Grade::Great) {
            continue;
        }
        if b.grade == Grade::Miss {
            let s = radius * 0.34;
            let pen = Stroke::new(5. * (1. - t * 0.5), alpha(c, (230. * fade) as u8));
            let d = vec2(0., 14. * t);
            for v in [vec2(s, s), vec2(s, -s)] {
                paint.add(Shape::line_segment([b.at - v + d, b.at + v + d], pen));
            }
            continue;
        }
        let out = 1. - (1. - t).powi(3);
        let pen = Stroke::new(6. * (1. - t), alpha(c, (240. * fade) as u8));
        paint.circle_stroke(b.at, radius * (1. + 0.55 * out), pen);
        paint.circle_filled(
            b.at,
            radius * (1. - out * 0.4),
            alpha(c, (90. * fade) as u8),
        );
        // A few sparks, more for a good hit.
        let sparks = if b.grade == Grade::Great { 8 } else { 5 };
        for i in 0..sparks {
            let a = i as f32 / sparks as f32 * std::f32::consts::TAU + b.at.x;
            let v = vec2(a.cos(), a.sin());
            let at = b.at + v * radius * (0.9 + 0.95 * out);
            paint.circle_filled(at, 3.4 * (1. - t), alpha(c, (255. * fade) as u8));
        }
    }
}
