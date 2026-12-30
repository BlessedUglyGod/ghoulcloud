//! Profiles on SoundCloud: the listener's own and other people's. Kept in memory.
use super::*;
use egui::{pos2, vec2, Align2};
use ghoulcloud::catalog::{Profile, ProviderPlaylist, Sheet, Shelf};
use ghoulcloud::together::Op;

/// One visited profile and what was opened in it.
#[derive(Default)]
pub(super) struct Visit {
    pub profile: Option<Profile>,
    pub shelves: HashMap<Shelf, Shelved>,
    pub trouble: String,
}
#[derive(Default)]
pub(super) struct Shelved {
    pub tracks: Arc<Vec<Track>>,
    pub lists: Vec<ProviderPlaylist>,
    pub people: Arc<Vec<Profile>>,
    pub next: Option<url::Url>,
}
impl Shelved {
    fn add(&mut self, s: Sheet) {
        ghoulcloud::catalog::merge_unique(Arc::make_mut(&mut self.tracks), s.tracks);
        self.lists.extend(s.lists);
        let people = Arc::make_mut(&mut self.people);
        for x in s.people {
            if !people.iter().any(|y| y.urn == x.urn) {
                people.push(x);
            }
        }
        self.next = s.next;
    }
}
pub(super) fn face(x: &Profile) -> Track {
    Track {
        id: format!("user:{}", x.urn),
        title: x.name.clone(),
        artist: String::new(),
        seconds: None,
        cover_url: x.avatar.clone(),
        source: Source::Demo,
        facts: Default::default(),
    }
}
fn count(l: Language, n: Option<u64>, en: &str, ru: &str) -> Option<String> {
    n.map(|n| format!("{}: {n}", if l == Language::Russian { ru } else { en }))
}
impl App {
    pub(super) fn my_urn(&self) -> Option<&str> {
        Some(self.account_data.as_ref()?.me.as_ref()?.urn.as_str())
    }
    pub(super) fn visit(&mut self, x: &Profile) {
        let v = self.visits.entry(x.urn.clone()).or_default();
        v.profile.get_or_insert_with(|| x.clone());
        self.visit_urn(&x.urn);
    }
    pub(super) fn visit_urn(&mut self, urn: &str) {
        let page = Page::Profile(urn.into());
        if self.page == page {
            return;
        }
        self.back.push(self.page.clone());
        if self.back.len() > 50 {
            self.back.remove(0);
        }
        self.shelf = Shelf::Tracks;
        self.jump(page);
    }
    pub(super) fn go_back(&mut self) {
        let page = self.back.pop().unwrap_or(Page::CloudLibrary);
        self.jump(page);
    }
    /// An answer about somebody's profile.
    pub(super) fn visited(
        &mut self,
        urn: String,
        what: Option<(Shelf, bool)>,
        result: Result<Sheet, String>,
        session: api::Session,
    ) {
        self.busy.profile = false;
        if self.account.is_none() {
            return;
        }
        self.account = Some(session);
        let l = self.state.lang;
        let v = self.visits.entry(urn).or_default();
        match (result, what) {
            (Ok(mut s), None) => {
                v.trouble.clear();
                v.profile = s.people.pop().or(v.profile.take());
            }
            (Ok(s), Some((shelf, append))) => {
                v.trouble.clear();
                if !append {
                    v.shelves.remove(&shelf);
                }
                v.shelves.entry(shelf).or_default().add(s);
            }
            (Err(e), _) => v.trouble = words(l, &e),
        }
    }
    fn person_here(&self, urn: &str) -> Option<ghoulcloud::together::Person> {
        self.together
            .people
            .iter()
            .find(|x| x.urn.as_deref() == Some(urn))
            .cloned()
    }
    fn call_button(&mut self, ui: &mut egui::Ui, p: Palette, urn: &str) {
        let l = self.state.lang;
        let Some(x) = self.person_here(urn) else {
            return;
        };
        let name = tr(l, "Call to listen together", "Позвать слушать вместе");
        if button(ui, name, p, true).clicked() {
            self.party.ask(Op::Call { id: x.id });
            self.say("Called.", "Приглашение отправлено.");
        }
    }
    pub(super) fn profile_page(&mut self, ui: &mut egui::Ui, p: Palette, urn: &str) {
        let l = self.state.lang;
        if self.account_data.is_none() {
            pages::head(ui, p, tr(l, "Profile", "Профиль"), |_| {});
            self.sign_in(ui, p, true);
            return;
        }
        let v = self.visits.entry(urn.into()).or_default();
        let (known, trouble) = (v.profile.clone(), v.trouble.clone());
        let opened = v.shelves.contains_key(&self.shelf);
        // The short form in a list has no counts and no text: ask for the whole one.
        if !self.busy.profile && trouble.is_empty() {
            if known.as_ref().is_none_or(|x| x.followers.is_none()) {
                self.ask_profile(urn, None);
            } else if !opened {
                self.ask_profile(urn, Some((self.shelf, None)));
            }
        }
        let title = known.as_ref().map_or("…", |x| x.name.as_str()).to_owned();
        let link = known.as_ref().and_then(|x| x.link.clone());
        let me = self.my_urn() == Some(urn);
        pages::head(ui, p, &title, |ui| {
            if button(ui, tr(l, "Back", "Назад"), p, false).clicked() {
                self.go_back();
            }
            if let Some(url) = &link {
                let name = tr(l, "On SoundCloud", "На SoundCloud");
                if button(ui, name, p, false).clicked() && api::open_page(url).is_err() {
                    self.say("Could not open the browser.", "Не удалось открыть браузер.");
                }
            }
            if self.busy.profile {
                ui.spinner();
            }
        });
        if let Some(x) = &known {
            panel(ui, p, |ui| {
                ui.horizontal(|ui| {
                    let size = Vec2::splat(92.);
                    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                    zone(ui, r, ("avatar", &x.urn), |ui| {
                        self.track_art(ui, size, p, 0, &face(x))
                    });
                    ui.add_space(6.);
                    ui.vertical(|ui| {
                        if !x.place.is_empty() {
                            label(ui, &x.place, 14.5, p.soft);
                        }
                        if !x.about.is_empty() {
                            label(ui, &x.about, 14., p.text);
                        }
                        ui.horizontal(|ui| {
                            if me {
                                label(ui, tr(l, "This is you", "Это ты"), 14., p.soft);
                            } else {
                                self.follow_button(ui, p, urn);
                            }
                            self.call_button(ui, p, urn);
                            if !me && self.in_club() {
                                let name = tr(l, "Write", "Написать");
                                if button(ui, name, p, false).clicked() {
                                    self.write_to(urn);
                                }
                            }
                            let mix = if me {
                                tr(l, "My station", "Моя станция")
                            } else {
                                tr(l, "Mix tastes", "Смешать вкусы")
                            };
                            if button(ui, mix, p, me).clicked() {
                                self.station_trouble.clear();
                                self.open_station(&format!("{}{urn}", ghoulcloud::catalog::MIX));
                            }
                            // SoundCloud has a station only for those who publish something.
                            let number = urn.rsplit(':').next().unwrap_or_default();
                            let station = format!(
                                "{}artist-stations:{number}",
                                ghoulcloud::catalog::STATIONS
                            );
                            let name = tr(l, "Station of this artist", "Станция автора");
                            let artist = !me && x.tracks.is_some_and(|n| n > 0);
                            if artist && button(ui, name, p, false).clicked() {
                                self.station_trouble.clear();
                                self.open_station(&station);
                            }
                        });
                    });
                });
            });
        }
        let x = known.unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            for (shelf, name) in [
                (Shelf::Tracks, count(l, x.tracks, "Tracks", "Треки")),
                (Shelf::Reposts, None),
                (Shelf::Likes, None),
                (Shelf::Playlists, None),
                (
                    Shelf::Followers,
                    count(l, x.followers, "Followers", "Подписчики"),
                ),
                (
                    Shelf::Followings,
                    count(l, x.followings, "Following", "Подписки"),
                ),
            ] {
                let plain = match shelf {
                    Shelf::Tracks => tr(l, "Tracks", "Треки"),
                    Shelf::Reposts => tr(l, "Reposts", "Репосты"),
                    Shelf::Likes => tr(l, "Likes", "Лайки"),
                    Shelf::Playlists => tr(l, "Playlists", "Плейлисты"),
                    Shelf::Followers => tr(l, "Followers", "Подписчики"),
                    Shelf::Followings => tr(l, "Following", "Подписки"),
                };
                let name = name.unwrap_or_else(|| plain.into());
                if button(ui, name, p, self.shelf == shelf).clicked() {
                    self.shelf = shelf;
                }
            }
        });
        if !trouble.is_empty() {
            label(ui, &trouble, 15., p.accent);
            if button(ui, tr(l, "Try again", "Повторить"), p, true).clicked() {
                if let Some(v) = self.visits.get_mut(urn) {
                    v.trouble.clear();
                }
            }
            return;
        }
        let Some(s) = self
            .visits
            .get(urn)
            .and_then(|v| v.shelves.get(&self.shelf))
        else {
            return;
        };
        let more = s.next.clone();
        let (tracks, people) = (s.tracks.clone(), s.people.clone());
        let lists: Vec<_> = s
            .lists
            .iter()
            .map(|x| (x.title().to_owned(), x.displayed_track_count(), x.cover()))
            .collect();
        if tracks.is_empty() && people.is_empty() && lists.is_empty() && more.is_none() {
            pages::empty(ui, p, tr(l, "Nothing here.", "Здесь пусто."), "");
        }
        if !tracks.is_empty() {
            self.share_button(ui, p, &title, &tracks);
            self.rows(ui, p, &tracks);
        }
        for (i, (name, n, picture)) in lists.iter().enumerate() {
            let about = format!("{}: {n}", tr(l, "Tracks", "Треков"));
            let cover = Track {
                id: format!("set:{urn}:{i}"),
                title: name.clone(),
                artist: String::new(),
                seconds: None,
                cover_url: picture.clone(),
                source: Source::Demo,
                facts: Default::default(),
            };
            if self.line_row(ui, p, ("set", i), &cover, name, &about, false) {
                self.back.push(self.page.clone());
                self.jump(Page::ProfileList(urn.into(), i));
            }
        }
        for x in people.iter() {
            self.person_line(ui, p, x);
        }
        if let Some(next) = more {
            let (end, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::hover());
            if self.busy.profile {
                zone(ui, end, "more-shelf", |ui| ui.spinner());
            } else if ui.is_rect_visible(end) {
                // The end came into view: the next page loads by itself.
                self.ask_profile(urn, Some((self.shelf, Some(next))));
            }
        }
    }
    pub(super) fn profile_list_page(&mut self, ui: &mut egui::Ui, p: Palette, urn: &str, i: usize) {
        let l = self.state.lang;
        let list = self
            .visits
            .get(urn)
            .and_then(|v| v.shelves.get(&Shelf::Playlists))
            .and_then(|s| s.lists.get(i));
        let Some((title, rows)) = list.map(|x| (x.title().to_owned(), Arc::new(x.track_entries())))
        else {
            self.go_back();
            return;
        };
        pages::head(ui, p, &title, |ui| {
            if button(ui, tr(l, "Back", "Назад"), p, false).clicked() {
                self.go_back();
            }
            self.share_button(ui, p, &title, &rows);
        });
        if rows.is_empty() {
            let text = tr(l, "No tracks to show.", "Нет треков для показа.");
            pages::empty(ui, p, text, "");
        }
        self.rows(ui, p, &rows);
    }
    pub(super) fn person_line(&mut self, ui: &mut egui::Ui, p: Palette, x: &Profile) {
        let l = self.state.lang;
        let here = self.person_here(&x.urn).is_some();
        let mut about = count(l, x.followers, "Followers", "Подписчики").unwrap_or_default();
        if !x.place.is_empty() {
            about = format!("{}   ·   {about}", x.place);
        }
        if self.line_row(ui, p, ("person", &x.urn), &face(x), &x.name, &about, here) {
            self.visit(x);
        }
    }
    /// A row with a picture and two lines. True when it was pressed.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn line_row(
        &mut self,
        ui: &mut egui::Ui,
        p: Palette,
        id: impl std::hash::Hash + Copy,
        art: &Track,
        title: &str,
        about: &str,
        here: bool,
    ) -> bool {
        let (r, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), track_rows::ROW), Sense::hover());
        if !ui.is_rect_visible(r) {
            return false;
        }
        let l = self.state.lang;
        let mark = tr(l, "in NullCloud now", "сейчас в NullCloud");
        let spoken = format!("{title}. {about}{}", if here { mark } else { "" });
        let resp = interact(ui, r, ("line", id), &spoken);
        let feedback = motion::alive(&resp, true, None);
        row_face(ui.painter(), r, p, feedback.light, false);
        if resp.has_focus() {
            focus_ring(ui.painter(), r.shrink(2.), p);
        }
        let place = Rect::from_min_size(r.min + vec2(8., 6.), Vec2::splat(42.));
        zone(ui, place, ("line-art", id), |ui| {
            self.track_art(ui, place.size(), p, 0, art)
        });
        let text = Rect::from_min_max(
            pos2(place.right() + 12., r.top() + 6.),
            pos2(r.right() - if here { 170. } else { 14. }, r.top() + 29.),
        );
        let left = Align2::LEFT_CENTER;
        fit(ui.painter(), text, title, 15.5, 600, p.text, left);
        let below = text.translate(vec2(0., 20.));
        fit(ui.painter(), below, about, 13., 500, p.soft, left);
        if here {
            let side = Rect::from_min_max(pos2(r.right() - 164., r.top()), r.max - vec2(14., 0.));
            let right = Align2::RIGHT_CENTER;
            fit(ui.painter(), side, mark, 13., 600, p.accent, right);
        }
        feedback.clicked
    }
}
