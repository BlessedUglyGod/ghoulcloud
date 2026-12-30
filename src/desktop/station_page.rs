//! Stations and SoundCloud's own selections: Daily Drops, Weekly Wave, Your Mix. All of them come
//! ready from SoundCloud for this listener. In memory only.
use super::*;
use egui::{pos2, vec2, Align2};
use ghoulcloud::catalog::{Station, STATIONS};

const TILE: Vec2 = Vec2::new(148., 196.);
/// What a selection is, in the listener's language. SoundCloud's names stay as they are.
fn about(l: Language, s: &Station) -> String {
    if s.urn.starts_with(ghoulcloud::catalog::MIX) {
        return tr(
            l,
            "From likes, reposts and tracks close to them",
            "Из лайков, репостов и похожих треков",
        )
        .into();
    }
    let kind = s.urn.strip_prefix(STATIONS).unwrap_or_default();
    match kind.split(':').next().unwrap_or_default() {
        "new-for-you" => tr(l, "New every day", "Новое каждый день"),
        "weekly" => tr(l, "New every week", "Раз в неделю"),
        "your-moods" => tr(l, "Close to your taste", "В твоём вкусе"),
        "track-stations" => tr(l, "Station of a track", "Станция трека"),
        "artist-stations" => tr(l, "Station of an artist", "Станция автора"),
        _ => tr(l, "From SoundCloud", "От SoundCloud"),
    }
    .into()
}
fn cover(s: &Station) -> Track {
    let first = s.tracks.iter().find(|t| t.cover_url.is_some());
    Track {
        id: format!("station:{}", s.urn),
        title: s.title.clone(),
        artist: String::new(),
        seconds: None,
        cover_url: first.and_then(|t| t.cover_url.clone()),
        source: Source::Demo,
        facts: Default::default(),
    }
}
impl App {
    /// Similar tracks, starting now. A track that plays already goes on, the station follows it.
    pub(super) fn play_station(&mut self, t: &Track) {
        let Some(urn) = ghoulcloud::catalog::track_station(&t.id) else {
            return;
        };
        self.station_wanted = Some((urn.clone(), t.clone()));
        self.open_station(&urn);
        self.go_station(&urn);
    }
    pub(super) fn open_station(&mut self, urn: &str) {
        let page = Page::Station(urn.into());
        if self.page != page {
            self.back.push(self.page.clone());
            self.jump(page);
        }
    }
    /// The station is here: play it, if that is what the press was for.
    fn go_station(&mut self, urn: &str) {
        if self.station_wanted.as_ref().is_none_or(|(u, _)| u != urn) {
            return;
        }
        let Some(rows) = self.stations.get(urn).map(|s| s.tracks.clone()) else {
            return;
        };
        let Some((_, seed)) = self.station_wanted.take() else {
            return;
        };
        if rows.is_empty() {
            self.say("This station is empty.", "В этой станции пусто.");
            return;
        }
        if self.in_room() {
            let title = format!(
                "{}: {}",
                tr(self.state.lang, "Station", "Станция"),
                seed.title
            );
            self.share_list(&title, &rows);
            return;
        }
        if self.is_current(&seed.id) && (self.deck.playing || self.deck.loading) {
            let mut all = vec![seed.clone()];
            all.extend(rows.iter().filter(|t| t.id != seed.id).cloned());
            self.follow_with(&all);
        } else {
            let at = rows.iter().position(|t| !self.is_current(&t.id));
            self.start(&rows, at.unwrap_or(0));
        }
    }
    pub(super) fn station_came(
        &mut self,
        urn: String,
        result: Result<Station, String>,
        session: api::Session,
    ) {
        self.busy.station = false;
        if self.account.is_none() {
            return;
        }
        self.account = Some(session);
        match result {
            Ok(s) => {
                self.station_trouble.clear();
                self.stations.insert(urn.clone(), s);
                self.go_station(&urn);
            }
            Err(e) => {
                self.station_wanted = None;
                self.station_trouble = words(self.state.lang, &e);
            }
        }
    }
    pub(super) fn station_liked(&mut self, urn: &str, on: bool, result: Result<(), String>) {
        self.busy.station = false;
        match result {
            Ok(()) => {
                self.liked_stations.retain(|s| s.urn != urn);
                if on {
                    if let Some(s) = self.stations.get(urn) {
                        self.liked_stations.insert(0, s.clone());
                    }
                    self.say("Station liked.", "Станция в лайкнутых.");
                } else {
                    self.say("Like removed.", "Лайк убран.");
                }
            }
            Err(e) => self.status = words(self.state.lang, &e),
        }
    }
    fn station_like(&mut self, ui: &mut egui::Ui, r: Rect, urn: &str, p: Palette) {
        let l = self.state.lang;
        let on = self.liked_stations.iter().any(|s| s.urn == urn);
        let name = if on {
            tr(
                l,
                "Remove the like on SoundCloud",
                "Убрать лайк на SoundCloud",
            )
        } else {
            tr(l, "Like this on SoundCloud", "Лайкнуть на SoundCloud")
        };
        let icon = if on { Icon::HeartFull } else { Icon::Heart };
        if icon_button(ui, r, ("station-like", urn), icon, name, p, on).clicked() {
            self.like_station(urn, !on);
        }
    }
    pub(super) fn station_page(&mut self, ui: &mut egui::Ui, p: Palette, urn: &str) {
        let l = self.state.lang;
        if self.account_data.is_none() {
            pages::head(ui, p, tr(l, "Station", "Станция"), |_| {});
            self.sign_in(ui, p, true);
            return;
        }
        self.want_liked_stations();
        let known = self.stations.get(urn).cloned();
        if known.is_none() && !self.busy.station && self.station_trouble.is_empty() {
            self.ask_station(urn);
        }
        let mix = ghoulcloud::catalog::mix_of(urn);
        let title = match mix {
            Some(u) if self.my_urn() == Some(u) => tr(l, "My station", "Моя станция").to_owned(),
            Some(u) => {
                let who = self.visits.get(u).and_then(|v| v.profile.as_ref());
                let who = who.map_or("…", |x| x.name.as_str());
                format!("{} + {who}", tr(l, "Mix tastes: you", "Смешать вкусы: ты"))
            }
            None => known.as_ref().map_or("…", |s| s.title.as_str()).to_owned(),
        };
        pages::head(ui, p, &title, |ui| {
            if button(ui, tr(l, "Back", "Назад"), p, false).clicked() {
                let page = self.back.pop().unwrap_or(Page::Home);
                self.jump(page);
            }
            if self.busy.station {
                ui.spinner();
            }
            let Some(s) = &known else { return };
            if mix.is_none() {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(38.), Sense::hover());
                self.station_like(ui, r, urn, p);
            } else if button(ui, tr(l, "Mix again", "Перемешать"), p, false).clicked() {
                self.stations.remove(urn);
            }
            self.share_button(ui, p, &title, &s.tracks);
            if button(ui, tr(l, "Play", "Играть"), p, true).clicked()
                && !s.tracks.is_empty()
                && !self.is_current(&s.tracks[0].id)
            {
                self.start(&s.tracks, 0);
            }
        });
        if !self.station_trouble.is_empty() {
            label(ui, self.station_trouble.as_str(), 15., p.accent);
            if button(ui, tr(l, "Try again", "Повторить"), p, true).clicked() {
                self.station_trouble.clear();
            }
            return;
        }
        let Some(s) = known else { return };
        ui.horizontal(|ui| {
            ui.add_space(4.);
            label(ui, about(l, &s), 14.5, p.soft);
        });
        if s.tracks.is_empty() {
            let text = tr(l, "No tracks to show.", "Нет треков для показа.");
            pages::empty(ui, p, text, "");
        }
        self.rows(ui, p, &s.tracks);
    }
    /// A shelf of covers. Wraps into as many lines as it needs.
    pub(super) fn station_tiles(&mut self, ui: &mut egui::Ui, p: Palette, all: &[Station]) {
        let l = self.state.lang;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(10., 10.);
            for s in all {
                let (r, _) = ui.allocate_exact_size(TILE, Sense::hover());
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let what = about(l, s);
                let resp = interact(ui, r, ("tile", &s.urn), &format!("{}. {what}", s.title));
                let feedback = motion::alive(&resp, true, None);
                row_face(ui.painter(), r, p, feedback.light, false);
                if resp.has_focus() {
                    focus_ring(ui.painter(), r.shrink(2.), p);
                }
                let art = Rect::from_min_size(r.min + vec2(8., 8.), Vec2::splat(TILE.x - 16.));
                zone(ui, art, ("tile-art", &s.urn), |ui| {
                    self.track_art(ui, art.size(), p, 0, &cover(s))
                });
                let text = Rect::from_min_size(
                    pos2(r.left() + 10., art.bottom() + 6.),
                    vec2(TILE.x - 20., 20.),
                );
                let left = Align2::LEFT_CENTER;
                fit(ui.painter(), text, &s.title, 14.5, 600, p.text, left);
                let below = text.translate(vec2(0., 18.));
                fit(ui.painter(), below, &what, 12., 500, p.soft, left);
                if feedback.clicked {
                    self.stations.insert(s.urn.clone(), s.clone());
                    self.open_station(&s.urn);
                }
            }
        });
    }
    /// SoundCloud's selections for this listener, at the top of Home.
    pub(super) fn picks(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        if self.my_urn().is_none() {
            return;
        }
        let now = ui.input(|i| i.time);
        // They change once a day or less.
        if self.picks_at.is_none_or(|t| now - t > 6. * 3600.) && !self.busy.picks {
            self.picks_at = Some(now);
            self.ask_picks();
        }
        if self.picks.is_empty() {
            return;
        }
        pages::part(
            ui,
            p,
            tr(
                l,
                "Made for you by SoundCloud",
                "Подборки SoundCloud для тебя",
            ),
        );
        let all = self.picks.clone();
        self.station_tiles(ui, p, &all);
    }
    fn want_liked_stations(&mut self) {
        if !self.liked_asked && !self.busy.station {
            self.liked_asked = true;
            self.ask_liked_stations();
        }
    }
    /// Liked stations, a part of Favorites.
    pub(super) fn liked_stations_part(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        self.want_liked_stations();
        if self.busy.station && self.liked_stations.is_empty() {
            ui.spinner();
            return;
        }
        if self.liked_stations.is_empty() {
            pages::empty(
                ui,
                p,
                tr(l, "No liked stations yet.", "Лайкнутых станций пока нет."),
                tr(
                    l,
                    "Press the station button next to a track, then the heart on the station's page.",
                    "Нажми кнопку станции рядом с треком, а на её странице сердце.",
                ),
            );
            return;
        }
        let all = self.liked_stations.clone();
        self.station_tiles(ui, p, &all);
    }
}
