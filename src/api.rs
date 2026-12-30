//! Official SoundCloud metadata client. No downloaded or decoded remote audio.
//! Transport, OAuth redirect, and Windows credential handling have separate modules.
use ghoulcloud::{
    catalog::{self, Collection, ProviderPlaylist, ProviderTrack, ProviderUser, TrackPage},
    Track,
};
use reqwest::{
    blocking::{Client, Response},
    Url,
};
use serde::Deserialize;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[path = "desktop/credentials.rs"]
mod credentials;
#[path = "desktop/oauth_win.rs"]
mod oauth_win;
#[path = "desktop/service_win.rs"]
mod service_win;
pub use credentials::{
    forget_account, local_app_data, open_page, other_profile, save_credentials, saved_credentials,
    saved_key_path, self_test as protection_test, windows_speaks_russian, SavedCredentials,
};
pub use oauth_win::login_account;
pub use service_win::{login as login_on_server, server, Server};
#[derive(Deserialize)]
struct Token {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<u64>,
}
fn client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("NullCloud/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "Could not initialize secure HTTP client".into())
}
/// Tests on a separate profile may use a stand-in for SoundCloud on this same PC, nowhere else.
fn test_origin() -> Option<Url> {
    other_profile()?;
    let u = Url::parse(&std::env::var("GHOULCLOUD_TEST_API").ok()?).ok()?;
    (u.scheme() == "http" && u.host_str() == Some("127.0.0.1")).then_some(u)
}
/// After this long without a touch similar tracks stop following. SoundCloud counts the starts of
/// all listeners together, and a sleeping one hears none of them.
pub fn rest() -> Duration {
    let test =
        other_profile().and_then(|_| std::env::var("GHOULCLOUD_TEST_REST").ok()?.parse().ok());
    Duration::from_secs(test.unwrap_or(3 * 3600))
}
/// Addresses are checked as SoundCloud's own first. Only then may a test send them elsewhere.
fn routed(url: Url) -> Url {
    match test_origin().and_then(|o| o.join(&url[url::Position::BeforePath..]).ok()) {
        Some(u) => u,
        None => url,
    }
}
fn api_endpoint(path: &str) -> Url {
    Url::parse(&format!("https://api.soundcloud.com{path}")).expect("static provider endpoint")
}
/// The last refusal by SoundCloud, in its own words, for whoever looks for the cause.
static REFUSED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
pub fn refused() -> Option<String> {
    REFUSED.lock().ok()?.clone()
}
fn response_ok(response: Response, context: &str) -> Result<Response, String> {
    if response.status().is_success() {
        Ok(response)
    } else if response.status().as_u16() == 429 {
        // Never retried on its own: the listener decides, SoundCloud says when.
        let wait = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok());
        Err(match wait {
            Some(n) => format!("SoundCloud asks to wait: {n} s"),
            None => "SoundCloud asks to wait: a few minutes".into(),
        })
    } else {
        let code = response.status().as_u16();
        let mut text = String::new();
        if code == 403 {
            use std::io::Read;
            // The path alone: what follows it may hold what was searched for.
            let url = response.url();
            let mut note = format!(
                "HTTP 403 {}{}",
                url.host_str().unwrap_or_default(),
                url.path()
            );
            for name in [
                "server",
                "x-cache",
                "x-amz-cf-pop",
                "x-generator",
                "content-type",
            ] {
                if let Some(v) = response.headers().get(name).and_then(|v| v.to_str().ok()) {
                    note += &format!("\n{name}: {v}");
                }
            }
            let _ = response.take(8192).read_to_string(&mut text);
            note.extend(
                ["\n"]
                    .into_iter()
                    .chain(text.get(..text.floor_char_boundary(600))),
            );
            if let Ok(mut last) = REFUSED.lock() {
                *last = Some(note);
            }
        }
        Err(catalog::refusal(&text).unwrap_or(format!("{context}: HTTP {code}")))
    }
}
// Metadata only; bound payloads even if a server omits Content-Length.
fn decode_json<T: serde::de::DeserializeOwned>(
    response: Response,
    context: &str,
) -> Result<T, String> {
    use std::io::Read;
    const MAX: u64 = 8 * 1024 * 1024;
    if response.content_length().is_some_and(|n| n > MAX) {
        return Err(format!("{context}: response too large"));
    }
    let mut bytes = Vec::new();
    response
        .take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| format!("{context}: response interrupted"))?;
    if bytes.len() as u64 > MAX {
        return Err(format!("{context}: response too large"));
    }
    serde_json::from_slice(&bytes).map_err(|_| format!("{context}: invalid response"))
}

