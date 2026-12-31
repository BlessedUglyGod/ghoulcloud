//! Requests to the official API. Each one runs on a worker and comes back as an Event.
use super::*;
impl App {
    pub(super) fn connect_saved(&mut self) {
        if self.busy.app {
            return;
        }
        self.busy.app = true;
        let tx = self.sender.clone();
        thread::spawn(move || {
            let result =
                api::saved_credentials().and_then(|c| api::connect(c.client_id, c.client_secret));
            let _ = tx.send(Event::Connected(result, false));
        });
    }
    /// Keys typed in Settings. After SoundCloud accepts them they are kept, protected by Windows.
    pub(super) fn connect(&mut self) {
        if self.busy.app {
            return;
        }
        if self.client_id.trim().is_empty() || self.client_secret.is_empty() {
            self.say(
                "Enter both the Client ID and the Client secret.",
                "Введи и Client ID, и Client secret.",
            );
            return;
        }
        let id = self.client_id.trim().to_owned();
        let secret = std::mem::take(&mut self.client_secret).trim().to_owned();
        self.busy.app = true;
        let tx = self.sender.clone();
        thread::spawn(move || {
            let result = api::connect(id.clone(), secret.clone()).and_then(|s| {
                api::save_credentials(&api::SavedCredentials {
                    client_id: id,
                    client_secret: secret,
                })?;
                Ok(s)
            });
            let _ = tx.send(Event::Connected(result, true));
        });
    }
    pub(super) fn login_account(&mut self) {
        if self.busy.account {
            return;
        }
        let (server, app) = (self.server.clone(), self.token.clone());
        if server.is_none() && app.is_none() {
            self.jump(Page::CloudLibrary);
            return;
        }
        let invite = ghoulcloud::service::invite(&self.invite);
        if server.is_some() && !self.invite.trim().is_empty() && invite.is_none() {
            self.account_trouble = words(
                self.state.lang,
                "This invitation code does not work any more",
            );
            return;
        }
        self.account_trouble.clear();
        self.busy.account = true;
        self.jump(Page::CloudLibrary);
        let cancel = Arc::new(AtomicBool::new(false));
        self.login_cancel = Some(cancel.clone());
        let tx = self.sender.clone();
        let russian = self.state.lang == Language::Russian;
        thread::spawn(move || {
            let result = match (server, app) {
                (Some(server), _) => {
                    api::login_on_server(&server, invite, russian, &cancel, |page| {
                        let _ = tx.send(Event::LoginPage(page));
                    })
                }
                (None, Some(app)) => api::login_account(app, &cancel),
                (None, None) => return,
            };
            let _ = tx.send(Event::Account(result));
        });
    }
    /// The sign-in from the last time. Quiet when there is none.
    pub(super) fn restore_account(&mut self) {
        if self.account.is_some() || self.busy.account {
            return;
        }
        let saved = match &self.server {
            Some(server) => api::Session::restore_on_server(server),
            None => self.token.as_ref().and_then(api::Session::restore),
        };
        if let Some(session) = saved {
            self.account = Some(session);
            self.load_account(true);
        }
    }
    pub(super) fn refresh_account(&mut self) {
        self.load_account(false);
    }
    fn load_account(&mut self, quiet: bool) {
        if self.busy.account {
            return;
        }
        let Some(mut session) = self.account.clone() else {
            return;
        };
        let tx = self.sender.clone();
        self.busy.account = true;
        self.account_trouble.clear();
        thread::spawn(move || {
            let result = session.account_data();
            let _ = tx.send(Event::AccountRefresh(result, session, quiet));
        });
    }
    pub(super) fn disconnect_account(&mut self) {
        if self.busy.account {
            return;
        }
        let Some(session) = self.account.take() else {
            return;
        };
        // Everything that came with the account goes at once, whatever the network says.
        api::forget_account();
        self.account_data = None;
        self.leaving = None;
        self.account_trouble.clear();
        if session.by_server() {
            // Search used this account's access as well.
            self.token = None;
            self.remote = Arc::default();
            self.remote_query.clear();
            self.remote_next = None;
        }
        self.silence_cloud();
        self.state.leave();
        self.save();
        if matches!(self.page, Page::CloudPlaylist(_)) {
            self.jump(Page::CloudLibrary);
        }
        let tx = self.sender.clone();
        self.busy.account = true;
        thread::spawn(move || {
            let _ = tx.send(Event::AccountDisconnected(session.disconnect()));
        });
    }
    pub(super) fn change_invites(&mut self, change: ghoulcloud::service::Change) {
        if self.busy.invites || !self.owner() {
            return;
        }
        let Some(mut session) = self.account.clone() else {
            return;
        };
        self.busy.invites = true;
        let tx = self.sender.clone();
        thread::spawn(move || {
            let _ = tx.send(Event::Invites(session.invites(&change)));
        });
    }
    pub(super) fn search_cloud(&mut self) {
        let query = self.query.trim().to_owned();
        self.query_at = None;
        if self.busy.search || query.is_empty() || query == self.remote_query {
            return;
        }
        let Some(mut token) = self.token.clone() else {
            return;
        };
        self.busy.search = true;
        let tx = self.sender.clone();
        thread::spawn(move || {
            let result = api::search(&mut token, query.clone());
            let _ = tx.send(Event::Found(result, token, query, false));
        });
    }
    pub(super) fn search_more(&mut self) {
        if self.busy.search {
            return;
        }
        let (Some(mut token), Some(next)) = (self.token.clone(), self.remote_next.clone()) else {
            return;
        };
        let query = self.remote_query.clone();
        let tx = self.sender.clone();
        self.busy.search = true;
        thread::spawn(move || {
            let result = api::search_next(&mut token, next);
            let _ = tx.send(Event::Found(result, token, query, true));
        });
    }
    fn with_session(&mut self, work: impl FnOnce(api::Session) -> Event + Send + 'static) -> bool {
        let Some(session) = self.account.clone() else {
            return false;
        };
        let tx = self.sender.clone();
        thread::spawn(move || {
            let _ = tx.send(work(session));
        });
        true
    }
    /// Asks SoundCloud on a thread of its own. The answer goes on in the window.
    fn ask<T: Send + 'static>(
        &mut self,
        question: impl FnOnce(&mut api::Session) -> T + Send + 'static,
        then: impl FnOnce(&mut App, T) + Send + 'static,
    ) {
        let Some(mut session) = self.account.clone() else {
            return;
        };
        let tx = self.sender.clone();
        self.social.waiting += 1;
        thread::spawn(move || {
            let answer = question(&mut session);
            let _ = tx.send(Event::Then(Box::new(move |app: &mut App| {
                app.social.waiting = app.social.waiting.saturating_sub(1);
                // Signed out in the meantime: nobody is there to be told.
                if app.account.is_some() {
                    app.account = Some(session);
                    then(app, answer);
                }
            })));
        });
    }
    /// A question to the part of the server where listeners share things. It is not SoundCloud.
    pub(super) fn club_call(
        &mut self,
        mut body: serde_json::Value,
        then: impl FnOnce(&mut App, Result<serde_json::Value, String>) + Send + 'static,
    ) {
        let (Some(session), Some(me)) = (self.account.clone(), &self.account_data) else {
            return;
        };
        body["name"] = serde_json::json!(me.username);
        body["urn"] = serde_json::json!(self.my_urn());
        let tx = self.sender.clone();
        thread::spawn(move || {
            let answer = session.club(&body);
            let _ = tx.send(Event::Then(Box::new(move |app: &mut App| {
                if app.account.is_some() {
                    then(app, answer);
                }
            })));
        });
    }
    pub(super) fn ask_feed(&mut self, more: bool) {
        let next = self.social.feed_next.take().filter(|_| more);
        self.ask(move |s| s.feed(next), move |a, r| a.feed_came(r, more));
    }
    pub(super) fn ask_heard(&mut self) {
        self.ask(
            |s| s.heard(),
            |a, r| {
                // Without it Home shows what was heard here.
                if let Ok(rows) = r {
                    a.social.heard = Arc::new(rows);
                }
            },
        );
    }
    pub(super) fn ask_track(&mut self, id: &str) {
        if self.social.waiting > 0 {
            return;
        }
        let urn = id.trim_start_matches("sc:").to_owned();
        self.ask(move |s| s.track(&urn), |a, r| a.track_came(r));
    }
    pub(super) fn ask_talk(&mut self, id: &str, more: bool) {
        // A long evening passes many tracks: only the last ones keep their comments.
        if self.social.talks.len() > 40 {
            self.social.talks.retain(|k, _| k == id);
        }
        let talk = self.social.talks.entry(id.into()).or_default();
        let next = talk.next.take().filter(|_| more);
        let (id, urn) = (id.to_owned(), id.trim_start_matches("sc:").to_owned());
        self.ask(
            move |s| s.comments(&urn, next),
            move |a, r| a.talk_came(id, r),
        );
    }
    pub(super) fn send_comment(&mut self, id: &str, at: Option<u64>) {
        let (id, urn) = (id.to_owned(), id.trim_start_matches("sc:").to_owned());
        let text = self.social.draft.trim().to_owned();
        self.ask(
            move |s| s.write_comment(&urn, &text, at),
            move |a, r| a.comment_sent(id, r),
        );
    }
    /// Whom the listener follows ("followings") or what they reposted ("reposts"), once.
    pub(super) fn ask_names(&mut self, what: &'static str) {
        if !self.social.asked.insert(what) {
            return;
        }
        self.ask(
            move |s| match what {
                "followings" => s.followings(),
                _ => s.reposts(),
            },
            move |a, r| {
                // Not known: the buttons offer to do it, and SoundCloud does nothing twice.
                let names = r.unwrap_or_default();
                match what {
                    "followings" => a.social.follows = Some(names),
                    _ => a.social.reposted = Some(names),
                }
            },
        );
    }
    pub(super) fn do_deed(&mut self, deed: ghoulcloud::catalog::Deed, on: bool, t: Option<Track>) {
        let what = deed.clone();
        self.ask(
            move |s| s.do_deed(&what, on),
            move |a, r| a.deed_done(deed, on, t, r),
        );
    }
    pub(super) fn ask_found(&mut self, what: social::Looking, query: &str) {
        let (query, words_) = (query.to_owned(), query.to_owned());
        if what == social::Looking::People {
            self.ask(
                move |s| s.find_people(&words_),
                move |a, r| match r {
                    Ok(rows) => a.social.people = (query, Arc::new(rows)),
                    Err(e) => {
                        a.social.people = (query, Arc::default());
                        a.status = words(a.state.lang, &e);
                    }
                },
            );
        } else {
            self.ask(
                move |s| s.find_lists(&words_),
                move |a, r| match r {
                    Ok(rows) => a.social.lists = (query, Arc::new(rows)),
                    Err(e) => {
                        a.social.lists = (query, Arc::default());
                        a.status = words(a.state.lang, &e);
                    }
                },
            );
        }
    }
    pub(super) fn ask_list(&mut self, urn: &str, more: bool) {
        let open = self.social.open.entry(urn.into()).or_default();
        let next = open.next.take().filter(|_| more);
        let (urn, name) = (urn.to_owned(), urn.to_owned());
        self.ask(
            move |s| match next {
                Some(next) => s.list_tracks(&name, Some(next)).map(|page| (None, page)),
                None => s.list(&name).map(|(about, page)| (Some(about), page)),
            },
            move |a, r| a.list_came(urn, r),
        );
    }
    pub(super) fn follow_link(&mut self, link: url::Url) {
        self.ask(move |s| s.resolve(&link), |a, r| a.place_came(r));
    }
    /// A shared rhythm for a track of SoundCloud: the track is looked up, then it plays.
    pub(super) fn fetch_cloud_map(&mut self, m: &ghoulcloud::club::Map, ctx: egui::Context) {
        let (m, urn) = (m.clone(), format!("soundcloud:tracks:{}", m.cloud));
        self.ask(
            move |s| s.track(&urn),
            move |a, r| match r {
                Ok(t) => a.fetch_map(&m, t, ctx),
                Err(e) => a.status = words(a.state.lang, &e),
            },
        );
    }
    pub(super) fn ask_wave(&mut self, id: &str, wave: &str) {
        let (id, wave) = (id.to_owned(), wave.to_owned());
        self.ask(
            move |_| api::fetch_wave(&wave).ok(),
            move |a, r| {
                if a.social.waves.len() > 60 {
                    a.social.waves.clear();
                }
                a.social.waves.insert(id, r.map(Arc::new));
            },
        );
    }
    pub(super) fn ask_station(&mut self, urn: &str) {
        let urn = urn.to_owned();
        let me = self.my_urn().unwrap_or_default().to_owned();
        let mine = self
            .account_data
            .as_ref()
            .map(|d| d.likes.clone())
            .unwrap_or_default();
        self.busy.station = self.with_session(move |mut s| {
            let result = match ghoulcloud::catalog::mix_of(&urn) {
                Some(of) => s.mix(of, &me, mine, unix_ms()),
                None => s.station(&urn),
            };
            Event::Station(urn, result, s)
        });
    }
    pub(super) fn delete_cloud_list(&mut self, urn: String) {
        let name = urn.clone();
        self.ask(
            move |s| s.delete_list(&name),
            move |a, r| match r {
                Ok(()) => {
                    if let Some(d) = &mut a.account_data {
                        d.playlists.retain(|p| p.name() != Some(&urn));
                    }
                    a.rev += 1;
                    a.jump(Page::CloudLibrary);
                    a.say(
                        "The playlist is deleted on SoundCloud.",
                        "Плейлист удалён на SoundCloud.",
                    );
                }
                Err(e) => a.status = words(a.state.lang, &e),
            },
        );
    }
    pub(super) fn ask_picks(&mut self) {
        let Some(me) = self.my_urn().map(str::to_owned) else {
            return;
        };
        self.busy.picks = self.with_session(move |mut s| {
            let picks = s.picks(&me);
            Event::Picks(picks, s)
        });
    }
    pub(super) fn ask_liked_stations(&mut self) {
        self.busy.station = self.with_session(move |mut s| {
            let liked = s.liked_stations();
            Event::LikedStations(liked, s)
        });
    }
    pub(super) fn like_station(&mut self, urn: &str, on: bool) {
        if self.busy.station {
            return;
        }
        let urn = urn.to_owned();
        self.busy.station = self.with_session(move |mut s| {
            let deed = ghoulcloud::catalog::Deed::LikeList(urn.clone());
            let result = s.do_deed(&deed, on);
            Event::StationLiked(urn, on, result, s)
        });
    }
    /// `what`: nothing for the profile itself, or a shelf, with the address of its next page.
    pub(super) fn ask_profile(
        &mut self,
        urn: &str,
        what: Option<(ghoulcloud::catalog::Shelf, Option<url::Url>)>,
    ) {
        if self.busy.profile {
            return;
        }
        let Some(mut session) = self.account.clone() else {
            return;
        };
        let (tx, urn) = (self.sender.clone(), urn.to_owned());
        self.busy.profile = true;
        thread::spawn(move || {
            let told = what.as_ref().map(|(shelf, next)| (*shelf, next.is_some()));
            let result = match what {
                None => session.profile(&urn),
                Some((shelf, next)) => session.shelf(&urn, shelf, next),
            };
            let _ = tx.send(Event::Visited(urn, told, result, session));
        });
    }
    pub(super) fn more_account_likes(&mut self) {
        if self.busy.account {
            return;
        }
        let (Some(mut session), Some(next)) = (
            self.account.clone(),
            self.account_data
                .as_ref()
                .and_then(|d| d.next_likes.clone()),
        ) else {
            return;
        };
        let tx = self.sender.clone();
        self.busy.account = true;
        thread::spawn(move || {
            let result = session.account_likes_page(next);
            let _ = tx.send(Event::AccountMoreLikes(result, session));
        });
    }
    pub(super) fn more_account_playlists(&mut self) {
        if self.busy.account {
            return;
        }
        let (Some(mut session), Some(next)) = (
            self.account.clone(),
            self.account_data
                .as_ref()
                .and_then(|d| d.next_playlists.clone()),
        ) else {
            return;
        };
        let tx = self.sender.clone();
        self.busy.account = true;
        thread::spawn(move || {
            let result = session.account_playlist_page(next);
            let _ = tx.send(Event::AccountMorePlaylists(result, session));
        });
    }
}
