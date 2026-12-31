//! What listeners share: rhythms with marks and comments, stickers, private messages.
use super::*;
use egui::{pos2, vec2, Align2};
use ghoulcloud::club::{self, Answer, Letters, Map, Person, Say, Shelf, Song, Talk};
use ghoulcloud::club::{Gain, Place, Rank};
use ghoulcloud::rhythm::{Chart, Maker};
use serde_json::{json, Value};

/// A picture that becomes a sticker.
pub(super) struct Making {
    pub image: egui::ColorImage,
    pub view: egui::TextureHandle,
    /// The ground around the thing is taken away.
    pub cut: bool,
}
#[derive(Clone, Copy, Default, PartialEq)]
enum Sort {
    #[default]
    Plays,
    New,
    Rating,
    Hard,
    Maps,
}
impl Sort {
    fn name(self) -> &'static str {
        ["plays", "new", "rating", "hard", "maps"][self as usize]
    }
}
/// Where a chosen sticker goes.
#[derive(Clone, Copy, PartialEq)]
enum Post {
    Comment,
    Letter,
}
#[derive(Default)]
pub(super) struct Club {
    pub songs: Vec<Song>,
    songs_at: Option<f64>,
    find: String,
    genre: String,
    sort: Sort,
    genres: Vec<String>,
    more: bool,
    /// What the list was asked for, and what is wanted since when.
    asked_for: String,
    wanted: (String, f64),
    /// Shared rhythms by the track or the song they were asked for.
    pub maps: HashMap<String, Vec<Map>>,
    pub open: HashMap<String, Map>,
    pub says: HashMap<String, Vec<Say>>,
    draft: String,
    reply: Option<String>,
    anon: bool,
    /// Asked twice before something is deleted.
    drop: Option<String>,
    pub talks: Vec<Talk>,
    pub letters: Option<Letters>,
    letter: String,
    pub unread: u32,
    talks_at: f64,
    talk_at: f64,
    mail: u32,
    pub shelf: Shelf,
    pub shelf_loaded: bool,
    pub pictures: HashMap<String, Option<egui::TextureHandle>>,
    /// What others sent, as it came.
    pub raw: HashMap<String, Vec<u8>>,
    pub sent: HashSet<String>,
    picker: bool,
    pub making: Option<Making>,
    pub waiting: u32,
    trouble: String,
    pub rank: Option<Rank>,
    gain: Option<Gain>,
    /// The round is on its way to the server.
    pub counting: bool,
    top: Vec<Place>,
    top_at: Option<f64>,
    show: String,
    discord: String,
    /// Switched off for everybody by the owner.
    pub off: Vec<String>,
}
fn day(l: Language, now: u64, ms: u64) -> String {
    let ago = now.saturating_sub(ms) / 60_000;
    let ru = l == Language::Russian;
    match ago {
        0 => tr(l, "just now", "только что").into(),
        1..=59 if ru => format!("{ago} мин назад"),
        1..=59 => format!("{ago} min ago"),
        60..=1439 if ru => format!("{} ч назад", ago / 60),
        60..=1439 => format!("{} h ago", ago / 60),
        _ if ru => format!("{} дн назад", ago / 1440),
        _ => format!("{} d ago", ago / 1440),
    }
}
fn short(l: Language, m: &Map) -> String {
    let mut s = match m.maker {
        Maker::Auto => tr(l, "found by the app", "нашло приложение").to_owned(),
        Maker::Tempo => tr(l, "by tapped tempo", "по настуканному темпу").to_owned(),
        Maker::Own => tr(l, "tapped by hand", "настучан руками").to_owned(),
    };
    if let Some(o) = &m.osu {
        let by = tr(l, "a map of OSU by", "карта из OSU, автор");
        s = format!("{}  ·  {by} {}", o.version, o.creator);
    }
    if m.hard > 0. {
        s += &format!("  ·  ★ {}", m.hard);
    }
    if m.marks > 0 {
        s += &format!(
            "  ·  {} {:.1} ({})",
            tr(l, "rating", "оценка"),
            m.stars,
            m.marks
        );
    }
    s + &format!(
        "  ·  {}: {}  ·  {}: {}  ·  {}: {}",
        tr(l, "likes", "лайков"),
        m.likes,
        tr(l, "played", "сыграно"),
        m.plays,
        tr(l, "comments", "комментариев"),
        m.says
    )
}
impl App {
    pub(super) fn in_club(&self) -> bool {
        self.account_data.is_some() && self.account.as_ref().is_some_and(|s| s.by_server())
    }
    fn club_answer(&mut self, r: Result<Value, String>) -> Option<Answer> {
        self.club.waiting = self.club.waiting.saturating_sub(1);
        let r = r.and_then(|v| {
            serde_json::from_value(v)
                .map_err(|_| "The sign-in server answered with an error".to_string())
        });
        match r {
            Ok(a) => {
                self.club.trouble.clear();
                Some(a)
            }
            Err(e) => {
                self.club.trouble = words(self.state.lang, &e);
                None
            }
        }
    }
    fn club_ask(&mut self, body: Value, then: impl FnOnce(&mut App, Answer) + Send + 'static) {
        self.club.waiting += 1;
        self.club_call(body, move |a: &mut App, r| {
            if let Some(x) = a.club_answer(r) {
                then(a, x);
            }
        });
    }
    /// Once per frame while the window is seen: is there mail?
    pub(super) fn follow_club(&mut self, now: f64, ctx: &egui::Context) {
        if !self.in_club() {
            return;
        }
        let rang = std::mem::replace(&mut self.club.mail, self.together.mail) != self.together.mail;
        if rang || now - self.club.talks_at > 90. || self.club.talks_at == 0. {
            self.club.talks_at = now.max(0.001);
            self.ask_talks(ctx.clone());
        }
        if let Page::Talk(with) = &self.page {
            // An open conversation is looked at more often, as long as somebody looks at it.
            let every = if ctx.input(|i| i.focused) { 20. } else { 60. };
            if rang || now - self.club.talk_at > every {
                let with = with.clone();
                self.club.talk_at = now;
                self.ask_talk_with(&with);
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64(every));
            }
        }
    }
    fn ask_talks(&mut self, ctx: egui::Context) {
        self.club_call(json!({ "op": "talks" }), move |a: &mut App, r| {
            // Asked in the background: a lost network is told elsewhere.
            let Ok(Ok(x)) = r.map(serde_json::from_value::<Answer>) else {
                return;
            };
            let unread = x.talks.iter().filter(|t| t.unread > 0 && !t.blocked);
            let unread = unread.count() as u32;
            if unread > a.club.unread && !ctx.input(|i| i.focused) {
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                    egui::UserAttentionType::Informational,
                ));
            }
            a.club.unread = unread;
            a.club.talks = x.talks;
            a.club.off = x.off;
            a.club.rank = x.rank;
        });
    }
    /// Only the owner can: a part of the app is off or on for everybody within two minutes.
    pub(super) fn switch_for_all(&mut self, what: &str, on: bool) {
        let body = json!({ "op": "switch", "what": what, "on": on });
        self.club_ask(body, |a, x| a.club.off = x.off);
    }
    fn ask_talk_with(&mut self, with: &str) {
        let body = json!({ "op": "talk", "with": with });
        self.club_call(body, |a: &mut App, r| a.letters_came(r));
    }
    fn letters_came(&mut self, r: Result<Value, String>) {
        match r.map(serde_json::from_value::<Letters>) {
            Ok(Ok(x)) => {
                for t in &mut self.club.talks {
                    if t.with.id == x.with.id {
                        t.unread = 0;
                    }
                }
                self.club.unread = self.club.talks.iter().filter(|t| t.unread > 0).count() as u32;
                self.club.letters = Some(x);
                self.club.trouble.clear();
            }
            Ok(Err(_)) => {}
            Err(e) => self.club.trouble = words(self.state.lang, &e),
        }
    }
    // ------------------------------------------------------------ rhythms
    /// The tracks people make rhythms for.
    pub(super) fn popular(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        if !self.in_club() {
            let text = tr(
                l,
                "Sign in to see what others made.",
                "Войди в аккаунт, чтобы видеть чужие ритмы.",
            );
            pages::empty(ui, p, text, "");
            self.sign_in(ui, p, true);
            return;
        }
        let now = ui.input(|i| i.time);
        let hint = tr(l, "Track or artist", "Трек или исполнитель");
        field(
            ui,
            "popular-search",
            &mut self.club.find,
            hint,
            p,
            420.,
            false,
        );
        ui.horizontal_wrapped(|ui| {
            for (sort, name) in [
                (Sort::Plays, tr(l, "Most played", "Чаще играют")),
                (Sort::New, tr(l, "New", "Новые")),
                (Sort::Rating, tr(l, "Best rated", "Лучшие")),
                (Sort::Hard, tr(l, "Hardest", "Сложные")),
                (Sort::Maps, tr(l, "Most rhythms", "Больше ритмов")),
            ] {
                if button(ui, name, p, self.club.sort == sort).clicked() {
                    self.club.sort = sort;
                }
            }
        });
        if !self.club.genres.is_empty() {
            ui.horizontal_wrapped(|ui| {
                label(ui, tr(l, "Genre", "Жанр"), 14., p.soft);
                for g in self.club.genres.clone() {
                    let on = self.club.genre == g;
                    if button(ui, &g, p, on).clicked() {
                        self.club.genre = if on { String::new() } else { g };
                    }
                }
            });
        }
        let c = &mut self.club;
        let want = format!("{}\n{}\n{}", c.sort.name(), c.genre, c.find.trim());
        if c.wanted.0 != want {
            c.wanted = (want.clone(), now);
        }
        // Asked when the typing rests, and again after a minute.
        let rests = now - c.wanted.1 > 0.4 || c.asked_for.is_empty();
        if c.asked_for != want && !rests {
            ui.ctx().request_repaint_after(Duration::from_millis(420));
        } else if c.asked_for != want || c.songs_at.is_none_or(|t| now - t > 60.) {
            c.asked_for = want;
            c.songs_at = Some(now);
            self.ask_songs(0);
        }
        self.club_trouble(ui, p);
        let songs = self.club.songs.clone();
        if songs.is_empty() && self.club.waiting == 0 {
            let text = tr(
                l,
                "Nobody has shared a rhythm yet.",
                "Ритмами пока никто не поделился.",
            );
            let more = tr(
                l,
                "Be the first: record one for your track and press Share.",
                "Будь первым: запиши ритм для своего трека и нажми «Поделиться».",
            );
            if self.club.find.trim().is_empty() && self.club.genre.is_empty() {
                pages::empty(ui, p, text, more);
            } else {
                label(
                    ui,
                    tr(l, "Nothing found.", "Ничего не нашлось."),
                    15.,
                    p.soft,
                );
            }
        }
        for s in &songs {
            let mut about = format!(
                "{}  ·  {}: {}  ·  {}: {}",
                s.artist,
                tr(l, "rhythms", "ритмов"),
                s.maps,
                tr(l, "played", "сыграно"),
                s.plays
            );
            if s.hard > 0. {
                about += &format!("  ·  ★ {}", s.hard);
            }
            if s.marks > 0 {
                about += &format!("  ·  {} {:.1}", tr(l, "rating", "оценка"), s.stars);
            }
            if !s.genre.is_empty() {
                about += &format!("  ·  {}", s.genre);
            }
            let open = self.club.maps.contains_key(&s.song);
            let face = plain_face(&format!("song:{}", s.song), &s.title);
            if self.line_row(ui, p, ("song", &s.song), &face, &s.title, &about, false) {
                if open {
                    self.club.maps.remove(&s.song);
                } else {
                    let song = s.song.clone();
                    let body = json!({ "op": "maps", "song": song });
                    self.club_ask(body, move |a, x| {
                        a.club.maps.insert(song, x.maps);
                    });
                }
            }
            if open {
                self.map_rows(ui, p, &s.song.clone());
            }
        }
        if self.club.more && button(ui, tr(l, "More", "Ещё"), p, false).clicked() {
            self.ask_songs(self.club.songs.len());
        }
    }
    fn ask_songs(&mut self, from: usize) {
        let c = &self.club;
        let (asked, sort) = (c.asked_for.clone(), c.sort.name());
        let body = json!({ "op": "songs", "q": c.find.trim(), "genre": c.genre, "sort": sort, "from": from });
        self.club_ask(body, move |a, x| {
            // The words changed while this was on its way.
            if a.club.asked_for != asked {
                return;
            }
            a.club.songs.truncate(from);
            a.club.songs.extend(x.songs);
            (a.club.genres, a.club.more) = (x.genres, x.more);
        });
    }
    /// Shared rhythms of one song, each a line that opens its page.
    pub(super) fn map_rows(&mut self, ui: &mut egui::Ui, p: Palette, key: &str) {
        let l = self.state.lang;
        let maps = self.club.maps.get(key).cloned().unwrap_or_default();
        for m in maps {
            let who = if m.mine {
                tr(l, "You", "Ты").to_owned()
            } else {
                m.by.name.clone()
            };
            let face = plain_face(&format!("user:club:{}", m.by.id), &who);
            let about = short(l, &m);
            let clicked = ui
                .horizontal(|ui| {
                    ui.add_space(26.);
                    self.line_row(ui, p, ("map", &m.id), &face, &who, &about, false)
                })
                .inner;
            if clicked {
                self.back.push(self.page.clone());
                let id = m.id.clone();
                self.club.open.insert(id.clone(), m);
                // What was said since the last visit is asked for again.
                self.club.says.remove(&id);
                self.club.trouble.clear();
                self.jump(Page::Map(id));
            }
        }
    }
    /// What others made for a file of the listener.
    pub(super) fn ask_maps_for(&mut self, t: &Track) {
        if !self.in_club() || self.club.maps.contains_key(&t.id) {
            return;
        }
        let Some(seconds) = t.seconds else { return };
        let id = t.id.clone();
        let body =
            json!({ "op": "maps", "title": t.title, "artist": t.artist, "seconds": seconds });
        self.club_ask(body, move |a, x| {
            a.club.maps.insert(id, x.maps);
        });
    }
    pub(super) fn share_chart(&mut self, c: &Chart, t: &Track) {
        let round = c.round(ghoulcloud::rhythm::Level::Normal);
        let mut body = json!({
            "op": "publish", "title": c.title, "artist": c.artist, "seconds": t.seconds.unwrap_or_default(),
            "maker": c.maker, "bpm": c.bpm, "hard": ghoulcloud::rhythm::stars(&round),
            "genre": t.facts.genre.clone().unwrap_or_default(),
            "cloud": social::urn_of(t).and_then(|u| u.rsplit(':').next()).unwrap_or_default(),
        });
        match &c.osu {
            // Only which map it is. The map belongs to its author.
            Some(o) => {
                body["count"] = json!(c.hits.len());
                body["osu"] = json!({
                    "set": o.set, "map": o.map, "shift": o.shift, "creator": o.creator, "version": o.version,
                });
            }
            None => body["hits"] = json!(club::packed(&c.hits)),
        }
        let (track, own) = (c.track.clone(), c.id);
        self.club_ask(body, move |a, x| {
            let Some(m) = x.map else { return };
            if let Some(c) = a.rhythm.charts.iter_mut().find(|c| c.id == own) {
                c.shared = m.id.clone();
            }
            a.save_charts();
            a.club.songs_at = None;
            let rows = a.club.maps.entry(track).or_default();
            rows.retain(|r| r.id != m.id);
            rows.push(m);
            if x.known {
                a.say(
                    "Somebody has shared this one already. Your plays count there.",
                    "Такой ритм уже есть в популярных. Твои игры пойдут в него.",
                );
            } else {
                a.say(
                    "Shared. It is among the popular ones.",
                    "Готово, ритм в популярных.",
                );
            }
        });
    }
    fn vote(&mut self, id: &str, what: Value) {
        let mut body = what;
        body["op"] = json!("vote");
        body["id"] = json!(id);
        self.club_ask(body, |a, x| a.map_came(x));
    }
    fn map_came(&mut self, x: Answer) {
        let Some(m) = x.map else { return };
        for rows in self.club.maps.values_mut() {
            for old in rows.iter_mut().filter(|o| o.id == m.id) {
                *old = m.clone();
            }
        }
        self.club.open.insert(m.id.clone(), m);
    }
    pub(super) fn map_page(&mut self, ui: &mut egui::Ui, p: Palette, id: &str) {
        let l = self.state.lang;
        if !self.club.says.contains_key(id)
            && self.club.waiting == 0
            && self.club.trouble.is_empty()
        {
            let map = id.to_owned();
            self.club_ask(json!({ "op": "map", "id": id }), |a, x| a.map_came(x));
            self.club_ask(json!({ "op": "says", "id": id }), move |a, x| {
                a.club.says.insert(map, x.says);
            });
        }
        let Some(m) = self.club.open.get(id).cloned() else {
            pages::head(ui, p, tr(l, "Rhythm", "Ритм"), |ui| {
                if button(ui, tr(l, "Back", "Назад"), p, false).clicked() {
                    self.go_back();
                }
            });
            self.club_trouble(ui, p);
            return;
        };
        pages::head(ui, p, &m.title, |ui| {
            if button(ui, tr(l, "Back", "Назад"), p, false).clicked() {
                self.go_back();
            }
        });
        let file = club::own_file(&self.state.tracks, &m).cloned();
        let cloud = !m.cloud.is_empty() && self.cloud_game();
        // A map of OSU has to lie on this PC.
        let lacks = m.osu.as_ref().filter(|o| {
            self.list_maps();
            self.atlas.ready && !self.has_map(o.map)
        });
        let lacks = lacks.map(|o| o.set);
        panel(ui, p, |ui| {
            ui.horizontal(|ui| {
                label(ui, format!("{}  ·  ", m.artist), 15., p.soft);
                self.person_button(ui, p, &m.by, m.mine);
            });
            label(ui, short(l, &m), 14., p.soft);
            ui.horizontal_wrapped(|ui| {
                if let Some(set) = lacks {
                    let name = tr(l, "Get the map on OSU", "Взять карту в OSU");
                    if button(ui, name, p, true).clicked() {
                        self.open_map_page(set);
                    }
                } else if let Some(t) = &file {
                    if button(ui, tr(l, "Play", "Играть"), p, true).clicked() {
                        self.fetch_map(&m, t.clone(), ui.ctx().clone());
                    }
                } else if cloud && button(ui, tr(l, "Play", "Играть"), p, true).clicked() {
                    self.fetch_cloud_map(&m, ui.ctx().clone());
                }
                let (like, dislike) = (m.my.like == 1, m.my.like == -1);
                let name = format!("{} {}", tr(l, "Like", "Нравится"), m.likes);
                if button(ui, name, p, like).clicked() {
                    self.vote(id, json!({ "like": if like { 0 } else { 1 } }));
                }
                let name = format!("{} {}", tr(l, "Dislike", "Не то"), m.dislikes);
                if button(ui, name, p, dislike).clicked() {
                    self.vote(id, json!({ "like": if dislike { 0 } else { -1 } }));
                }
                if !m.mine {
                    ui.add_space(6.);
                    if let Some(v) = stars_line(ui, p, m.my.stars, l) {
                        self.vote(id, json!({ "stars": v }));
                    }
                } else {
                    let sure = self.club.drop.as_deref() == Some(id);
                    let name = if sure {
                        tr(l, "Really take it down?", "Точно убрать?")
                    } else {
                        tr(l, "Take it down", "Убрать из общих")
                    };
                    if button(ui, name, p, false).clicked() {
                        self.club.drop = (!sure).then(|| id.to_owned());
                        if sure {
                            self.unshare(id);
                        }
                    }
                }
            });
            if lacks.is_some() {
                let text = tr(
                    l,
                    "This is a map from OSU, its author keeps it there. Download it on the page and drop the file here, then it plays.",
                    "Это карта из OSU, она лежит на странице автора. Скачай её там и перетащи файл сюда, потом можно играть.",
                );
                label(ui, text, 14., p.accent);
            } else if file.is_none() && !cloud {
                let text = format!(
                    "{}: {} – {}, {}",
                    tr(
                        l,
                        "To play it you need the same music file",
                        "Чтобы сыграть, нужен такой же файл с музыкой"
                    ),
                    m.artist,
                    m.title,
                    format_time(m.seconds)
                );
                label(ui, text, 14., p.accent);
            }
        });
        self.club_trouble(ui, p);
        let says = self.club.says.get(id).cloned().unwrap_or_default();
        let title = format!("{}: {}", tr(l, "Comments", "Комментарии"), says.len());
        pages::part(ui, p, &title);
        if let Some(to) = self.club.reply.clone() {
            let whom = says.iter().find(|s| s.id == to);
            ui.horizontal(|ui| {
                let who = whom.and_then(|s| s.by.as_ref()).map(|b| b.name.as_str());
                let who = who.unwrap_or(tr(l, "Anonymous", "Аноним"));
                label(
                    ui,
                    format!("{} {who}", tr(l, "Answer to", "Ответ:")),
                    14.,
                    p.soft,
                );
                if button(ui, tr(l, "Cancel", "Отмена"), p, false).clicked() {
                    self.club.reply = None;
                }
            });
        }
        self.compose(ui, p, Post::Comment, id);
        let now = unix_ms();
        for (s, deep) in club::threads(&says) {
            self.say_line(ui, p, id, s, deep, now);
        }
    }
    fn unshare(&mut self, id: &str) {
        let gone = id.to_owned();
        self.club_ask(json!({ "op": "unpublish", "id": id }), move |a, _| {
            for rows in a.club.maps.values_mut() {
                rows.retain(|m| m.id != gone);
            }
            for c in a.rhythm.charts.iter_mut().filter(|c| c.shared == gone) {
                c.shared.clear();
            }
            a.save_charts();
            a.club.open.remove(&gone);
            a.club.songs_at = None;
            a.go_back();
        });
    }
    fn has_map(&self, map: u32) -> bool {
        let same = |r: &atlas::Row| r.head.as_ref().is_some_and(|h| h.map == map);
        map > 0 && self.atlas.rows.iter().any(same)
    }
    /// Brings the hits of a shared rhythm and starts a round.
    pub(super) fn fetch_map(&mut self, m: &Map, t: Track, ctx: egui::Context) {
        let m = m.clone();
        self.club_ask(json!({ "op": "map", "id": m.id }), move |a, x| {
            a.load_charts();
            let of = matches!(t.source, Source::SoundCloud(_)).then(|| Box::new(t.clone()));
            let theirs = m.osu.as_ref().and_then(|o| {
                let mut c = a.map_by_number(o.map)?;
                if let Some(x) = &mut c.osu {
                    x.shift = o.shift;
                }
                Some(c)
            });
            let id = theirs.as_ref().map_or(club::seed(&m.id), |c| c.id);
            let here = |c: &Chart| c.id == id && c.track == t.id;
            if let Some(c) = a.rhythm.charts.iter_mut().find(|c| here(c)) {
                c.shared = m.id.clone();
            } else if let Some(mut c) = theirs {
                (c.track, c.title, c.artist) = (t.id.clone(), m.title.clone(), m.artist.clone());
                (c.shared, c.of) = (m.id.clone(), of);
                a.rhythm.charts.retain(|x| x.id != id);
                a.rhythm.charts.push(c);
                a.save_charts();
            } else {
                a.rhythm.charts.push(Chart {
                    id,
                    of,
                    track: t.id.clone(),
                    title: m.title.clone(),
                    artist: m.artist.clone(),
                    maker: m.maker,
                    bpm: m.bpm,
                    hits: club::unpacked(&x.hits),
                    shared: m.id.clone(),
                    by: if m.mine {
                        String::new()
                    } else {
                        m.by.name.clone()
                    },
                    ..Chart::default()
                });
                a.save_charts();
            }
            // The part for SoundCloud says first what it is.
            if matches!(t.source, Source::SoundCloud(_)) && !a.state.game.cloud {
                a.round_for(&t);
                a.rhythm_pick(id);
            } else {
                a.play_chart(&ctx, &t, id);
            }
        });
    }
    /// The server plays the round again and says what it is worth.
    pub(super) fn send_score(&mut self, g: &game::Game) {
        self.club.gain = None;
        self.club.trouble.clear();
        let Some(c) = self.rhythm.charts.iter().find(|c| c.id == g.chart) else {
            return;
        };
        if !self.in_club() {
            return;
        }
        let (circles, taps) = g.run.sent(&g.round);
        let o = c.osu.as_ref();
        // A rhythm that came from a friend in a file is not one's own.
        let maker = if c.by.is_empty() {
            json!(c.maker)
        } else {
            json!("Theirs")
        };
        let body = json!({
            "op": "score", "circles": circles, "taps": taps, "radius": g.round.radius,
            "level": g.level as u8, "maker": maker, "title": c.title, "artist": c.artist,
            "map": (!c.shared.is_empty()).then_some(&c.shared), "osu": o.map(|o| o.map),
            "shift": o.map_or(0, |o| o.shift), "cloud": c.of.is_some(),
        });
        self.club.counting = true;
        self.club_call(body, |a: &mut App, r| {
            a.club.counting = false;
            let r = r.and_then(|v| serde_json::from_value::<Answer>(v).map_err(|e| e.to_string()));
            match r {
                Ok(x) => {
                    (a.club.rank, a.club.gain) = (x.rank, x.gain);
                    a.club.top_at = None;
                }
                Err(e) => a.club.trouble = words(a.state.lang, &e),
            }
            // The new place stands on the card at once.
            if let Some((t, since)) = a.game.as_ref().map(|g| (g.track.clone(), g.since)) {
                a.tell_round(&t, since);
            }
        });
    }
    /// Under the points of a round.
    pub(super) fn gain_line(&self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        if self.club.counting {
            label(
                ui,
                tr(l, "Counting the points…", "Считаю очки…"),
                14.5,
                p.soft,
            );
        } else if let (Some(g), Some(r)) = (&self.club.gain, &self.club.rank) {
            let what = if g.counted {
                format!("{}pp  (+{})", g.pp, g.plus)
            } else {
                tr(
                    l,
                    "Your own rhythm: experience only",
                    "Свой ритм: только опыт",
                )
                .into()
            };
            let level = tr(l, "level", "уровень");
            let line = format!("{what}  ·  {}  ·  {level} {}", r.line(), r.level);
            label(ui, line, 14.5, p.accent);
        } else if !self.club.trouble.is_empty() {
            label(ui, self.club.trouble.as_str(), 14., p.soft);
        }
    }
    pub(super) fn top_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        if !self.in_club() {
            let text = tr(
                l,
                "Sign in to have a place here.",
                "Войди в аккаунт, чтобы попасть в топ.",
            );
            pages::empty(ui, p, text, "");
            self.sign_in(ui, p, true);
            return;
        }
        // Looked at again while somebody looks at it.
        let now = ui.input(|i| i.time);
        if self.club.top_at.is_none_or(|t| now - t > 10.) {
            self.club.top_at = Some(now);
            self.ask_top(json!({ "op": "top" }));
        }
        ui.ctx().request_repaint_after(Duration::from_secs(10));
        self.club_trouble(ui, p);
        let text = match &self.club.rank {
            Some(r) => format!("{}  ·  {} {}", r.line(), tr(l, "level", "уровень"), r.level),
            None => tr(
                l,
                "Play a round to get your first points.",
                "Сыграй раунд, чтобы получить первые очки.",
            )
            .into(),
        };
        label(ui, text, 20., p.text);
        let text = tr(
            l,
            "The best round of every rhythm counts: how hard it is, how exact you are, the longest row. Every round gives experience. Automatic rhythms, maps of OSU and rhythms of others give pp, your own give experience only.",
            "Считается лучший раунд на каждом ритме: сложность, точность и длина серии. Опыт даёт любая игра. Очки pp дают авторитмы, карты OSU и чужие ритмы, свои дают только опыт.",
        );
        label(ui, text, 13., p.soft);
        ui.horizontal_wrapped(|ui| {
            label(ui, tr(l, "Others see", "Другие видят"), 14., p.soft);
            let hint = tr(l, "Your name on Discord", "Твой ник в Discord");
            field(ui, "top-discord", &mut self.club.discord, hint, p, 200., false);
            let mut chosen = None;
            for (show, name) in [
                ("discord", "Discord"),
                ("soundcloud", "SoundCloud"),
                ("name", tr(l, "Only the name", "Только имя")),
            ] {
                if button(ui, name, p, self.club.show == show).clicked() {
                    chosen = Some(show);
                }
            }
            if let Some(show) = chosen {
                if show == "discord" && self.club.discord.trim().len() < 2 {
                    self.say("Write your name on Discord first.", "Сначала впиши свой ник в Discord.");
                } else {
                    self.ask_top(json!({ "op": "profile", "show": show, "discord": self.club.discord.trim() }));
                }
            }
        });
        for x in self.club.top.clone() {
            let mut about = format!(
                "{}pp  ·  {} {}  ·  {}: {}",
                x.pp,
                tr(l, "level", "уровень"),
                x.level,
                tr(l, "rounds", "раундов"),
                x.plays
            );
            if !x.discord.is_empty() {
                about += &format!("  ·  Discord: {}", x.discord);
            } else if x.with.urn.is_some() {
                about += "  ·  SoundCloud";
            }
            let you = if x.mine {
                tr(l, " (you)", " (ты)")
            } else {
                ""
            };
            let name = format!("#{}  {}{you}", x.place, x.with.name);
            let face = plain_face(&format!("user:club:{}", x.with.id), &x.with.name);
            if self.line_row(ui, p, ("top", &x.with.id), &face, &name, &about, false) {
                if let Some(urn) = &x.with.urn {
                    self.visit_urn(urn);
                } else if !x.discord.is_empty() {
                    ui.ctx().copy_text(x.discord.clone());
                    self.say("The Discord name is copied.", "Ник в Discord скопирован.");
                }
            }
        }
    }
    fn ask_top(&mut self, body: Value) {
        self.club_ask(body, |a, x| {
            (a.club.top, a.club.rank) = (x.top, x.rank);
            // What is being typed stays.
            if a.club.show != x.show || a.club.discord.is_empty() {
                a.club.discord = x.discord;
            }
            a.club.show = x.show;
        });
    }
    /// A round of a shared rhythm is over: it counts for the list of popular ones.
    pub(super) fn count_play(&mut self, shared: &str) {
        if self.in_club() && !shared.is_empty() {
            self.club_call(json!({ "op": "played", "id": shared }), |_, _| {});
        }
    }
    fn say_line(
        &mut self,
        ui: &mut egui::Ui,
        p: Palette,
        map: &str,
        s: &Say,
        deep: usize,
        now: u64,
    ) {
        let l = self.state.lang;
        ui.push_id(&s.id, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(6. + 34. * deep as f32);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        match &s.by {
                            Some(b) => self.person_button(ui, p, b, s.mine),
                            None => {
                                let you = if s.mine {
                                    tr(l, " (you)", " (ты)")
                                } else {
                                    ""
                                };
                                let name = tr(l, "Anonymous", "Аноним");
                                label(ui, format!("{name}{you}"), 13.5, p.soft);
                            }
                        }
                        label(ui, day(l, now, s.made), 12., p.soft);
                    });
                    if !s.text.is_empty() {
                        label(ui, s.text.as_str(), 14.5, p.text);
                    }
                    if let Some(id) = &s.sticker {
                        self.sticker_shown(ui, p, id, 118.);
                    }
                    ui.horizontal(|ui| {
                        if small(ui, p, tr(l, "Answer", "Ответить")) {
                            self.club.reply = Some(s.id.clone());
                        }
                        if let Some(b) = s.by.as_ref().filter(|_| !s.mine) {
                            if small(ui, p, tr(l, "Write", "Написать")) {
                                self.open_talk(&b.id.clone());
                            }
                        }
                        let mut op = None;
                        if s.drop && small(ui, p, tr(l, "Delete", "Удалить")) {
                            op = Some(json!({ "op": "unsay" }));
                        }
                        if !s.mine {
                            if small(ui, p, tr(l, "Report", "Пожаловаться")) {
                                op = Some(json!({ "op": "report" }));
                            }
                            if small(ui, p, tr(l, "Hide this person", "Скрыть автора"))
                            {
                                op = Some(json!({ "op": "report", "block": true }));
                            }
                        }
                        if let Some(mut body) = op {
                            body["id"] = json!(map);
                            body["say"] = json!(s.id);
                            let map = map.to_owned();
                            self.club_ask(body, move |a, x| {
                                a.club.says.insert(map, x.says);
                            });
                        }
                    });
                });
            });
            ui.add_space(4.);
        });
    }
    /// A name that leads to the profile on SoundCloud, inside the app.
    fn person_button(&mut self, ui: &mut egui::Ui, p: Palette, b: &Person, mine: bool) {
        let you = if mine {
            tr(self.state.lang, " (you)", " (ты)")
        } else {
            ""
        };
        let name = format!("{}{you}", b.name);
        match &b.urn {
            Some(urn) => {
                if small(ui, p, &name) {
                    self.visit_urn(urn);
                }
            }
            None => label(ui, name, 13.5, p.soft),
        }
    }
    pub(super) fn club_trouble(&mut self, ui: &mut egui::Ui, p: Palette) {
        if self.club.trouble.is_empty() {
            return;
        }
        let l = self.state.lang;
        ui.horizontal_wrapped(|ui| {
            label(ui, self.club.trouble.as_str(), 14.5, p.accent);
            if button(ui, tr(l, "Try again", "Повторить"), p, false).clicked() {
                self.club.trouble.clear();
                self.club.songs_at = None;
            }
        });
    }
    // ------------------------------------------------------------ writing
    fn compose(&mut self, ui: &mut egui::Ui, p: Palette, to: Post, id: &str) {
        let l = self.state.lang;
        let ready = self.club.waiting == 0;
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 240.).max(140.);
            let (name, hint) = match to {
                Post::Comment => (
                    "club-comment",
                    tr(l, "Write a comment", "Написать комментарий"),
                ),
                Post::Letter => (
                    "club-letter",
                    tr(l, "Write a message", "Написать сообщение"),
                ),
            };
            let draft = match to {
                Post::Comment => &mut self.club.draft,
                Post::Letter => &mut self.club.letter,
            };
            let resp = field(ui, name, draft, hint, p, w, false);
            if draft.chars().count() > 500 {
                *draft = draft.chars().take(500).collect();
            }
            let some = !draft.trim().is_empty();
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let send = button(ui, tr(l, "Send", "Отправить"), p, some && ready).clicked();
            if (send || enter) && some && ready {
                self.post(to, id, None);
                resp.request_focus();
            }
            if button(ui, tr(l, "Stickers", "Стикеры"), p, self.club.picker).clicked() {
                self.club.picker = !self.club.picker;
                self.load_shelf();
            }
        });
        if to == Post::Comment {
            let name = tr(l, "Without my name", "Анонимно");
            if switch(ui, "club-anon", name, self.club.anon, p) {
                self.club.anon = !self.club.anon;
            }
        }
        if self.club.picker {
            if let Some(sticker) = self.sticker_picker(ui, p) {
                self.post(to, id, Some(sticker));
            }
        }
    }
    fn post(&mut self, to: Post, id: &str, sticker: Option<String>) {
        if let Some(s) = &sticker {
            self.club.shelf.used(s);
            self.save_shelf();
        }
        // A sticker goes on its own, what is typed stays in the field.
        let text = match (&sticker, to) {
            (Some(_), _) => String::new(),
            (None, Post::Comment) => std::mem::take(&mut self.club.draft),
            (None, Post::Letter) => std::mem::take(&mut self.club.letter),
        };
        let mut body = match to {
            Post::Comment => json!({
                "op": "say", "id": id, "text": text, "anon": self.club.anon,
                "to": self.club.reply.take(),
            }),
            Post::Letter => json!({ "op": "write", "with": id, "text": text }),
        };
        let Some(s) = sticker else {
            return self.post_now(to, id, body);
        };
        body["sticker"] = json!(s);
        if self.club.sent.contains(&s) {
            return self.post_now(to, id, body);
        }
        // The server has not seen this picture from us yet.
        let Some(png) = self.sticker_file(&s) else {
            return self.post_now(to, id, body);
        };
        let id = id.to_owned();
        self.club_ask(json!({ "op": "addsticker", "png": png }), move |a, x| {
            a.club.sent.insert(s);
            body["sticker"] = json!(x.id);
            a.post_now(to, &id, body);
        });
    }
    fn post_now(&mut self, to: Post, id: &str, body: Value) {
        match to {
            Post::Comment => {
                let map = id.to_owned();
                self.club_ask(body, move |a, x| {
                    if let Some(m) = a.club.open.get_mut(&map) {
                        m.says = x.says.len() as u32;
                    }
                    a.club.says.insert(map, x.says);
                });
            }
            Post::Letter => self.club_call(body, |a: &mut App, r| a.letters_came(r)),
        }
    }
    /// Recent ones, favorites, and a new one from a picture. Answers the one that was pressed.
    fn sticker_picker(&mut self, ui: &mut egui::Ui, p: Palette) -> Option<String> {
        let l = self.state.lang;
        let mut chosen = None;
        panel(ui, p, |ui| {
            if let Some(m) = &mut self.club.making {
                let mut keep = None;
                let mut turn = false;
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(120.), Sense::hover());
                    picture_in(ui, r, &m.view);
                    ui.vertical(|ui| {
                        label(ui, tr(l, "New sticker", "Новый стикер"), 18., p.text);
                        let name = tr(l, "Cut out the background", "Убрать фон");
                        turn = switch(ui, "sticker-cut", name, m.cut, p);
                        ui.horizontal(|ui| {
                            if button(ui, tr(l, "Add", "Добавить"), p, true).clicked() {
                                keep = Some(true);
                            }
                            if button(ui, tr(l, "Cancel", "Отмена"), p, false).clicked() {
                                keep = Some(false);
                            }
                        });
                    });
                });
                if turn {
                    self.turn_cut(ui.ctx());
                }
                match keep {
                    Some(true) => self.keep_sticker(ui.ctx()),
                    Some(false) => self.club.making = None,
                    None => {}
                }
                return;
            }
            ui.horizontal_wrapped(|ui| {
                if button(ui, tr(l, "From a picture", "Из фото"), p, true).clicked() {
                    self.pick_sticker(ui.ctx());
                }
                let name = tr(l, "From the clipboard", "Из буфера");
                if button(ui, name, p, false).clicked() {
                    self.paste_sticker(ui.ctx());
                }
            });
            let shelf = self.club.shelf.clone();
            let parts = [
                (tr(l, "Recent", "Недавние"), &shelf.recent, false),
                (tr(l, "Favorites", "Избранные"), &shelf.fav, true),
            ];
            for (name, ids, fav) in parts {
                if ids.is_empty() {
                    continue;
                }
                label(ui, format!("{name}: {}", ids.len()), 14., p.soft);
                egui::ScrollArea::vertical()
                    .id_salt(name)
                    .max_height(if fav { 236. } else { 84. })
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for id in ids {
                                let (r, _) =
                                    ui.allocate_exact_size(Vec2::splat(74.), Sense::hover());
                                if !ui.is_rect_visible(r) {
                                    continue;
                                }
                                let word = tr(l, "Send this sticker", "Отправить стикер");
                                let resp = interact(ui, r, ("sticker", fav, id), word);
                                let grow = if resp.hovered() { 0. } else { 4. };
                                self.draw_sticker(ui, p, r.shrink(grow), id);
                                motion::own_right_click(ui.ctx(), r);
                                if resp.clicked() {
                                    chosen = Some(id.clone());
                                }
                                resp.context_menu(|ui| {
                                    let name = if fav {
                                        tr(l, "Remove from favorites", "Убрать из избранных")
                                    } else {
                                        tr(l, "To favorites", "В избранные")
                                    };
                                    if ui.button(name).clicked() {
                                        if fav {
                                            self.club.shelf.fav.retain(|x| x != id);
                                        } else {
                                            self.club.shelf.keep(id);
                                        }
                                        self.save_shelf();
                                        ui.close_menu();
                                    }
                                });
                            }
                        });
                    });
            }
            if shelf.fav.is_empty() && shelf.recent.is_empty() {
                let text = tr(
                    l,
                    "No stickers yet. Take any picture, or press a sticker somebody sent.",
                    "Стикеров пока нет. Возьми любую картинку или нажми на стикер, который прислали.",
                );
                label(ui, text, 14., p.soft);
            }
        });
        chosen
    }
    /// A sticker in a message. A press keeps it.
    fn sticker_shown(&mut self, ui: &mut egui::Ui, p: Palette, id: &str, size: f32) {
        let l = self.state.lang;
        self.load_shelf();
        let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        if !ui.is_rect_visible(r) {
            return;
        }
        let have = self.club.shelf.fav.iter().any(|x| x == id);
        let name = if have {
            tr(l, "In your favorites", "Уже в избранных")
        } else {
            tr(
                l,
                "Press to add to favorites",
                "Нажми, чтобы добавить в избранные",
            )
        };
        let resp = interact(ui, r, ("shown", id), name).on_hover_text(name);
        self.draw_sticker(ui, p, r, id);
        if resp.clicked() && !have && self.store_sticker(id) {
            self.club.shelf.keep(id);
            self.save_shelf();
            self.say("In your favorite stickers.", "Стикер в избранных.");
        }
    }
    fn draw_sticker(&mut self, ui: &mut egui::Ui, p: Palette, r: Rect, id: &str) {
        match self.club.pictures.get(id) {
            Some(Some(t)) => {
                let t = t.clone();
                picture_in(ui, r, &t);
            }
            Some(None) => {
                ui.painter().rect_filled(r, 14, alpha(p.rim, 60));
            }
            None => {
                self.club.pictures.insert(id.into(), None);
                self.want_sticker(id, ui.ctx());
            }
        }
    }
    // ------------------------------------------------------------ messages
    pub(super) fn open_talk(&mut self, with: &str) {
        if self.page != Page::Talk(with.into()) {
            self.back.push(self.page.clone());
            self.club.letters = None;
            self.club.talk_at = f64::MIN;
            self.club.trouble.clear();
            self.jump(Page::Talk(with.into()));
        }
    }
    /// From a profile: does this person use the app?
    pub(super) fn write_to(&mut self, urn: &str) {
        self.club_ask(json!({ "op": "find", "who": urn }), |a, x| match x.person {
            Some(w) => a.open_talk(&w.id),
            None => a.say(
                "This person has not used messages here yet.",
                "Этот человек ещё не заходил сюда с новой версией, написать пока нельзя.",
            ),
        });
    }
    pub(super) fn challenge_in_talk(
        &mut self,
        with: &str,
        g: &ghoulcloud::ghost::Ghost,
        t: &Track,
    ) {
        let Some(sent) = self.challenge(g, t) else {
            return;
        };
        let text = format!("{}, {}", t.title, g.score);
        let body = json!({ "op": "write", "with": with, "text": text, "ghost": sent });
        self.rhythm.sending = false;
        self.open_talk(with);
        self.club_call(body, |a: &mut App, r| a.letters_came(r));
    }
    pub(super) fn talks_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        pages::head(ui, p, tr(l, "Messages", "Сообщения"), |_| {});
        if !self.in_club() {
            let text = tr(
                l,
                "Sign in to write to others.",
                "Войди в аккаунт, чтобы переписываться.",
            );
            pages::empty(ui, p, text, "");
            self.sign_in(ui, p, true);
            return;
        }
        let talks = self.club.talks.clone();
        if talks.is_empty() {
            pages::empty(
                ui,
                p,
                tr(l, "No messages yet.", "Сообщений пока нет."),
                tr(
                    l,
                    "Press Write in somebody's profile or under their comment.",
                    "Нажми «Написать» в профиле человека или под его комментарием.",
                ),
            );
        }
        let now = unix_ms();
        for t in &talks {
            let mut about = if t.last.is_empty() {
                tr(l, "Sticker", "Стикер").to_owned()
            } else {
                t.last.replace('\n', " ")
            };
            if t.mine {
                about = format!("{}: {about}", tr(l, "You", "Ты"));
            }
            about += &format!("  ·  {}", day(l, now, t.at));
            if t.blocked {
                about += tr(l, "  ·  blocked", "  ·  заблокирован");
            }
            let name = if t.unread > 0 {
                format!("{}  ({})", t.with.name, t.unread)
            } else {
                t.with.name.clone()
            };
            let face = plain_face(&format!("user:club:{}", t.with.id), &t.with.name);

            if self.line_row(ui, p, ("talk", &t.with.id), &face, &name, &about, false) {
                self.open_talk(&t.with.id);
            }
        }
        let text = tr(
            l,
            "Messages are kept encrypted on the app's server. The person who runs it holds the key.",
            "Сообщения хранятся зашифрованными на сервере приложения. Ключ от хранилища есть у его владельца.",
        );
        label(ui, text, 13., p.soft);
    }
    pub(super) fn talk_page(&mut self, ui: &mut egui::Ui, p: Palette, with: &str) {
        let l = self.state.lang;
        let open = self.club.letters.clone().filter(|x| x.with.id == with);
        let title = open
            .as_ref()
            .map_or("…", |x| x.with.name.as_str())
            .to_owned();
        pages::head(ui, p, &title, |ui| {
            if button(ui, tr(l, "Back", "Назад"), p, false).clicked() {
                self.go_back();
            }
            let Some(x) = &open else { return };
            if let Some(urn) = &x.with.urn {
                if button(ui, tr(l, "Profile", "Профиль"), p, false).clicked() {
                    self.visit_urn(urn);
                }
            }
            let name = if x.blocked {
                tr(l, "Unblock", "Разблокировать")
            } else {
                tr(l, "Block", "Заблокировать")
            };
            if button(ui, name, p, false).clicked() {
                let body = json!({ "op": "block", "with": with, "on": !x.blocked });
                self.club_ask(body, |a, _| a.club.talk_at = f64::MIN);
            }
        });
        self.club_trouble(ui, p);
        let Some(x) = open else { return };
        if !x.blocked {
            self.compose(ui, p, Post::Letter, with);
        }
        let now = unix_ms();
        let most = (ui.available_width() * 0.7).min(560.);
        // The newest one is right below the field.
        for m in x.lines.iter().rev() {
            ui.push_id(&m.id, |ui| {
                let side = if m.mine {
                    Layout::right_to_left(Align::TOP)
                } else {
                    Layout::left_to_right(Align::TOP)
                };
                ui.with_layout(side, |ui| {
                    ui.add_space(6.);
                    if let Some(id) = &m.sticker {
                        self.sticker_shown(ui, p, id, 132.);
                    }
                    if m.ghost && !m.mine {
                        let name = tr(l, "Accept the challenge", "Принять вызов");
                        if button(ui, name, p, true).clicked() {
                            let body = json!({ "op": "ghost", "with": with, "line": m.id });
                            self.club_ask(body, |a, x| a.accept(&x.ghost));
                        }
                    }
                    if !m.text.is_empty() {
                        bubble(ui, p, &m.text, most, m.mine);
                    }
                    label(ui, day(l, now, m.made), 11.5, p.soft);
                    if m.mine && small(ui, p, tr(l, "Delete", "Удалить")) {
                        let body = json!({ "op": "unwrite", "with": with, "line": m.id });
                        self.club_call(body, |a: &mut App, r| a.letters_came(r));
                    }
                });
            });
        }
    }
}
fn bubble(ui: &mut egui::Ui, p: Palette, text: &str, most: f32, mine: bool) {
    let ink = if mine { p.on } else { p.text };
    let text = readable(ui.ctx(), text).into_owned();
    let words = ui
        .painter()
        .layout(text.clone(), font(14.5, 500), ink, most);
    let (r, resp) = ui.allocate_exact_size(words.size() + vec2(26., 16.), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &text));
    let fill = if mine {
        p.accent
    } else {
        mix(p.card, p.rim, 0.35)
    };
    ui.painter().rect_filled(r, 16, fill);
    ui.painter().galley(r.min + vec2(13., 8.), words, ink);
}
/// Words that can be pressed, without the weight of a button.
fn small(ui: &mut egui::Ui, p: Palette, name: &str) -> bool {
    let shown = readable(ui.ctx(), name).into_owned();
    let words = ui.painter().layout_no_wrap(shown, font(12.5, 600), p.soft);
    let (r, resp) = ui.allocate_exact_size(words.size() + vec2(6., 6.), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    let feedback = motion::alive(&resp, true, None);
    let ink = mix(p.soft, p.text, feedback.light);
    ui.painter()
        .galley_with_override_text_color(r.min + vec2(3., 3.), words, ink);
    if resp.has_focus() {
        focus_ring(ui.painter(), r, p);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    feedback.clicked
}
/// Five stars that take halves. Answers a new mark, 0 when the old one was pressed again.
fn stars_line(ui: &mut egui::Ui, p: Palette, now: f32, l: Language) -> Option<f32> {
    const ONE: f32 = 25.;
    let (r, _) = ui.allocate_exact_size(vec2(ONE * 5. + 8., 35.), Sense::hover());
    let mut out = None;
    let mut shown = now;
    for half in 1..=10 {
        let x = r.left() + 4. + (half - 1) as f32 * ONE * 0.5;
        let part = Rect::from_min_size(pos2(x, r.top()), vec2(ONE * 0.5, r.height()));
        let value = half as f32 * 0.5;
        let name = format!("{} {value}", tr(l, "Stars:", "Звёзд:"));
        let resp = interact(ui, part, ("star", half), &name);
        if resp.hovered() {
            shown = value;
        }
        if resp.clicked() {
            out = Some(if value == now { 0. } else { value });
        }
    }
    for i in 0..5 {
        let at = pos2(r.left() + 4. + (i as f32 + 0.5) * ONE, r.center().y);
        let whole = Rect::from_center_size(at, Vec2::splat(ONE));
        star(ui.painter(), at, ONE * 0.42, alpha(p.rim, 150));
        let part = (shown - i as f32).clamp(0., 1.);
        if part > 0. {
            let lit = whole.with_max_x(whole.left() + ONE * part);
            star(&ui.painter().with_clip_rect(lit), at, ONE * 0.42, p.accent);
        }
    }
    out
}
fn star(paint: &egui::Painter, at: Pos2, r: f32, c: C) {
    use std::f32::consts::PI;
    let point = |i: usize| {
        let a = i as f32 * PI / 5. - PI / 2.;
        let far = if i % 2 == 0 { r } else { r * 0.45 };
        at + vec2(a.cos(), a.sin()) * far
    };
    // Five kites from the middle: the outline itself is not convex.
    for i in 0..5 {
        let k = i * 2;
        let kite = vec![at, point((k + 9) % 10), point(k), point(k + 1)];
        paint.add(egui::Shape::convex_polygon(kite, c, Stroke::NONE));
    }
}
fn picture_in(ui: &egui::Ui, r: Rect, t: &egui::TextureHandle) {
    let size = t.size_vec2();
    let k = (r.width() / size.x).min(r.height() / size.y);
    let place = Rect::from_center_size(r.center(), size * k);
    let whole = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
    let shape = egui::epaint::RectShape::filled(place, 8, C::WHITE);
    ui.painter().add(shape.with_texture(t.id(), whole));
}
/// A line needs a cover: this one is made from the name.
pub(super) fn plain_face(id: &str, name: &str) -> Track {
    Track {
        id: id.into(),
        title: name.into(),
        artist: String::new(),
        seconds: None,
        cover_url: None,
        source: Source::Demo,
        facts: Default::default(),
    }
}
pub(super) fn mail_button(app: &mut App, ui: &mut egui::Ui, r: Rect, p: Palette) {
    if !app.in_club() {
        return;
    }
    let l = app.state.lang;
    let n = app.club.unread;
    let name = if n > 0 {
        format!("{}: {n}", tr(l, "New messages", "Новые сообщения"))
    } else {
        tr(l, "Messages", "Сообщения").into()
    };
    if icon_button(ui, r, "mail", Icon::Mail, &name, p, n > 0).clicked() {
        app.jump(Page::Talks);
    }
    if n > 0 {
        let at = r.right_top() + vec2(-8., 9.);
        ui.painter().circle_filled(at, 8., p.accent);
        let spot = Rect::from_center_size(at, Vec2::splat(16.));
        let middle = Align2::CENTER_CENTER;
        fit(
            ui.painter(),
            spot,
            &n.min(9).to_string(),
            10.5,
            700,
            p.on,
            middle,
        );
    }
}