/// How a session gets its next access token.
#[derive(Clone)]
enum Way {
    /// The owner's own registered application, on the owner's PC.
    Key { id: String, secret: String },
    /// Everybody else: the sign-in server holds the key and the refresh token.
    Server { server: Server, session: String },
}
#[derive(Clone)]
pub struct Session {
    way: Way,
    access: String,
    refresh: Option<String>,
    expires: Instant,
    /// A personal sign-in is kept on disk, an app token is not.
    account: bool,
    /// The server knows this person as the owner.
    owner: bool,
}
impl Session {
    pub fn owner(&self) -> bool {
        self.owner
    }
    pub fn invites(
        &mut self,
        change: &ghoulcloud::service::Change,
    ) -> Result<ghoulcloud::service::Invites, String> {
        match &self.way {
            Way::Server { server, session } => server.invites(session, change),
            Way::Key { .. } => Err("Only the owner can do this".into()),
        }
    }
    /// Listening together goes through the sign-in server. `wait`: it answers when something happens.
    pub fn together(
        &self,
        body: &serde_json::Value,
        wait: bool,
    ) -> Result<ghoulcloud::together::View, String> {
        match &self.way {
            Way::Server { server, session } => {
                server.together(session, body, if wait { 60 } else { 20 })
            }
            Way::Key { .. } => Err("Listening together needs the sign-in server".into()),
        }
    }
    pub fn club(&self, body: &serde_json::Value) -> Result<serde_json::Value, String> {
        match &self.way {
            Way::Server { server, session } => server.club(session, body),
            Way::Key { .. } => Err("Listening together needs the sign-in server".into()),
        }
    }
    pub fn together_bye(&self) -> Result<(), String> {
        let Way::Server { server, session } = &self.way else {
            return Ok(());
        };
        let body = serde_json::json!({ "op": "leave" });
        server.together(session, &body, 2).map(|_| ())
    }
    fn remember(&self) {
        if !self.account {
            return;
        }
        let left = self.expires.saturating_duration_since(Instant::now());
        let unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let saved = match &self.way {
            Way::Key { id, .. } => credentials::SavedAccount {
                client_id: id.clone(),
                access: self.access.clone(),
                refresh: self.refresh.clone(),
                expires_unix: (unix + left).as_secs(),
                ..Default::default()
            },
            // The access token stays in memory: the server gives a new one at the next start.
            Way::Server { server, session } => credentials::SavedAccount {
                server: Some(server.0.to_string()),
                session: Some(session.clone()),
                ..Default::default()
            },
        };
        let _ = credentials::save_account(&saved);
    }
    fn on_server(server: Server, session: String) -> Self {
        Self {
            way: Way::Server { server, session },
            access: String::new(),
            refresh: None,
            expires: Instant::now(),
            account: true,
            owner: false,
        }
    }
    pub fn by_server(&self) -> bool {
        matches!(self.way, Way::Server { .. })
    }
    /// The sign-in from the last time, if it was made on the same server.
    pub fn restore_on_server(server: &Server) -> Option<Self> {
        let a = credentials::saved_account()?;
        (a.server.as_deref() == Some(server.0.as_str()))
            .then(|| a.session.map(|s| Self::on_server(server.clone(), s)))?
    }
    /// The saved sign-in belongs to the same registered app, or it is of no use.
    pub fn restore(&self) -> Option<Self> {
        let Way::Key { id, secret } = &self.way else {
            return None;
        };
        let a = credentials::saved_account().filter(|a| a.client_id == *id)?;
        let unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        Some(Self {
            way: Way::Key {
                id: id.clone(),
                secret: secret.clone(),
            },
            access: a.access,
            refresh: a.refresh,
            expires: Instant::now()
                + Duration::from_secs(a.expires_unix.saturating_sub(unix).min(86_400)),
            account: true,
            owner: false,
        })
    }
    fn from_token(id: String, secret: String, token: Token) -> Self {
        Self {
            way: Way::Key { id, secret },
            access: token.access_token,
            refresh: token.refresh_token,
            expires: Instant::now()
                + Duration::from_secs(
                    token
                        .expires_in
                        .unwrap_or(3600)
                        .saturating_sub(60)
                        .min(86_400),
                ),
            account: false,
            owner: false,
        }
    }
    fn refresh(&mut self, refused: bool) -> Result<(), String> {
        let (id, secret) = match &self.way {
            Way::Key { id, secret } => (id.clone(), secret.clone()),
            Way::Server { server, session } => {
                let (access, seconds, owner) = server
                    .token(session, refused.then_some(self.access.as_str()))
                    .inspect_err(|e| {
                        if e == ghoulcloud::service::EXPIRED {
                            forget_account();
                        }
                    })?;
                self.access = access;
                self.owner = owner;
                self.expires =
                    Instant::now() + Duration::from_secs(seconds.saturating_sub(30).min(86_400));
                return Ok(());
            }
        };
        if !self.account {
            // Copies of the app's access live side by side and a refresh token works once:
            // each copy asks for its own new one.
            let new = connect(id, secret)?;
            self.access = new.access;
            self.expires = new.expires;
            return Ok(());
        }
        let old = self
            .refresh
            .as_ref()
            .ok_or_else(|| "Token expired; reconnect your registered app.".to_string())?;
        let response = client()?
            .post("https://secure.soundcloud.com/oauth/token")
            .form(&[
                ("grant_type", "refresh_token"),
                ("client_id", id.as_str()),
                ("client_secret", secret.as_str()),
                ("refresh_token", old.as_str()),
            ])
            .send()
            .map_err(|_| "Could not reach SoundCloud".to_string())?;
        if self.account && matches!(response.status().as_u16(), 400 | 401) {
            forget_account();
            return Err(ghoulcloud::service::EXPIRED.into());
        }
        let token: Token = decode_json(response_ok(response, "Token refresh")?, "Token refresh")?;
        self.access = token.access_token;
        self.refresh = token.refresh_token;
        self.expires = Instant::now()
            + Duration::from_secs(
                token
                    .expires_in
                    .unwrap_or(3600)
                    .saturating_sub(60)
                    .min(86_400),
            );
        // A refresh token works once: the new one must reach the disk before anything else.
        self.remember();
        Ok(())
    }
    fn get(&mut self, url: Url, allowed_path: &str) -> Result<Response, String> {
        response_ok(self.fetch(url, allowed_path)?, "SoundCloud API")
    }
    /// Any answer, with a renewed access if the old one ran out.
    fn fetch(&mut self, url: Url, allowed_path: &str) -> Result<Response, String> {
        let url = catalog::api_next_url(url.as_str(), allowed_path)
            .map(routed)
            .ok_or_else(|| "Rejected unexpected API URL".to_string())?;
        if Instant::now() >= self.expires {
            self.refresh(false)?
        }
        let http = client()?;
        let perform = |access: &str| {
            http.get(url.clone())
                .header("Authorization", format!("OAuth {access}"))
                .send()
                .map_err(|_| "Could not reach SoundCloud".to_string())
        };
        let mut res = perform(&self.access)?;
        if res.status().as_u16() == 401 {
            self.refresh(true)?;
            res = perform(&self.access)?;
        }
        Ok(res)
    }
    pub fn account_data(&mut self) -> Result<AccountData, String> {
        let me: ProviderUser = decode_json(self.get(api_endpoint("/me"), "/me")?, "Profile")?;
        let mut likes_url = api_endpoint("/me/likes/tracks");
        // Every page counts against a daily number for all listeners, so take the largest.
        likes_url
            .query_pairs_mut()
            .append_pair("limit", "200")
            .append_pair("access", "playable")
            .append_pair("linked_partitioning", "true");
        let likes = self.account_likes_page(likes_url)?;
        let mut playlists_url = api_endpoint("/me/playlists");
        playlists_url
            .query_pairs_mut()
            .append_pair("limit", "50")
            .append_pair("linked_partitioning", "true")
            .append_pair("show_tracks", "true");
        let (playlists, more) = decode_json::<Collection<ProviderPlaylist>>(
            self.get(playlists_url.clone(), "/me/playlists")?,
            "Playlists",
        )?
        .into_parts();
        let next_playlists = more
            .as_deref()
            .and_then(|v| catalog::api_next_url(v, "/me/playlists"))
            .filter(|next| next != &playlists_url);
        Ok(AccountData {
            me: catalog::provider_user(me.clone()),
            // Which account this is, without writing down who it is.
            key: me
                .urn
                .or(me.id.map(|v| v.to_string()))
                .map(|id| ghoulcloud::oauth::pkce_challenge(&format!("ghoulcloud account {id}")))
                .map(|h| h[..22].to_owned())
                .ok_or_else(|| "Profile: invalid response".to_string())?,
            username: me.username.unwrap_or_else(|| "SoundCloud user".into()),
            likes: likes.tracks,
            playlists,
            next_likes: likes.next,
            next_playlists,
        })
    }
    pub fn station(&mut self, urn: &str) -> Result<catalog::Station, String> {
        if !catalog::station_urn(urn) {
            return Err("Station: invalid response".into());
        }
        let path = format!("/system-playlists/{urn}");
        let mut url = api_endpoint(&path);
        url.query_pairs_mut().append_pair("access", "playable");
        let res = self.fetch(url, &path)?;
        if res.status().as_u16() == 404 {
            return Err("SoundCloud has no station for this".into());
        }
        let s: catalog::ProviderStation =
            decode_json(response_ok(res, "SoundCloud API")?, "Station")?;
        catalog::provider_station(s).ok_or_else(|| "Station: invalid response".into())
    }
    /// Likes and reposts of one person, or of two, with tracks close to them in between.
    /// `mine` are the likes that are known already: every page of them counts.
    pub fn mix(
        &mut self,
        of: &str,
        me: &str,
        mine: Vec<Track>,
        seed: u64,
    ) -> Result<catalog::Station, String> {
        use catalog::Shelf::{Likes, Reposts};
        let mut own = mine;
        own.extend(
            self.shelf(me, Reposts, None)
                .map(|s| s.tracks)
                .unwrap_or_default(),
        );
        let mut piles = vec![own];
        if of != me {
            let likes = self.shelf(of, Likes, None);
            let reposts = self.shelf(of, Reposts, None).map(|s| s.tracks);
            let mut theirs = likes?.tracks;
            theirs.extend(reposts.unwrap_or_default());
            if theirs.is_empty() {
                return Err("This person has no likes or reposts to show".into());
            }
            piles.insert(0, theirs);
        }
        if piles.iter().all(Vec::is_empty) {
            return Err("Like or repost something first, the station is made from that".into());
        }
        let first = catalog::mix(piles.clone(), seed, 3);
        let near = first.iter().filter_map(|t| catalog::track_station(&t.id));
        let near = near.filter_map(|urn| self.station(&urn).ok());
        piles.push(near.flat_map(|s| s.tracks.to_vec()).collect());
        Ok(catalog::Station {
            urn: format!("{}{of}", catalog::MIX),
            title: String::new(),
            tracks: std::sync::Arc::new(catalog::mix(piles, seed, 120)),
        })
    }
    /// Only the listener's own ones, and only after a second press.
    pub fn delete_list(&mut self, urn: &str) -> Result<(), String> {
        if !catalog::playlist_urn(urn) {
            return Err("SoundCloud API: invalid response".into());
        }
        let res = self.change(reqwest::Method::DELETE, &format!("/playlists/{urn}"), None)?;
        if res.status().as_u16() == 404 {
            return Ok(());
        }
        response_ok(res, "SoundCloud API").map(|_| ())
    }
    /// Daily and weekly selections. A new account may have none of them.
    pub fn picks(&mut self, user: &str) -> Vec<catalog::Station> {
        let (fixed, mixes) = catalog::picks_of(user);
        let mut out: Vec<_> = fixed.iter().filter_map(|u| self.station(u).ok()).collect();
        out.extend(mixes.map_while(|u| self.station(&u).ok()));
        out.retain(|s| !s.tracks.is_empty());
        out
    }
    pub fn liked_stations(&mut self) -> Result<Vec<catalog::Station>, String> {
        const PATH: &str = "/me/likes/system-playlists";
        let mut url = api_endpoint(PATH);
        url.query_pairs_mut()
            .append_pair("limit", "100")
            .append_pair("linked_partitioning", "true");
        let page: Collection<catalog::ProviderStation> =
            decode_json(self.get(url, PATH)?, "Stations")?;
        let (rows, _) = page.into_parts();
        Ok(rows
            .into_iter()
            .filter_map(catalog::provider_station)
            .collect())
    }
    /// Everything the app changes on SoundCloud goes through here, and only after a press.
    fn change(
        &mut self,
        how: reqwest::Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<Response, String> {
        if Instant::now() >= self.expires {
            self.refresh(false)?
        }
        let url = routed(api_endpoint(path));
        let http = client()?;
        let perform = |access: &str| {
            let ask = http
                .request(how.clone(), url.clone())
                .header("Authorization", format!("OAuth {access}"));
            match &body {
                Some(b) => ask.json(b),
                None => ask.header("Content-Length", "0"),
            }
            .send()
            .map_err(|_| "Could not reach SoundCloud".to_string())
        };
        let res = perform(&self.access)?;
        if res.status().as_u16() != 401 {
            return Ok(res);
        }
        self.refresh(true)?;
        perform(&self.access)
    }
    pub fn do_deed(&mut self, deed: &catalog::Deed, on: bool) -> Result<(), String> {
        use reqwest::Method;
        let path = deed.path().ok_or("SoundCloud API: invalid response")?;
        let how = match (on, deed) {
            (false, _) => Method::DELETE,
            (true, catalog::Deed::Follow(_)) => Method::PUT,
            (true, _) => Method::POST,
        };
        let res = self.change(how, &path, None)?;
        // Taking back what is not there is fine as well.
        if !on && res.status().as_u16() == 404 {
            return Ok(());
        }
        response_ok(res, "SoundCloud API").map(|_| ())
    }
    /// New tracks and reposts of the people the listener follows.
    pub fn feed(&mut self, next: Option<Url>) -> Result<TrackPage, String> {
        const PATH: &str = "/me/feed/tracks";
        let url = next.unwrap_or_else(|| {
            let mut u = api_endpoint(PATH);
            u.query_pairs_mut()
                .append_pair("limit", "50")
                .append_pair("access", "playable")
                .append_pair("linked_partitioning", "true");
            u
        });
        let page = decode_json(self.get(url.clone(), PATH)?, "Feed")?;
        let mut page = catalog::feed_page(page, PATH);
        page.next = page.next.filter(|next| next != &url);
        Ok(page)
    }
    /// What the listener heard last on SoundCloud, wherever that was.
    pub fn heard(&mut self) -> Result<Vec<Track>, String> {
        const PATH: &str = "/me/recently-played/tracks";
        let mut url = api_endpoint(PATH);
        url.query_pairs_mut().append_pair("access", "playable");
        let page = decode_json(self.get(url, PATH)?, "History")?;
        Ok(catalog::track_page(page, PATH).tracks)
    }
    pub fn track(&mut self, urn: &str) -> Result<Track, String> {
        if !catalog::track_urn(urn) {
            return Err("Track: invalid response".into());
        }
        let path = format!("/tracks/{urn}");
        let t: ProviderTrack = decode_json(self.get(api_endpoint(&path), &path)?, "Track")?;
        catalog::provider_track(t).ok_or_else(|| "This track cannot be played here".into())
    }
    pub fn comments(
        &mut self,
        urn: &str,
        next: Option<Url>,
    ) -> Result<(Vec<catalog::Comment>, Option<Url>), String> {
        if !catalog::track_urn(urn) {
            return Err("Comments: invalid response".into());
        }
        let path = format!("/tracks/{urn}/comments");
        let url = next.unwrap_or_else(|| {
            let mut u = api_endpoint(&path);
            u.query_pairs_mut()
                .append_pair("limit", "200")
                .append_pair("linked_partitioning", "true");
            u
        });
        let page: Collection<catalog::ProviderComment> =
            decode_json(self.get(url.clone(), &path)?, "Comments")?;
        let (rows, next) = page.into_parts();
        let rows = rows.into_iter().filter_map(catalog::provider_comment);
        Ok((
            rows.collect(),
            next.as_deref()
                .and_then(|v| catalog::api_next_url(v, &path))
                .filter(|next| next != &url),
        ))
    }
    pub fn write_comment(
        &mut self,
        urn: &str,
        text: &str,
        at: Option<u64>,
    ) -> Result<catalog::Comment, String> {
        if !catalog::track_urn(urn) {
            return Err("Comments: invalid response".into());
        }
        let mut comment = serde_json::json!({ "body": text });
        if let Some(at) = at {
            comment["timestamp"] = at.into();
        }
        let body = serde_json::json!({ "comment": comment });
        let path = format!("/tracks/{urn}/comments");
        let res = self.change(reqwest::Method::POST, &path, Some(body))?;
        if res.status().as_u16() == 422 {
            return Err("SoundCloud did not take this comment".into());
        }
        let c = decode_json(response_ok(res, "Comments")?, "Comments")?;
        catalog::provider_comment(c).ok_or_else(|| "Comments: invalid response".into())
    }
    /// The names of everything in one of the listener's own lists, up to two thousand.
    fn names(&mut self, path: &str) -> Result<std::collections::HashSet<String>, String> {
        #[derive(Deserialize)]
        struct Named {
            urn: Option<String>,
        }
        let mut url = api_endpoint(path);
        url.query_pairs_mut()
            .append_pair("limit", "200")
            .append_pair("linked_partitioning", "true");
        let mut out = std::collections::HashSet::new();
        for _ in 0..10 {
            let page: Collection<Named> = decode_json(self.get(url.clone(), path)?, "List")?;
            let (rows, next) = page.into_parts();
            out.extend(rows.into_iter().filter_map(|r| r.urn));
            match next.and_then(|v| catalog::api_next_url(&v, path)) {
                Some(next) if next != url => url = next,
                _ => break,
            }
        }
        Ok(out)
    }
    /// Whom the listener follows, and what they reposted.
    pub fn followings(&mut self) -> Result<std::collections::HashSet<String>, String> {
        self.names("/me/followings")
    }
    pub fn reposts(&mut self) -> Result<std::collections::HashSet<String>, String> {
        self.names("/me/reposts/tracks")
    }
    fn search_for<T: serde::de::DeserializeOwned>(
        &mut self,
        path: &str,
        query: &str,
    ) -> Result<Vec<T>, String> {
        let mut url = api_endpoint(path);
        url.query_pairs_mut()
            .append_pair("q", query)
            .append_pair("limit", "50")
            .append_pair("show_tracks", "false")
            .append_pair("linked_partitioning", "true");
        let page: Collection<T> = decode_json(self.get(url, path)?, "Catalog")?;
        Ok(page.into_parts().0)
    }
    pub fn find_people(&mut self, query: &str) -> Result<Vec<catalog::Profile>, String> {
        let rows = self.search_for::<ProviderUser>("/users", query)?;
        Ok(rows
            .into_iter()
            .filter_map(catalog::provider_user)
            .collect())
    }
    pub fn find_lists(&mut self, query: &str) -> Result<Vec<ProviderPlaylist>, String> {
        self.search_for("/playlists", query)
    }
    /// A playlist by its name: what it is called, and its first tracks.
    pub fn list(&mut self, urn: &str) -> Result<(ProviderPlaylist, TrackPage), String> {
        if !catalog::playlist_urn(urn) {
            return Err("Playlist: invalid response".into());
        }
        let path = format!("/playlists/{urn}");
        let mut url = api_endpoint(&path);
        url.query_pairs_mut().append_pair("show_tracks", "false");
        let list = decode_json(self.get(url, &path)?, "Playlist")?;
        Ok((list, self.list_tracks(urn, None)?))
    }
    pub fn list_tracks(&mut self, urn: &str, next: Option<Url>) -> Result<TrackPage, String> {
        let path = format!("/playlists/{urn}/tracks");
        let url = next.unwrap_or_else(|| {
            let mut u = api_endpoint(&path);
            u.query_pairs_mut()
                .append_pair("limit", "200")
                .append_pair("access", "playable")
                .append_pair("linked_partitioning", "true");
            u
        });
        let page = decode_json(self.get(url.clone(), &path)?, "Playlist")?;
        let mut page = catalog::track_page(page, &path);
        page.next = page.next.filter(|next| next != &url);
        Ok(page)
    }
    /// Where a link to SoundCloud leads.
    pub fn resolve(&mut self, link: &Url) -> Result<catalog::Place, String> {
        let mut url = api_endpoint("/resolve");
        url.query_pairs_mut().append_pair("url", link.as_str());
        let res = self.fetch(url, "/resolve")?;
        if !matches!(res.status().as_u16(), 302 | 404) {
            return Err(response_ok(res, "SoundCloud API").err().unwrap_or_default());
        }
        res.headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .and_then(catalog::place_of)
            .ok_or_else(|| "This link leads nowhere".into())
    }
    pub fn profile(&mut self, urn: &str) -> Result<catalog::Sheet, String> {
        if !catalog::user_urn(urn) {
            return Err("Profile: invalid response".into());
        }
        let path = format!("/users/{urn}");
        let user: ProviderUser = decode_json(self.get(api_endpoint(&path), &path)?, "Profile")?;
        let person = catalog::provider_user(user).ok_or("Profile: invalid response")?;
        Ok(catalog::Sheet {
            people: vec![person],
            ..Default::default()
        })
    }
    /// One page of what a profile holds. Later pages come from the address SoundCloud gave.
    pub fn shelf(
        &mut self,
        urn: &str,
        shelf: catalog::Shelf,
        next: Option<Url>,
    ) -> Result<catalog::Sheet, String> {
        use catalog::Shelf::*;
        if !catalog::user_urn(urn) {
            return Err("Profile: invalid response".into());
        }
        let url = match next {
            Some(u) => catalog::user_next_url(u.as_str(), urn, shelf)
                .ok_or("Rejected unexpected API URL")?,
            None => {
                let mut u = api_endpoint(&format!("/users/{urn}/{}", shelf.path()));
                {
                    let mut q = u.query_pairs_mut();
                    q.append_pair("limit", if shelf == Likes { "200" } else { "50" });
                    q.append_pair("linked_partitioning", "true");
                    if matches!(shelf, Tracks | Likes | Reposts) {
                        q.append_pair("access", "playable");
                    }
                    if shelf == Playlists {
                        q.append_pair("show_tracks", "true");
                    }
                }
                u
            }
        };
        let path = url.path().to_owned();
        let res = self.get(url.clone(), &path)?;
        let mut out = catalog::Sheet::default();
        let more = match shelf {
            Tracks | Likes | Reposts => {
                let (rows, more) =
                    decode_json::<Collection<ProviderTrack>>(res, "Profile")?.into_parts();
                out.tracks = rows
                    .into_iter()
                    .filter_map(catalog::provider_track)
                    .collect();
                more
            }
            Playlists => {
                let (rows, more) =
                    decode_json::<Collection<ProviderPlaylist>>(res, "Profile")?.into_parts();
                out.lists = rows;
                more
            }
            Followers | Followings => {
                let (rows, more) =
                    decode_json::<Collection<ProviderUser>>(res, "Profile")?.into_parts();
                out.people = rows
                    .into_iter()
                    .filter_map(catalog::provider_user)
                    .collect();
                more
            }
        };
        out.next = more
            .as_deref()
            .and_then(|v| catalog::user_next_url(v, urn, shelf))
            .filter(|next| next != &url);
        Ok(out)
    }
    pub fn account_likes_page(&mut self, url: Url) -> Result<TrackPage, String> {
        let page = decode_json::<Collection<ProviderTrack>>(
            self.get(url.clone(), "/me/likes/tracks")?,
            "Likes",
        )?;
        let mut page = catalog::track_page(page, "/me/likes/tracks");
        page.next = page.next.filter(|next| next != &url);
        Ok(page)
    }
    pub fn account_playlist_page(
        &mut self,
        url: Url,
    ) -> Result<(Vec<ProviderPlaylist>, Option<Url>), String> {
        let (rows, next) = decode_json::<Collection<ProviderPlaylist>>(
            self.get(url.clone(), "/me/playlists")?,
            "Playlists",
        )?
        .into_parts();
        Ok((
            rows,
            next.as_deref()
                .and_then(|v| catalog::api_next_url(v, "/me/playlists"))
                .filter(|next| next != &url),
        ))
    }
    pub fn disconnect(&self) -> Result<(), String> {
        const LATER: &str = "Could not disconnect; revoke GhoulCloud in SoundCloud settings.";
        if let Way::Server { server, session } = &self.way {
            return match server.leave(session) {
                Ok(true) => Ok(()),
                _ => Err(LATER.into()),
            };
        }
        let res = client()?
            .post("https://api.soundcloud.com/disconnect")
            .header("Authorization", format!("OAuth {}", self.access))
            .send()
            .map_err(|_| LATER.to_string())?;
        if res.status().as_u16() == 204 || res.status().as_u16() == 401 {
            Ok(())
        } else {
            Err(format!(
                "Disconnect returned HTTP {}",
                res.status().as_u16()
            ))
        }
    }
}
/// The answer of SoundCloud as it is, to look at what it sends. Only reads.
#[cfg(feature = "puppet")]
pub fn look(path: &str) -> String {
    let mut held = VOICE.lock().unwrap();
    let Some(s) = held.as_mut() else {
        return "nobody is signed in".into();
    };
    let url = api_endpoint(path);
    let allowed = url.path().to_owned();
    match s.fetch(url, &allowed) {
        Ok(r) => {
            let head = format!(
                "{} {:?}\n",
                r.status(),
                r.headers()
                    .iter()
                    .filter(|(k, _)| k.as_str().contains("limit") || k.as_str() == "location")
                    .collect::<Vec<_>>()
            );
            head + &r.text().unwrap_or_default()
        }
        Err(e) => e,
    }
}
/// One piece of sound or one list, into memory. No token goes along.
pub fn media(url: &Url, max: u64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    if !ghoulcloud::hls::media_url(url) && test_origin().is_none() {
        return Err("SoundCloud sent an unknown stream".into());
    }
    let res = client()?
        .get(routed(url.clone()))
        .send()
        .map_err(|_| "Could not reach SoundCloud".to_string())?;
    let res = response_ok(res, "SoundCloud sound")?;
    let mut bytes = Vec::new();
    res.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Could not reach SoundCloud".to_string())?;
    if bytes.len() as u64 > max {
        return Err("SoundCloud sent an unknown stream".into());
    }
    Ok(bytes)
}
/// Why a track does not start.
pub enum NoSound {
    /// This track will not play, the next one may.
    Track(String),
    /// Nothing will play right now: no network, no sign-in, or SoundCloud asks to wait.
    Now(String),
}
/// Whose access the deck uses. The window sets it at sign-in and clears it at sign-out.
static VOICE: std::sync::Mutex<Option<Session>> = std::sync::Mutex::new(None);
pub fn set_voice(s: Option<Session>) {
    if let Ok(mut v) = VOICE.lock() {
        *v = s;
    }
}
/// More like these: the station of the first one that has something new.
pub fn similar(seeds: &[String], known: &[String]) -> Result<Vec<Track>, String> {
    let mut held = VOICE.lock().map_err(|e| e.to_string())?;
    let s = held.as_mut().ok_or("Sign in to play SoundCloud tracks")?;
    let mut last = Err("SoundCloud has no station for this".to_string());
    for urn in seeds.iter().filter_map(|id| catalog::track_station(id)) {
        match s.station(&urn) {
            Ok(station) => {
                let mut new = station.tracks.to_vec();
                new.retain(|t| !known.contains(&t.id));
                if !new.is_empty() {
                    return Ok(new);
                }
            }
            Err(e) => last = Err(e),
        }
    }
    last
}
/// The streams SoundCloud documents for custom players: GET /tracks/{urn}/streams.
pub fn stream(t: &Track) -> Result<ghoulcloud::hls::Playlist, NoSound> {
    let now = |e: String| NoSound::Now(e);
    let urn = t.id.strip_prefix("sc:").unwrap_or(&t.id);
    if urn.is_empty()
        || !urn
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b":_-".contains(&b))
    {
        return Err(NoSound::Track("SoundCloud sent an unknown stream".into()));
    }
    let mut held = VOICE
        .lock()
        .map_err(|_| now("Sign in to play SoundCloud tracks".into()))?;
    let s = held
        .as_mut()
        .ok_or_else(|| now("Sign in to play SoundCloud tracks".into()))?;
    let path = format!("/tracks/{urn}/streams");
    let res = s.fetch(api_endpoint(&path), &path).map_err(now)?;
    match res.status().as_u16() {
        200 => {}
        403 | 404 | 451 => {
            return Err(NoSound::Track(
                "The author does not let other apps play this track".into(),
            ))
        }
        _ => {
            return Err(now(response_ok(res, "SoundCloud API")
                .err()
                .unwrap_or_default()))
        }
    }
    #[derive(Deserialize)]
    struct Streams {
        hls_aac_160_url: Option<String>,
        hls_mp3_128_url: Option<String>,
    }
    let all: Streams = decode_json(res, "SoundCloud API").map_err(now)?;
    // A preview is not offered as if it were the track.
    let link = all
        .hls_aac_160_url
        .or(all.hls_mp3_128_url)
        .and_then(|u| Url::parse(&u).ok())
        .filter(|u| u.path().starts_with("/tracks/"))
        .ok_or_else(|| {
            NoSound::Track("SoundCloud gives only a preview of this track to other apps".into())
        })?;
    let path = link.path().to_owned();
    let res = s.fetch(link, &path).map_err(now)?;
    let place = res
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| Url::parse(v).ok());
    drop(held);
    let Some(place) = place else {
        return Err(now(response_ok(res, "SoundCloud API")
            .err()
            .unwrap_or_else(|| "SoundCloud sent an unknown stream".into())));
    };
    let text = media(&place, 4 * 1024 * 1024).map_err(now)?;
    ghoulcloud::hls::Playlist::parse(&String::from_utf8_lossy(&text), &place)
        .map_err(NoSound::Track)
}
pub fn connect(id: String, secret: String) -> Result<Session, String> {
    let res = client()?
        .post("https://secure.soundcloud.com/oauth/token")
        .basic_auth(&id, Some(&secret))
        .form(&[("grant_type", "client_credentials")])
        .send()
        .map_err(|_| "Could not reach SoundCloud".to_string())?;
    let token: Token = decode_json(response_ok(res, "App authorization")?, "App authorization")?;
    Ok(Session::from_token(id, secret, token))
}
pub fn search(session: &mut Session, query: String) -> Result<TrackPage, String> {
    let mut url = api_endpoint("/tracks");
    url.query_pairs_mut()
        .append_pair("q", &query)
        .append_pair("limit", "30")
        .append_pair("access", "playable")
        .append_pair("linked_partitioning", "true");
    search_next(session, url)
}
pub fn search_next(session: &mut Session, url: Url) -> Result<TrackPage, String> {
    let page =
        decode_json::<Collection<ProviderTrack>>(session.get(url.clone(), "/tracks")?, "Catalog")?;
    let mut page = catalog::track_page(page, "/tracks");
    page.next = page.next.filter(|next| next != &url);
    Ok(page)
}
#[derive(Clone, Default)]
pub struct AccountData {
    /// A one-way label of the account.
    pub key: String,
    pub username: String,
    pub me: Option<catalog::Profile>,
    pub likes: Vec<Track>,
    pub playlists: Vec<ProviderPlaylist>,
    pub next_likes: Option<Url>,
    pub next_playlists: Option<Url>,
}

