//! Track rows. The whole row is the button: a local file plays, a catalog track opens SoundCloud.
use super::*;
use egui::{pos2, vec2, Align2};
pub(super) const ROW: f32 = 54.;
const GAP: f32 = 5.;
impl App {
    pub(super) fn artist<'a>(&self, t: &'a Track) -> &'a str {
        if t.artist == Track::NO_ARTIST {
            tr(self.state.lang, "Unknown artist", "Артист не указан")
        } else {
            &t.artist
        }
    }
    /// SoundCloud asks for a way back to the original wherever its tracks are shown.
    pub(super) fn official_link(&mut self, ui: &mut egui::Ui, r: Rect, t: &Track) {
        let l = self.state.lang;
        let Source::SoundCloud(url) = &t.source else {
            return;
        };
        let name = tr(
            l,
            "Open this track on SoundCloud",
            "Открыть этот трек на SoundCloud",
        );
        if interact(ui, r, ("official", &t.id), name)
            .on_hover_text(name)
            .clicked()
        {
            self.open_official(url);
        }
    }
    /// A heart for a SoundCloud track is a like on SoundCloud. Files from this PC, and what was
    /// kept here before that was possible, have a heart of their own.
    pub(super) fn heart(&mut self, ui: &mut egui::Ui, r: Rect, t: &Track, p: Palette) {
        let l = self.state.lang;
        let here = self.state.liked.contains(&t.id);
        let cloud = social::urn_of(t).filter(|_| self.account.is_some());
        let there = self.loved_there(t);
        let on = here || there;
        let name = match (cloud.is_some(), on) {
            (true, true) => tr(
                l,
                "Take the like back on SoundCloud",
                "Убрать лайк на SoundCloud",
            ),
            (true, false) => tr(l, "Like on SoundCloud", "Лайкнуть на SoundCloud"),
            (false, true) => tr(l, "Remove from Favorites", "Убрать из избранного"),
            (false, false) => tr(l, "Add to Favorites", "В избранное"),
        };
        let kind = if on { Icon::HeartFull } else { Icon::Heart };
        if !icon_button(ui, r, ("heart", &t.id), kind, name, p, on).clicked() {
            return;
        }
        if let Some(urn) = cloud.map(str::to_owned) {
            if here {
                self.state.toggle_like(&t.id);
                self.save();
            }
            if there || !here {
                self.deed(ghoulcloud::catalog::Deed::Like(urn), !on, Some(t));
            }
            return;
        }
        if self.state.saved(&t.id).is_none() {
            self.state.insert(t.clone());
        }
        self.state.toggle_like(&t.id);
        self.save();
    }
    /// Only the visible part of a long list is laid out and drawn.
    pub(super) fn rows(&mut self, ui: &mut egui::Ui, p: Palette, tracks: &Arc<Vec<Track>>) {
        if tracks.is_empty() {
            return;
        }
        let w = ui.available_width();
        let step = ROW + GAP;
        let (all, _) =
            ui.allocate_exact_size(vec2(w, tracks.len() as f32 * step - GAP), Sense::hover());
        let clip = ui.clip_rect();
        let from = (((clip.top() - all.top()) / step).floor().max(0.)) as usize;
        let to = (((clip.bottom() - all.top()) / step).ceil().max(0.) as usize).min(tracks.len());
        for i in from..to {
            let r = Rect::from_min_size(all.min + vec2(0., i as f32 * step), vec2(w, ROW));
            // A child without its own allocation: the space for all rows is already taken.
            let mut line = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt((&tracks[i].id, i))
                    .max_rect(r),
            );
            self.row(&mut line, p, tracks, i, r);
        }
    }
    fn row(&mut self, ui: &mut egui::Ui, p: Palette, tracks: &Arc<Vec<Track>>, i: usize, r: Rect) {
        let l = self.state.lang;
        let t = &tracks[i];
        let local = matches!(&t.source, Source::Local(_));
        let current = self.is_current(&t.id);
        let going = current && (self.deck.playing || self.deck.loading);
        let hint = if going {
            tr(l, "Pause", "Пауза")
        } else {
            tr(l, "Play here", "Играть здесь")
        };
        // Registered first: the small buttons that come later stay on top of it.
        let resp = ui.interact(r, ui.id().with("row"), Sense::click());
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                format!("{}: {}, {}", hint, t.title, self.artist(t)),
            )
        });
        let feedback = motion::alive(&resp, true, None);
        let a = ui.painter();
        row_face(a, r, p, feedback.light, current);
        if resp.has_focus() {
            focus_ring(a, r.shrink(2.), p);
        }
        let art = Rect::from_min_size(r.min + vec2(8., 6.), Vec2::splat(42.));
        zone(ui, art, "art", |ui| self.track_art(ui, art.size(), p, i, t));
        if feedback.light > 0.001 || current {
            let k = feedback.light.max(if current { 0.75 } else { 0. });
            ui.painter()
                .rect_filled(art, cover_round(art.size()), alpha(p.bg, (165. * k) as u8));
            icon(
                ui.painter(),
                Rect::from_center_size(art.center(), Vec2::splat(22.)),
                if going { Icon::Pause } else { Icon::Play },
                alpha(C::WHITE, (255. * k) as u8),
            );
        }

        // Buttons from the right edge inwards, the same places in every list.
        let cy = r.center().y;
        let mut x = r.right() - 6.;
        let mut slot = |w: f32| {
            x -= w;
            Rect::from_center_size(pos2(x + w * 0.5, cy), Vec2::splat(w.min(34.)))
        };
        let more = slot(36.);
        self.row_menu(ui, more, t, p);
        {
            let add = slot(36.);
            if icon_button(
                ui,
                add,
                "queue",
                Icon::Plus,
                tr(l, "Play next: add to the queue", "Добавить в очередь"),
                p,
                false,
            )
            .clicked()
            {
                self.queue_add(t);
            }
        }
        let heart = slot(36.);
        self.heart(ui, heart, t, p);
        let mut from = heart.left();
        if !local {
            let station = slot(36.);
            from = station.left();
            let name = tr(l, "Station: similar tracks", "Станция: похожие треки");
            if icon_button(ui, station, "station", Icon::Station, name, p, false).clicked() {
                self.play_station(t);
            }
        }
        let time = Rect::from_min_max(pos2(from - 56., r.top()), pos2(from - 8., r.bottom()));
        let a = ui.painter();
        fit(
            a,
            time,
            &t.seconds.map(format_time).unwrap_or_default(),
            12.5,
            500,
            p.soft,
            Align2::RIGHT_CENTER,
        );
        let mut end = time.left() - 8.;
        if !local {
            let tag = Rect::from_min_max(pos2(end - 92., cy - 11.), pos2(end, cy + 11.));
            a.rect_filled(tag, 11, alpha(p.soft, 22));
            fit(
                a,
                tag,
                "SoundCloud",
                11.5,
                600,
                p.soft,
                Align2::CENTER_CENTER,
            );
            self.official_link(ui, tag, t);
            end = tag.left() - 10.;
        }
        let a = ui.painter();
        let text = Rect::from_min_max(
            pos2(art.right() + 12., r.top() + 6.),
            pos2(end, r.top() + 29.),
        );
        fit(
            a,
            text,
            &t.title,
            15.5,
            600,
            if current { p.accent } else { p.text },
            Align2::LEFT_CENTER,
        );
        self.author_line(ui, text.translate(vec2(0., 20.)), t, 13., p);
        if feedback.clicked {
            self.start(tracks, i);
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    fn row_menu(&mut self, ui: &mut egui::Ui, r: Rect, t: &Track, p: Palette) {
        let l = self.state.lang;
        let resp = icon_button(ui, r, "more", Icon::More, tr(l, "More", "Ещё"), p, false);
        let id = ui.id().with("menu");
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(id));
        }
        let inside = egui::PopupCloseBehavior::CloseOnClick;
        egui::popup_below_widget(ui, id, &resp, inside, |ui| {
            ui.set_min_width(230.);
            ui.spacing_mut().interact_size.y = 32.;
            let item = |ui: &mut egui::Ui, s: String| {
                ui.add_sized(
                    [ui.available_width(), 32.],
                    egui::Button::new(R::new(s).font(font(14., 500))).frame(false),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            };
            let mut any = false;
            let game = match t.source {
                Source::Local(_) => Some(tr(l, "Rhythm", "Ритм")),
                Source::SoundCloud(_) if self.cloud_game() => {
                    Some(tr(l, "Rhythm (beta)", "Ритм (бета)"))
                }
                _ => None,
            };
            if let Some(name) = game {
                any = true;
                if item(ui, name.into()) {
                    self.round_for(t);
                }
            }
            if let Source::SoundCloud(url) = &t.source {
                any = true;
                if self.account_data.is_some() && social::urn_of(t).is_some() {
                    let name = tr(l, "Comments and details", "Комментарии и подробности");
                    if item(ui, name.into()) {
                        self.open_track(&t.id);
                    }
                    if let Some(urn) = t.facts.author.clone() {
                        if item(ui, tr(l, "Profile of the author", "Профиль автора").into())
                        {
                            self.visit_urn(&urn);
                        }
                    }
                    if let Some(name) = self.repost_name(t) {
                        if item(ui, name.into()) {
                            self.repost(t);
                        }
                    }
                }
                if item(ui, tr(l, "Copy the link", "Скопировать ссылку").into()) {
                    self.copy_link(ui.ctx(), t);
                }
                if item(
                    ui,
                    tr(l, "Open on SoundCloud", "Открыть на SoundCloud").into(),
                ) {
                    self.open_official(url);
                }
            }
            for j in 0..self.state.playlists.len() {
                let n = self.state.playlists[j].name.clone();
                if self.state.playlists[j].tracks.contains(&t.id) {
                    continue;
                }
                any = true;
                if item(ui, format!("{} «{n}»", tr(l, "Add to", "В плейлист"))) {
                    if self.state.saved(&t.id).is_none() {
                        self.state.insert(t.clone());
                    }
                    self.state.add_to_playlist(j, &t.id);
                    self.save();
                    self.status = format!("{} «{n}»", tr(l, "Added to", "Добавлено в"));
                }
            }
            if let Page::Playlist(j) = self.page {
                any = true;
                if item(
                    ui,
                    tr(l, "Remove from this playlist", "Убрать из плейлиста").into(),
                ) {
                    if let Some(pl) = self.state.playlists.get_mut(j) {
                        pl.tracks.retain(|x| x != &t.id);
                    }
                    self.save();
                }
            }
            if self.state.saved(&t.id).is_some() {
                any = true;
                let s = tr(l, "Remove from the library", "Убрать из фонотеки");
                if item(ui, s.into()) {
                    self.remove_track(&t.id);
                }
            }
            if !any {
                label(
                    ui,
                    tr(
                        l,
                        "Create a playlist on the left first.",
                        "Сначала создай плейлист слева.",
                    ),
                    13.5,
                    p.soft,
                );
            }
        });
    }
}
