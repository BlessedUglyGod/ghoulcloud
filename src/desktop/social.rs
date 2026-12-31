//! What makes SoundCloud more than a list of files: the feed, comments, likes, reposts, people.
//! Everything is asked for when a page needs it and kept in memory only.
use super::*;
use egui::{pos2, vec2, Align2};
use ghoulcloud::catalog::{Comment, Deed, Place, Profile, ProviderPlaylist, TrackPage};

/// Comments under one track.
#[derive(Default)]
pub(super) struct Talk {
    pub rows: Arc<Vec<Comment>>,
    pub next: Option<url::Url>,
    pub trouble: String,
    /// The first answer has come.
    pub there: bool,
}
#[derive(Default)]
pub(super) struct OpenList {
    pub about: ProviderPlaylist,
    pub rows: Arc<Vec<Track>>,
    pub next: Option<url::Url>,
    pub trouble: String,
}
/// What the search looks for.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Looking {
    #[default]
    Tracks,
    People,
    Lists,
}
#[derive(Default)]
pub(super) struct Social {
    /// Hearts, reposts and follows set in this session. They win over what was known before.
    pub marks: HashMap<Deed, bool>,
    /// Whom the listener follows and what they reposted. None: not asked, or not known yet.
    pub follows: Option<HashSet<String>>,
    pub reposted: Option<HashSet<String>>,
    pub asked: HashSet<&'static str>,
    pub feed: Arc<Vec<Track>>,
    pub feed_next: Option<url::Url>,
    pub feed_at: Option<f64>,
    pub feed_trouble: String,
    pub heard: Arc<Vec<Track>>,
    pub heard_at: Option<f64>,
    pub all_heard: bool,
    pub talks: HashMap<String, Talk>,
    pub draft: String,
    /// Tracks whose page was opened by a link, or that came without their facts.
    pub tracks: HashMap<String, Track>,
    pub track_trouble: String,
    /// How loud a track is from start to end. None: there is no such picture.
    pub waves: HashMap<String, Option<Arc<Vec<u8>>>>,
    pub looking: Looking,
    /// What was searched for, and what came.
    pub people: (String, Arc<Vec<Profile>>),
    pub lists: (String, Arc<Vec<ProviderPlaylist>>),
    pub open: HashMap<String, OpenList>,
    /// Questions on their way.
    pub waiting: usize,
}
pub(super) fn urn_of(t: &Track) -> Option<&str> {
    t.id.strip_prefix("sc:")
        .filter(|u| ghoulcloud::catalog::track_urn(u))
}
/// 1234567 as 1.2M: a page has little room for numbers.
fn short(n: u64) -> String {
    match n {
        0..=9_999 => n.to_string(),
        10_000..=999_999 => format!("{}K", n / 1000),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}
impl App {
    // ------------------------------------------------------------ answers
    pub(super) fn feed_came(&mut self, result: Result<TrackPage, String>, more: bool) {
        let l = self.state.lang;
        match result {
            Ok(page) => {
                let s = &mut self.social;
                s.feed_trouble.clear();
                if !more {
                    s.feed = Arc::default();
                }
                ghoulcloud::catalog::merge_unique(Arc::make_mut(&mut s.feed), page.tracks);
                s.feed_next = page.next;
            }
            Err(e) => {
                self.social.feed_next = None;
                self.social.feed_trouble = words(l, &e);
            }
        }
    }
    pub(super) fn talk_came(
        &mut self,
        id: String,
        result: Result<(Vec<Comment>, Option<url::Url>), String>,
    ) {
        let l = self.state.lang;
        let t = self.social.talks.entry(id).or_default();
        t.there = true;
        match result {
            Ok((rows, next)) => {
                t.trouble.clear();
                let all = Arc::make_mut(&mut t.rows);
                for c in rows {
                    if !all.iter().any(|x| x.urn == c.urn) {
                        all.push(c);
                    }
                }
                t.next = next;
            }
            Err(e) => {
                t.next = None;
                t.trouble = words(l, &e);
            }
        }
    }
    pub(super) fn comment_sent(&mut self, id: String, result: Result<Comment, String>) {
        let l = self.state.lang;
        match result {
            Ok(c) => {
                let t = self.social.talks.entry(id).or_default();
                Arc::make_mut(&mut t.rows).insert(0, c);
                self.social.draft.clear();
                self.say(
                    "The comment is on SoundCloud.",
                    "Комментарий на SoundCloud.",
                );
            }
            Err(e) => self.status = words(l, &e),
        }
    }
    /// A press on a heart, a repost or a follow. It shows at once and is taken back if
    /// SoundCloud says no.
    pub(super) fn deed(&mut self, deed: Deed, on: bool, t: Option<&Track>) {
        self.social.marks.insert(deed.clone(), on);
        if let (Deed::Like(_), Some(t), Some(d)) = (&deed, t, &mut self.account_data) {
            d.likes.retain(|x| x.id != t.id);
            if on {
                d.likes.insert(0, t.clone());
            }
        }
        self.rev += 1;
        self.do_deed(deed, on, t.cloned());
    }
    pub(super) fn deed_done(
        &mut self,
        deed: Deed,
        on: bool,
        t: Option<Track>,
        result: Result<(), String>,
    ) {
        let l = self.state.lang;
        match (result, &deed) {
            (Err(e), _) => {
                self.social.marks.insert(deed.clone(), !on);
                if let (Deed::Like(_), Some(t), Some(d)) = (&deed, t, &mut self.account_data) {
                    d.likes.retain(|x| x.id != t.id);
                    if !on {
                        d.likes.insert(0, t);
                    }
                }
                self.rev += 1;
                self.status = words(l, &e);
            }
            (Ok(()), Deed::Repost(_)) if on => {
                self.say("Reposted on SoundCloud.", "Репост на SoundCloud сделан.")
            }
            (Ok(()), Deed::Repost(_)) => self.say("The repost is gone.", "Репост убран."),
            _ => {}
        }
    }
    pub(super) fn track_came(&mut self, result: Result<Track, String>) {
        let l = self.state.lang;
        match result {
            Ok(t) => {
                self.social.track_trouble.clear();
                self.state.meet(std::slice::from_ref(&t));
                self.social.tracks.insert(t.id.clone(), t);
            }
            Err(e) => self.social.track_trouble = words(l, &e),
        }
    }
    pub(super) fn list_came(
        &mut self,
        urn: String,
        result: Result<(Option<ProviderPlaylist>, TrackPage), String>,
    ) {
        let l = self.state.lang;
        let o = self.social.open.entry(urn).or_default();
        match result {
            Ok((about, page)) => {
                o.trouble.clear();
                if let Some(about) = about {
                    o.about = about;
                }
                ghoulcloud::catalog::merge_unique(Arc::make_mut(&mut o.rows), page.tracks);
                o.next = page.next;
            }
            Err(e) => {
                o.next = None;
                o.trouble = words(l, &e);
            }
        }
    }
    /// A link from the search field leads to a page.
    pub(super) fn place_came(&mut self, result: Result<Place, String>) {
        let l = self.state.lang;
        match result {
            Ok(place) => {
                self.query.clear();
                match place {
                    Place::Track(urn) => self.open_track(&format!("sc:{urn}")),
                    Place::User(urn) => self.visit_urn(&urn),
                    Place::List(urn) => self.open_page(Page::List(urn)),
                    Place::Station(urn) => {
                        self.station_trouble.clear();
                        self.open_station(&urn);
                    }
                }
            }
            Err(e) => self.status = words(l, &e),
        }
    }
    // ------------------------------------------------------------ marks
    fn marked(&self, deed: &Deed, before: impl FnOnce() -> bool) -> bool {
        let set = self.social.marks.get(deed).copied();
        set.unwrap_or_else(before)
    }
    /// Liked on SoundCloud by this listener.
    pub(super) fn loved_there(&self, t: &Track) -> bool {
        let Some(urn) = urn_of(t) else { return false };
        self.marked(&Deed::Like(urn.into()), || {
            t.facts.liked
                || self
                    .account_data
                    .as_ref()
                    .is_some_and(|d| d.likes.iter().any(|x| x.id == t.id))
        })
    }
    fn reposted(&self, urn: &str) -> bool {
        self.marked(&Deed::Repost(urn.into()), || {
            let known = self.social.reposted.as_ref();
            known.is_some_and(|r| r.contains(urn))
        })
    }
    fn follows(&self, urn: &str) -> bool {
        self.marked(&Deed::Follow(urn.into()), || {
            let known = self.social.follows.as_ref();
            known.is_some_and(|f| f.contains(urn))
        })
    }
    pub(super) fn repost(&mut self, t: &Track) {
        if let Some(urn) = urn_of(t) {
            let on = !self.reposted(urn);
            self.deed(Deed::Repost(urn.into()), on, None);
        }
    }
    pub(super) fn repost_name(&mut self, t: &Track) -> Option<&'static str> {
        let on = self.reposted(urn_of(t)?);
        Some(if on {
            tr(self.state.lang, "Take the repost back", "Убрать репост")
        } else {
            tr(self.state.lang, "Repost", "Репостнуть")
        })
    }
    pub(super) fn follow_button(&mut self, ui: &mut egui::Ui, p: Palette, urn: &str) {
        let l = self.state.lang;
        if self.social.follows.is_none() {
            self.ask_names("followings");
        }
        let on = self.follows(urn);
        let name = if on {
            tr(l, "Following", "Ты подписан")
        } else {
            tr(l, "Follow", "Подписаться")
        };
        if button(ui, name, p, !on).clicked() {
            self.deed(Deed::Follow(urn.into()), !on, None);
        }
    }
    // ------------------------------------------------------------ pages
    /// Goes to a page that has a way back.
    pub(super) fn open_page(&mut self, page: Page) {
        if self.page != page {
            self.back.push(self.page.clone());
            if self.back.len() > 50 {
                self.back.remove(0);
            }
            self.jump(page);
        }
    }
    pub(super) fn open_track(&mut self, id: &str) {
        self.social.track_trouble.clear();
        self.social.draft.clear();
        self.open_page(Page::Track(id.into()));
    }
    pub(super) fn back_button(&mut self, ui: &mut egui::Ui, p: Palette) {
        if button(ui, tr(self.state.lang, "Back", "Назад"), p, false).clicked() {
            let page = self.back.pop().unwrap_or(Page::Home);
            self.jump(page);
        }
    }
    /// The name of the track. A press leads to its page with the comments.
    pub(super) fn title_line(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        t: &Track,
        size: f32,
        p: Palette,
    ) {
        let left = Align2::LEFT_CENTER;
        fit(ui.painter(), r, &t.title, size, 700, p.text, left);
        let full = format!("{} · {}", t.title, self.artist(t));
        if urn_of(t).is_none() || self.account_data.is_none() {
            ui.interact(
                r,
                ui.id().with(("name", &t.id, size.to_bits())),
                Sense::hover(),
            )
            .on_hover_text(full);
            return;
        }
        let name = tr(self.state.lang, "Page of the track", "Страница трека");
        // The player and the side panel show the same track: the size tells the two apart.
        let id = ("title", &t.id, size.to_bits());
        let resp = interact(ui, r, id, &format!("{name}: {}", t.title));
        if resp.has_focus() {
            focus_ring(ui.painter(), r, p);
        }
        if resp.on_hover_text(full).clicked() {
            self.open_track(&t.id);
        }
    }
    /// The author's name. A press leads to the profile, when it is known.
    pub(super) fn author_line(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        t: &Track,
        size: f32,
        p: Palette,
    ) {
        let name = self.artist(t).to_owned();
        let mut ink = p.soft;
        if let Some(urn) = t.facts.author.clone() {
            let f = font(size, 500);
            let words = ui.painter().layout_no_wrap(name.clone(), f, ink);
            let wide = words.size().x.min(r.width());
            let hit = Rect::from_min_size(r.min, vec2(wide, r.height()));
            // The menu of the track has the same for the keyboard.
            let id = ui.id().with(("author", &t.id, size.to_bits()));
            let resp = ui.interact(hit, id, Sense::CLICK);
            if resp.hovered() {
                ink = p.text;
            }
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.visit_urn(&urn);
            }
        }
        fit(ui.painter(), r, &name, size, 500, ink, Align2::LEFT_CENTER);
    }
    fn signed_in_or(&mut self, ui: &mut egui::Ui, p: Palette, title: &str) -> bool {
        if self.account_data.is_some() {
            return true;
        }
        pages::head(ui, p, title, |_| {});
        self.sign_in(ui, p, true);
        false
    }
    /// The end of a list: when it comes into view, the next page is asked for.
    fn end_of_list(&mut self, ui: &mut egui::Ui) -> bool {
        let (end, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::hover());
        if self.social.waiting > 0 {
            zone(ui, end, "more-social", |ui| ui.spinner());
            return false;
        }
        ui.is_rect_visible(end)
    }
    pub(super) fn feed_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        let title = tr(l, "Feed", "Лента");
        if !self.signed_in_or(ui, p, title) {
            return;
        }
        let now = ui.input(|i| i.time);
        // What is new comes with a visit, but not more often than every ten minutes.
        if self.social.feed_at.is_none_or(|t| now - t > 600.) {
            self.social.feed_at = Some(now);
            self.ask_feed(false);
        }
        pages::head(ui, p, title, |ui| {
            if self.social.waiting > 0 {
                ui.spinner();
            } else if button(ui, tr(l, "Refresh", "Обновить"), p, false).clicked() {
                self.social.feed_at = Some(now);
                self.ask_feed(false);
            }
        });
        let rows = self.social.feed.clone();
        if !self.social.feed_trouble.is_empty() {
            label(ui, self.social.feed_trouble.as_str(), 15., p.accent);
        } else if rows.is_empty() && self.social.waiting == 0 {
            pages::empty(
                ui,
                p,
                tr(l, "Nothing new here.", "Здесь пока пусто."),
                tr(
                    l,
                    "New tracks and reposts of the people you follow come here.",
                    "Сюда приходят новые треки и репосты тех, на кого ты подписан.",
                ),
            );
        }
        self.rows(ui, p, &rows);
        if self.social.feed_next.is_some() && self.end_of_list(ui) {
            self.ask_feed(true);
        }
    }
    /// What was heard here comes first, then what SoundCloud remembers of other places.
    pub(super) fn recently(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        let now = ui.input(|i| i.time);
        if self.account_data.is_some() && self.social.heard_at.is_none_or(|t| now - t > 1800.) {
            self.social.heard_at = Some(now);
            self.ask_heard();
        }
        let key = (
            Arc::as_ptr(&self.social.heard) as usize,
            self.social.all_heard,
        );
        let rows = self.view("recent", key, |a| {
            let mut rows: Vec<Track> = vec![];
            let here = a.state.recent.iter().filter_map(|id| a.state.find(id));
            for t in here.chain(a.social.heard.iter()) {
                if !rows.iter().any(|x| x.id == t.id) {
                    rows.push(t.clone());
                }
            }
            rows.truncate(if a.social.all_heard { 75 } else { 6 });
            rows
        });
        if rows.is_empty() {
            return;
        }
        pages::part(ui, p, tr(l, "Recently played", "Недавно играло"));
        self.rows(ui, p, &rows);
        let name = if self.social.all_heard {
            tr(l, "Show less", "Свернуть")
        } else {
            tr(l, "Show more", "Показать ещё")
        };
        if rows.len() >= 6 && button(ui, name, p, false).clicked() {
            self.social.all_heard = !self.social.all_heard;
        }
    }
    pub(super) fn track_page(&mut self, ui: &mut egui::Ui, p: Palette, id: &str) {
        let l = self.state.lang;
        if !self.signed_in_or(ui, p, tr(l, "Track", "Трек")) {
            return;
        }
        let known = self
            .social
            .tracks
            .get(id)
            .or_else(|| self.state.find(id))
            .cloned();
        // A track from a friend or from an old library comes without its facts.
        let bare = known.as_ref().is_none_or(|t| t.facts.author.is_none());
        if bare && !self.social.tracks.contains_key(id) && self.social.track_trouble.is_empty() {
            self.ask_track(id);
        }
        pages::head(ui, p, tr(l, "Track", "Трек"), |ui| {
            self.back_button(ui, p);
            if self.social.waiting > 0 {
                ui.spinner();
            }
        });
        let Some(t) = known else {
            if !self.social.track_trouble.is_empty() {
                label(ui, self.social.track_trouble.as_str(), 15., p.accent);
                if button(ui, tr(l, "Try again", "Повторить"), p, true).clicked() {
                    self.social.track_trouble.clear();
                }
            }
            return;
        };
        self.track_card(ui, p, &t);
        self.talk(ui, p, &t);
    }
    fn track_card(&mut self, ui: &mut egui::Ui, p: Palette, t: &Track) {
        let l = self.state.lang;
        let cloud = urn_of(t).is_some();
        panel(ui, p, |ui| {
            ui.horizontal(|ui| {
                let size = Vec2::splat(148.);
                let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                zone(ui, r, "track-cover", |ui| self.track_art(ui, size, p, 0, t));
                ui.add_space(8.);
                ui.vertical(|ui| {
                    label(ui, t.title.as_str(), 22., p.text);
                    let wide = ui.available_width();
                    let (r, _) = ui.allocate_exact_size(vec2(wide, 20.), Sense::hover());
                    self.author_line(ui, r, t, 15., p);
                    let f = &t.facts;
                    let mut facts: Vec<String> = t.seconds.map(format_time).into_iter().collect();
                    for (n, en, ru) in [
                        (f.plays, "plays", "прослушиваний"),
                        (f.likes, "likes", "лайков"),
                        (f.reposts, "reposts", "репостов"),
                    ] {
                        facts.extend(n.map(|n| format!("{}: {}", tr(l, en, ru), short(n))));
                    }
                    label(ui, facts.join("   ·   "), 13.5, p.soft);
                    ui.add_space(2.);
                    ui.horizontal_wrapped(|ui| {
                        let going = self.is_current(&t.id) && self.deck.playing;
                        let name = if going {
                            tr(l, "Pause", "Пауза")
                        } else {
                            tr(l, "Play", "Играть")
                        };
                        if button(ui, name, p, true).clicked() {
                            self.start(std::slice::from_ref(t), 0);
                        }
                        let place = ui.allocate_exact_size(Vec2::splat(36.), Sense::hover()).0;
                        self.heart(ui, place, t, p);
                        if !cloud {
                            return;
                        }
                        if self.social.reposted.is_none() {
                            self.ask_names("reposts");
                        }
                        let on = urn_of(t).is_some_and(|u| self.reposted(u));
                        let name = self.repost_name(t).unwrap_or_default();
                        let place = ui.allocate_exact_size(Vec2::splat(36.), Sense::hover()).0;
                        if icon_button(ui, place, "repost", Icon::Repost, name, p, on).clicked() {
                            self.repost(t);
                        }
                        let name = tr(l, "Station: similar tracks", "Станция: похожие треки");
                        let place = ui.allocate_exact_size(Vec2::splat(36.), Sense::hover()).0;
                        if icon_button(ui, place, "station", Icon::Station, name, p, false)
                            .clicked()
                        {
                            self.play_station(t);
                        }
                        if self.cloud_game()
                            && button(ui, tr(l, "Rhythm (beta)", "Ритм (бета)"), p, false).clicked()
                        {
                            self.round_for(t);
                        }
                        if button(ui, tr(l, "Copy the link", "Скопировать ссылку"), p, false)
                            .clicked()
                        {
                            self.copy_link(ui.ctx(), t);
                        }
                        if button(ui, tr(l, "On SoundCloud", "На SoundCloud"), p, false).clicked()
                        {
                            if let Source::SoundCloud(url) = &t.source {
                                self.open_official(url);
                            }
                        }
                    });
                });
            });
        });
    }
    pub(super) fn copy_link(&mut self, ctx: &egui::Context, t: &Track) {
        if let Source::SoundCloud(url) = &t.source {
            ctx.copy_text(url.clone());
            self.say("The link is copied.", "Ссылка скопирована.");
        }
    }
    /// The moment of the track that plays, when this is the one. A new comment belongs to it.
    fn moment(&self, t: &Track) -> Option<Duration> {
        self.is_current(&t.id).then(|| self.deck.position())
    }
    fn talk(&mut self, ui: &mut egui::Ui, p: Palette, t: &Track) {
        let l = self.state.lang;
        if urn_of(t).is_none() {
            return;
        }
        if !self.social.talks.contains_key(&t.id) {
            self.ask_talk(&t.id, false);
        }
        ui.add_space(4.);
        ui.horizontal(|ui| {
            ui.add_space(4.);
            let mut title = tr(l, "Comments", "Комментарии").to_owned();
            if let Some(n) = t.facts.comments {
                title += &format!(": {}", short(n));
            }
            label(ui, title, 18., p.text);
            ui.add_space(8.);
            let shown = !self.state.comments_off;
            let name = tr(l, "Show while it plays", "Показывать на волне");
            if switch(ui, "comments-on-wave", name, shown, p) {
                self.state.comments_off = shown;
                self.save();
            }
        });
        let at = self.moment(t);
        ui.horizontal(|ui| {
            let send = tr(l, "Send", "Отправить");
            let w = (ui.available_width() - 130.).max(120.);
            let hint = match at {
                Some(at) => format!(
                    "{} {}",
                    tr(l, "Write about the moment", "Напиши про момент"),
                    format_time(at.as_secs())
                ),
                None => tr(l, "Write a comment", "Написать комментарий").into(),
            };
            let resp = field(ui, "comment", &mut self.social.draft, &hint, p, w, false);
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let ready = !self.social.draft.trim().is_empty() && self.social.waiting == 0;
            if (button(ui, send, p, ready).clicked() || enter) && ready {
                self.send_comment(&t.id, at.map(|d| d.as_millis() as u64));
            }
        });
        let Some(talk) = self.social.talks.get(&t.id) else {
            return;
        };
        let (rows, more, trouble) = (talk.rows.clone(), talk.next.is_some(), &talk.trouble);
        if !trouble.is_empty() {
            label(ui, trouble.as_str(), 15., p.accent);
            if button(ui, tr(l, "Try again", "Повторить"), p, true).clicked() {
                self.social.talks.remove(&t.id);
                return;
            }
        } else if rows.is_empty() && talk.there {
            pages::empty(
                ui,
                p,
                tr(l, "No comments yet.", "Комментариев пока нет."),
                "",
            );
        }
        for c in rows.iter() {
            self.comment_line(ui, p, t, c);
        }
        if more && self.end_of_list(ui) {
            self.ask_talk(&t.id, true);
        }
    }
    fn comment_line(&mut self, ui: &mut egui::Ui, p: Palette, t: &Track, c: &Comment) {
        let wide = ui.available_width();
        let words = ui.painter().layout(
            readable(ui.ctx(), &c.text).into_owned(),
            font(14.5, 500),
            p.text,
            (wide - 78.).max(100.),
        );
        let high = words.size().y + 34.;
        let (r, _) = ui.allocate_exact_size(vec2(wide, high), Sense::hover());
        if !ui.is_rect_visible(r) {
            return;
        }
        // The words are painted, so a screen reader is told about them.
        let spoken = format!("{}: {}", c.by.name, c.text);
        ui.interact(r, ui.id().with(("said", &c.urn)), Sense::hover())
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &spoken));
        let place = Rect::from_min_size(r.min + vec2(8., 4.), Vec2::splat(36.));
        zone(ui, place, ("comment-face", &c.urn), |ui| {
            self.track_art(ui, place.size(), p, 0, &profile_page::face(&c.by))
        });
        let line = Rect::from_min_size(r.min + vec2(56., 2.), vec2(wide - 70., 20.));
        let name = ui
            .painter()
            .layout_no_wrap(c.by.name.clone(), font(13.5, 600), p.soft);
        let who = Rect::from_min_size(line.min, vec2(name.size().x.min(260.), 20.));
        let resp = ui.interact(who, ui.id().with(("who", &c.urn)), Sense::click());
        let ink = if resp.hovered() { p.text } else { p.soft };
        let left = Align2::LEFT_CENTER;
        fit(ui.painter(), who, &c.by.name, 13.5, 600, ink, left);
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.visit(&c.by);
        }
        let mut x = who.right() + 10.;
        if let Some(at) = c.at {
            // The moment it is about: a press goes there.
            let time = format_time(at / 1000);
            let chip = Rect::from_min_size(pos2(x, line.top() + 1.), vec2(46., 18.));
            let resp = interact(ui, chip, ("moment", &c.urn), &time);
            let light = if resp.hovered() { 60 } else { 28 };
            ui.painter().rect_filled(chip, 9, alpha(p.soft, light));
            fit(
                ui.painter(),
                chip,
                &time,
                11.5,
                600,
                p.text,
                Align2::CENTER_CENTER,
            );
            if resp.clicked() {
                self.play_from(t, Duration::from_millis(at));
            }
            x = chip.right() + 10.;
        }
        let day = Rect::from_min_max(pos2(x, line.top()), line.max);
        fit(ui.painter(), day, &c.day, 12., 500, p.soft, left);
        ui.painter().galley(r.min + vec2(56., 23.), words, p.text);
    }
    pub(super) fn list_page(&mut self, ui: &mut egui::Ui, p: Palette, urn: &str) {
        let l = self.state.lang;
        if !self.signed_in_or(ui, p, tr(l, "Playlist", "Плейлист")) {
            return;
        }
        if !self.social.open.contains_key(urn) {
            self.social.open.insert(urn.into(), OpenList::default());
            self.ask_list(urn, false);
        }
        let Some(o) = self.social.open.get(urn) else {
            return;
        };
        let (rows, about, more) = (o.rows.clone(), o.about.clone(), o.next.is_some());
        let trouble = o.trouble.clone();
        let title = match &about.title {
            Some(_) => about.title().to_owned(),
            None => "…".into(),
        };
        pages::head(ui, p, &title, |ui| {
            self.back_button(ui, p);
            if self.social.waiting > 0 {
                ui.spinner();
            }
            let deed = Deed::LikeList(urn.into());
            let on = self.marked(&deed, || false);
            let name = tr(l, "Like this on SoundCloud", "Лайкнуть на SoundCloud");
            let icon = if on { Icon::HeartFull } else { Icon::Heart };
            let place = ui.allocate_exact_size(Vec2::splat(36.), Sense::hover()).0;
            if icon_button(ui, place, "list-like", icon, name, p, on).clicked() {
                self.deed(deed, !on, None);
            }
            self.share_button(ui, p, &title, &rows);
            if button(ui, tr(l, "Play", "Играть"), p, true).clicked() && !rows.is_empty() {
                self.start(&rows, 0);
            }
        });
        if !trouble.is_empty() {
            label(ui, trouble, 15., p.accent);
            if button(ui, tr(l, "Try again", "Повторить"), p, true).clicked() {
                self.social.open.remove(urn);
            }
            return;
        }
        ui.horizontal(|ui| {
            ui.add_space(4.);
            let n = about.displayed_track_count();
            label(
                ui,
                format!("{}: {n}", tr(l, "Tracks", "Треков")),
                14.5,
                p.soft,
            );
            if let Some(by) = about.owner() {
                if button(ui, by.name.as_str(), p, false).clicked() {
                    self.visit(&by);
                }
            }
        });
        self.rows(ui, p, &rows);
        if more && self.end_of_list(ui) {
            self.ask_list(urn, true);
        }
    }
    // ------------------------------------------------------------ search
    pub(super) fn search_tabs(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        ui.horizontal(|ui| {
            for (what, name) in [
                (Looking::Tracks, tr(l, "Tracks", "Треки")),
                (Looking::People, tr(l, "People", "Люди")),
                (Looking::Lists, tr(l, "Playlists", "Плейлисты")),
            ] {
                if button(ui, name, p, self.social.looking == what).clicked() {
                    self.social.looking = what;
                }
            }
        });
    }
    /// People or playlists for the words in the search field.
    pub(super) fn found(&mut self, ui: &mut egui::Ui, p: Palette, query: &str) {
        let l = self.state.lang;
        let what = self.social.looking;
        let (people, lists) = (self.social.people.clone(), self.social.lists.clone());
        let there = match what {
            Looking::People => people.0 == query,
            _ => lists.0 == query,
        };
        // The words are complete once the search for tracks went out.
        if !there && self.query_at.is_none() && self.social.waiting == 0 {
            self.ask_found(what, query);
        }
        let none = match what {
            Looking::People => people.1.is_empty(),
            _ => lists.1.is_empty(),
        };
        if !there || none {
            let text = if there {
                tr(l, "Nothing found.", "Ничего не найдено.")
            } else {
                tr(l, "Searching…", "Ищу…")
            };
            pages::empty(ui, p, text, "");
            return;
        }
        if what == Looking::People {
            for x in people.1.iter() {
                self.person_line(ui, p, x);
            }
            return;
        }
        for x in lists.1.iter() {
            let Some(urn) = x.name() else { continue };
            let by = x.owner().map(|o| o.name).unwrap_or_default();
            let n = x.displayed_track_count();
            let about = format!("{by}   ·   {}: {n}", tr(l, "Tracks", "Треков"));
            let cover = Track {
                id: format!("list:{urn}"),
                title: x.title().into(),
                artist: String::new(),
                seconds: None,
                cover_url: x.cover(),
                source: Source::Demo,
                facts: Default::default(),
            };
            if self.line_row(ui, p, ("list", urn), &cover, x.title(), &about, false) {
                self.open_page(Page::List(urn.into()));
            }
        }
    }
    // ------------------------------------------------------------ the wave of the player
    pub(super) fn want_wave(&mut self, t: &Track) {
        if let Some(wave) = &t.facts.wave {
            if !self.social.waves.contains_key(&t.id) {
                self.social.waves.insert(t.id.clone(), None);
                self.ask_wave(&t.id, wave);
            }
        }
    }
    /// The loudness and the comments of the track that plays, asked for once each.
    pub(super) fn listen_closely(&mut self, seen: bool) {
        let Some(t) = self.deck.track.clone().filter(|_| seen) else {
            return;
        };
        self.want_wave(&t);
        // Somebody who only looks for the right track needs no comments.
        let stays = self.deck.playing && self.deck.position().as_secs() >= 2;
        let any = t.facts.comments != Some(0) && urn_of(&t).is_some();
        if stays && any && !self.state.comments_off && !self.social.talks.contains_key(&t.id) {
            self.ask_talk(&t.id, false);
        }
    }
    /// What somebody wrote about this moment, above the player for a few seconds.
    pub(super) fn whisper(&mut self, ui: &mut egui::Ui, plan: &desk::Plan, wave: Rect, p: Palette) {
        const STAYS: u64 = 4000;
        let Some(t) = self.deck.track.as_ref().filter(|_| self.deck.playing) else {
            return;
        };
        if self.state.comments_off || !self.toast.0.is_empty() {
            return;
        }
        let now = self.deck.position().as_millis() as u64;
        let Some(talk) = self.social.talks.get(&t.id) else {
            return;
        };
        let near = |c: &&Comment| c.at.is_some_and(|at| at <= now && now < at + STAYS);
        let Some(c) = talk.rows.iter().filter(near).max_by_key(|c| c.at) else {
            return;
        };
        let (at, length) = (c.at.unwrap_or(0), self.deck.length.unwrap_or_default());
        let part = at as f32 / (length.as_millis() as f32).max(1.);
        let name = ui
            .painter()
            .layout_no_wrap(c.by.name.clone(), font(12.5, 600), p.soft);
        let line = c.text.lines().next().unwrap_or_default();
        let line = readable(ui.ctx(), line).into_owned();
        if line.trim().is_empty() {
            return;
        }
        let words = ui
            .painter()
            .layout_no_wrap(line.clone(), font(13.5, 500), p.text);
        let most = plan.content.width().min(460.);
        let wide = (name.size().x.min(170.) + words.size().x + 40.).min(most);
        let x = (wave.left() + wave.width() * part).clamp(
            plan.content.left() + wide * 0.5,
            plan.content.right() - wide * 0.5,
        );
        let r = Rect::from_center_size(pos2(x, plan.player.top() - 26.), vec2(wide, 32.));
        surface(ui.painter(), r, p, Surface::Slab);
        let left = Align2::LEFT_CENTER;
        let who = Rect::from_min_size(
            r.min + vec2(14., 0.),
            vec2(name.size().x.min(170.), r.height()),
        );
        fit(ui.painter(), who, &c.by.name, 12.5, 600, p.soft, left);
        let rest = Rect::from_min_max(pos2(who.right() + 10., r.top()), r.max - vec2(14., 0.));
        fit(ui.painter(), rest, &line, 13.5, 500, p.text, left);
    }
    /// Where on the wave somebody wrote something, 0 to 1.
    pub(super) fn whispers(&self) -> Vec<f32> {
        let Some(t) = self.deck.track.as_ref() else {
            return vec![];
        };
        let length = self.deck.length.map_or(0., |d| d.as_millis() as f32);
        if self.state.comments_off || length < 1. {
            return vec![];
        }
        let rows = self.social.talks.get(&t.id).map(|t| t.rows.clone());
        let at = |c: &Comment| c.at.map(|at| at as f32 / length).filter(|x| *x <= 1.);
        rows.iter()
            .flat_map(|rows| rows.iter().filter_map(at))
            .collect()
    }
}
