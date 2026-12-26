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
    pub(super) fn ask_station(&mut self, urn: &str) {
        let urn = urn.to_owned();
        self.busy.station = self.with_session(move |mut s| {
            let result = s.station(&urn);
            Event::Station(urn, result, s)
        });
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
            let result = s.like_station(&urn, on);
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
