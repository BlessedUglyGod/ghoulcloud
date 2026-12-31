//! One frame: take in what happened, then draw. Frames are requested only when something changes.
use super::*;
use ghoulcloud::catalog::Deed;
/// How long a message stays above the player.
const TOAST: f64 = 6.;
impl App {
    fn signed_in(&mut self, session: api::Session, data: api::AccountData) {
        if session.by_server() {
            // Search runs with the listener's own access: no key is needed for it.
            self.token = Some(session.clone());
        }
        self.state.enter(&data.key);
        // The owner's own key plays with the access of the app, everybody else with their own.
        let by_server = session.by_server();
        api::set_voice(if by_server {
            Some(session.clone())
        } else {
            self.token.clone()
        });
        self.account = Some(session);
        self.account_data = Some(data);
        self.account_trouble.clear();
        self.save();
    }
    /// Without an account no catalog track may go on playing or wait in the queue.
    pub(super) fn silence_cloud(&mut self) {
        api::set_voice(None);
        if self
            .current()
            .is_some_and(|t| matches!(t.source, Source::SoundCloud(_)))
        {
            self.engine.stop();
        }
        self.state.drop_cloud();
        self.invites = None;
        self.invite_edit = None;
        self.visits.clear();
        self.social = Default::default();
        self.stations.clear();
        self.station_wanted = None;
        self.station_trouble.clear();
        self.picks.clear();
        self.picks_at = None;
        self.liked_stations.clear();
        self.liked_asked = false;
        self.send_plan();
    }
    /// The sign-in ended without the listener's wish. What they saved waits, out of sight.
    fn signed_out(&mut self) {
        if self.account.take().is_some_and(|s| s.by_server()) {
            self.token = None;
        }
        self.account_data = None;
        self.state.viewer = None;
        self.silence_cloud();
        self.rev += 1;
        if matches!(
            self.page,
            Page::CloudPlaylist(_)
                | Page::Profile(_)
                | Page::ProfileList(..)
                | Page::Station(_)
                | Page::Feed
                | Page::Track(_)
                | Page::List(_)
        ) {
            self.jump(Page::CloudLibrary);
        }
    }
    fn take_in(&mut self, ctx: &egui::Context, event: Event) {
        let l = self.state.lang;
        match event {
            Event::Connected(result, typed) => {
                self.busy.app = false;
                match result {
                    Ok(token) => {
                        self.token = Some(token);
                        if typed {
                            self.client_id.clear();
                            self.say(
                                "SoundCloud connected. The keys are protected on this PC.",
                                "SoundCloud подключён. Ключи защищены на этом ПК.",
                            );
                        }
                        self.restore_account();
                    }
                    Err(e) => self.status = words(l, &e),
                }
            }
            Event::LoginPage(page) => self.login_page = Some(page),
            Event::Account(result) => {
                self.busy.account = false;
                self.login_page = None;
                let cancelled = self
                    .login_cancel
                    .take()
                    .is_some_and(|flag| flag.load(Ordering::Acquire));
                match result {
                    _ if cancelled => {
                        api::forget_account();
                        self.say("Sign-in cancelled.", "Вход отменён.");
                    }
                    Ok((session, data)) => {
                        self.status = format!(
                            "{} {}",
                            tr(l, "Signed in as", "Вход выполнен:"),
                            data.username
                        );
                        self.invite.clear();
                        self.signed_in(session, data);
                        self.jump(Page::Likes);
                    }
                    // The reason stays on the page: the listener was in the browser when it came.
                    Err(e) => {
                        // SoundCloud let the listener in and only the likes did not come: the
                        // sign-in is on the disk already and stays.
                        self.restore_account();
                        self.account_trouble = words(l, &e);
                    }
                }
            }
            Event::AccountDisconnected(result) => {
                self.busy.account = false;
                let again = std::mem::take(&mut self.switch);
                match result {
                    Ok(()) if again => {}
                    Ok(()) => self.say(
                        "Signed out. Access is revoked, likes are removed from this app.",
                        "Выход выполнен. Доступ отозван, лайки убраны из приложения.",
                    ),
                    Err(e) => self.status = words(l, &e),
                }
                if again {
                    self.login_account();
                }
            }
            Event::AccountRefresh(result, session, quiet) => {
                self.busy.account = false;
                match result {
                    Ok(data) => {
                        if !quiet {
                            self.say(
                                "Likes and playlists updated.",
                                "Лайки и плейлисты обновлены.",
                            );
                        }
                        // Fresh news about likes is better than what was pressed here.
                        let likes = |d: &Deed| matches!(d, Deed::Like(_));
                        self.social.marks.retain(|d, _| !likes(d));
                        self.signed_in(session, data);
                    }
                    Err(e) => {
                        // An expired sign-in is over. A lost network is not.
                        if e == ghoulcloud::service::EXPIRED {
                            self.signed_out();
                        } else {
                            self.account = Some(session);
                        }
                        self.account_trouble = words(l, &e);
                        // At a start without a network a note on the page is enough.
                        if !quiet || self.account.is_none() {
                            self.status = self.account_trouble.clone();
                        }
                    }
                }
            }
            Event::AccountMoreLikes(result, session) => {
                self.busy.account = false;
                self.account = Some(session);
                match (result, &mut self.account_data) {
                    (Ok(page), Some(data)) => {
                        ghoulcloud::catalog::merge_unique(&mut data.likes, page.tracks);
                        data.next_likes = page.next;
                        self.rev += 1;
                    }
                    (Err(e), Some(data)) => {
                        // Stop asking on every frame; Refresh starts over.
                        data.next_likes = None;
                        self.status = words(l, &e);
                    }
                    _ => {}
                }
            }
            Event::AccountMorePlaylists(result, session) => {
                self.busy.account = false;
                self.account = Some(session);
                match result {
                    Ok((rows, next)) => {
                        if let Some(data) = &mut self.account_data {
                            for row in rows {
                                if !data.playlists.iter().any(|p| {
                                    p.permalink_url == row.permalink_url && p.title() == row.title()
                                }) {
                                    data.playlists.push(row)
                                }
                            }
                            data.next_playlists = next;
                            self.rev += 1;
                        }
                    }
                    Err(e) => self.status = words(l, &e),
                }
            }
            Event::Update(result, quiet) => {
                if !quiet {
                    self.busy.update = false;
                }
                if let Ok(Some(v)) = &result {
                    self.status = ready_next(l, v);
                }
                self.update = Some(result);
            }
            Event::Station(urn, result, session) => self.station_came(urn, result, session),
            Event::LikedStations(liked, session) => {
                self.busy.station = false;
                if self.account.is_some() {
                    self.account = Some(session);
                    match liked {
                        Ok(liked) => self.liked_stations = liked,
                        Err(e) => self.status = words(l, &e),
                    }
                }
            }
            Event::Picks(picks, session) => {
                self.busy.picks = false;
                if self.account.is_some() {
                    self.account = Some(session);
                    self.picks = picks;
                }
            }
            Event::StationLiked(urn, on, result, session) => {
                if self.account.is_some() {
                    self.account = Some(session);
                }
                self.station_liked(&urn, on, result);
            }
            Event::Visited(urn, what, result, session) => {
                let expired = matches!(&result, Err(e) if e == ghoulcloud::service::EXPIRED);
                self.visited(urn, what, result, session);
                if expired {
                    self.signed_out();
                    self.account_trouble = words(l, ghoulcloud::service::EXPIRED);
                }
            }
            Event::JoinRoom(code) => self.pending_join = Some(code),
            Event::Then(work) => work(self),
            Event::Invites(result) => {
                self.busy.invites = false;
                match result {
                    Ok(v) => self.invites = Some(v),
                    Err(e) => self.status = words(l, &e),
                }
            }
            Event::Picked(paths) => {
                self.importing = false;
                if !paths.is_empty() {
                    self.import_paths(paths);
                }
            }
            Event::Imported(rows, rejected) => {
                self.importing = false;
                let count = rows.len();
                for track in &rows {
                    self.covers.remove(&track.id);
                }
                self.state.insert_many(rows);
                self.status = format!("{}: {count}", tr(l, "Tracks added", "Добавлено треков"));
                if rejected > 0 {
                    self.status += &format!(
                        " · {}: {rejected}",
                        tr(l, "could not be read", "не удалось прочитать")
                    );
                }
                self.save();
            }
            Event::Cover(id, result) => {
                self.cover_inflight.remove(&id);
                let texture = result.ok().map(|img| {
                    if self.tints.len() > 2000 {
                        self.tints.clear();
                    }
                    // Every third point in both directions is plenty.
                    let w = img.size[0].max(1);
                    let some = img.pixels.iter().enumerate();
                    let some = some.filter(|(i, c)| i % 3 == 0 && i / w % 3 == 0 && c.a() > 200);
                    let colors = some.map(|(_, c)| [c.r(), c.g(), c.b()]);
                    self.tints
                        .insert(id.clone(), ghoulcloud::paint::tints(colors));
                    ctx.load_texture(format!("cover-{id}"), img, egui::TextureOptions::LINEAR)
                });
                if self.covers.len() >= 192 {
                    let keep = self.deck.track.as_ref().map(|t| t.id.clone());
                    let old: Vec<_> = self
                        .covers
                        .keys()
                        .filter(|k| Some(*k) != keep.as_ref() && k.as_str() != LOGO)
                        .take(48)
                        .cloned()
                        .collect();
                    for k in old {
                        self.covers.remove(&k);
                    }
                }
                self.covers.insert(id, texture);
            }
            Event::Found(result, token, query, append) => {
                self.busy.search = false;
                if self.token.is_none() {
                    return;
                }
                if matches!(&result, Err(e) if e == ghoulcloud::service::EXPIRED) {
                    self.signed_out();
                    self.account_trouble = words(l, ghoulcloud::service::EXPIRED);
                    self.status = self.account_trouble.clone();
                    return;
                }
                self.token = Some(token);
                match result {
                    Ok(page) => {
                        if append && self.remote_query == query {
                            let rows = Arc::make_mut(&mut self.remote);
                            ghoulcloud::catalog::merge_unique(rows, page.tracks);
                        } else {
                            self.remote = Arc::new(page.tracks);
                            self.remote_query = query;
                        }
                        self.remote_next = page.next;
                    }
                    Err(e) => {
                        self.remote_query = query;
                        self.remote_next = None;
                        self.remote = Arc::default();
                        self.status = words(l, &e)
                    }
                }
                // Typing went on while this answer was on its way.
                if self.query.trim() != self.remote_query {
                    self.query_at = Some(ctx.input(|i| i.time));
                }
            }
        }
    }
}
impl eframe::App for App {
    #[cfg(feature = "puppet")]
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        puppet::play(ctx, raw);
    }
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(feature = "puppet")]
        puppet::shaders(_frame.gl());
        while let Ok(event) = self.events.try_recv() {
            self.take_in(ctx, event);
        }
        self.follow_deck();
        self.follow_mark(ctx);
        self.follow_icon(ctx);
        self.follow_name(ctx);
        self.follow_party(ctx);
        let (now, seen) = ctx.input(|i| (i.time, i.viewport().minimized != Some(true)));
        self.show_wanted(now);
        if seen {
            self.follow_club(now, ctx);
        }
        self.listen_closely(seen);

        // The catalog answers while you type, half a second after the last letter.
        if let Some(at) = self.query_at {
            let left = at + 0.5 - now;
            if left <= 0. {
                self.search_cloud();
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64(left));
            }
        }
        let playing = self.game.is_some();
        if !playing && !ctx.wants_keyboard_input() && motion::take_shortcut(ctx, egui::Key::Space) {
            self.toggle_transport();
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::O)) {
            self.import()
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if !dropped.is_empty() {
            let files = dropped.into_iter().filter_map(|f| f.path);
            let (rhythms, music): (Vec<_>, Vec<_>) =
                files.partition(|f| f.extension().is_some_and(|e| e == "rhythm"));
            for f in &rhythms {
                self.take_rhythm(f);
            }
            let (ghosts, music): (Vec<_>, Vec<_>) = music
                .into_iter()
                .partition(|f: &PathBuf| f.extension().is_some_and(|e| e == "ghost"));
            for f in &ghosts {
                self.take_ghost(f);
            }
            let (maps, music): (Vec<_>, Vec<_>) = music
                .into_iter()
                .partition(|f: &PathBuf| f.extension().is_some_and(|e| e == "osz"));
            if !maps.is_empty() {
                self.take_maps(maps);
            }
            let (lists, music): (Vec<_>, Vec<_>) = music.into_iter().partition(|f: &PathBuf| {
                let end = f.extension().map(|e| e.to_string_lossy().to_lowercase());
                end.is_some_and(|e| ["csv", "tsv", "txt", "json", "zip"].contains(&e.as_str()))
            });
            if !lists.is_empty() {
                self.take_lists(lists);
            }
            let (skins, music): (Vec<_>, Vec<_>) = music.into_iter().partition(|f| {
                f.extension().is_some_and(|e| e == "osk") || f.join("skin.ini").is_file()
            });
            if !skins.is_empty() {
                self.show_skins();
                self.take_skins(skins);
            }
            if !music.is_empty() {
                self.import_paths(music);
            }
        }
        if !self.status.is_empty() {
            self.toast = (std::mem::take(&mut self.status), now + TOAST);
        }
        if ctx.input(|i| !i.events.is_empty()) && now - self.touched > 30. {
            self.touched = now;
            self.engine.touch();
        }
        if self.deck.playing && self.toast.1 == LASTS {
            self.toast.1 = 0.;
        }
        if now >= self.toast.1 {
            self.toast.0.clear();
        } else {
            ctx.request_repaint_after(Duration::from_secs_f64(self.toast.1 - now));
        }
        self.desk(ctx);
        if self.dirty && ctx.input(|i| i.viewport().close_requested()) {
            self.save();
        }
        if !self.status.is_empty() {
            ctx.request_repaint();
        }
        // Workers report through a channel that cannot wake the window by itself.
        if self.busy.app
            || self.busy.account
            || self.busy.search
            || self.busy.invites
            || self.busy.update
            || self.busy.profile
            || self.busy.station
            || self.busy.picks
            || self.social.waiting > 0
            || self.importing
            || !self.cover_inflight.is_empty()
        {
            ctx.request_repaint_after(Duration::from_millis(120));
        } else if self.deck.playing && seen {
            // The time line moves once a second at most. Redraw on the second, not every frame.
            let part = 1000 - self.deck.position().subsec_millis() as u64;
            let step = if ctx.input(|i| i.focused) { 500 } else { 1000 };
            ctx.request_repaint_after(Duration::from_millis(part.clamp(20, step)));
        }
    }
}