/// How loud a track is from start to end, 0 to 255: read off the picture SoundCloud draws of it,
/// where the sound is a hole in a light sheet.
pub fn fetch_wave(raw: &str) -> Result<Vec<u8>, String> {
    let url = catalog::official_wave_url(raw).ok_or("Invalid wave URL")?;
    let img = image_at(url)?.to_rgba8();
    let (w, h) = img.dimensions();
    if w < 100 || h < 20 {
        return Err("Empty wave".into());
    }
    let column = |x: u32| {
        let clear = (0..h).filter(|y| img.get_pixel(x, *y).0[3] < 128).count();
        (clear * 255 / h as usize) as u8
    };
    Ok((0..w).map(column).collect())
}
/// Only provider-supplied artwork, no authorization header, no redirects, bounded
/// download and image decode. The user opted into official catalog access.
pub fn fetch_artwork(raw: &str) -> Result<eframe::egui::ColorImage, String> {
    let url =
        catalog::official_artwork_url(raw).ok_or_else(|| "Invalid artwork URL".to_string())?;
    // The address in the answer is a 100 pixel picture. The same place has a larger one.
    Url::parse(&url.as_str().replace("-large.", "-t300x300."))
        .map_err(|e| e.to_string())
        .and_then(picture)
        .or_else(|_| picture(url))
}
/// The white logo from developers.soundcloud.com/docs/api/buttons-logos.
pub fn fetch_logo() -> Result<eframe::egui::ColorImage, String> {
    const PLACE: &str = "https://developers.soundcloud.com/assets/logo_white-e5225cd1b2400b0a6afb7e9db54db9c118307bc0c7e35a55cd93da98769fd57f.png";
    picture(Url::parse(PLACE).map_err(|e| e.to_string())?)
}
fn picture(url: Url) -> Result<eframe::egui::ColorImage, String> {
    let img = image_at(url)?.thumbnail(256, 256).to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return Err("Empty artwork".into());
    }
    Ok(eframe::egui::ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        img.as_raw(),
    ))
}
fn image_at(url: Url) -> Result<image::DynamicImage, String> {
    use std::io::Read;
    let res = response_ok(
        client()?
            .get(routed(url))
            .send()
            .map_err(|_| "Artwork unavailable".to_string())?,
        "Artwork",
    )?;
    const MAX: u64 = 2 * 1024 * 1024;
    if res.content_length().is_some_and(|v| v > MAX) {
        return Err("Artwork too large".into());
    }
    let mime = res
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !matches!(
        mime.split(';').next().unwrap_or("").trim(),
        "image/jpeg" | "image/png" | "image/webp"
    ) {
        return Err("Unexpected artwork media type".into());
    }
    let mut bytes = Vec::new();
    res.take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Artwork unavailable".to_string())?;
    if bytes.len() as u64 > MAX {
        return Err("Artwork too large".into());
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| "Invalid artwork".to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(|_| "Invalid artwork".to_string())
}
