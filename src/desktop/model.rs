// Shared by the Windows client and the headless UI check through include!.
/// Everything a restart needs to go on at the same place. The first half is kept up to date by the
/// window, the second half is looked up at the moment of the restart.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Resume {
    page: Page,
    last_page: Page,
    back: Vec<Page>,
    scroll: f32,
    query: String,
    shelf: ghoulcloud::catalog::Shelf,
    muted: Option<f32>,
    flow: Flow,
    queue: Vec<String>,
    recent: Vec<String>,
    /// Catalog tracks that the lists above speak of. They are never written to disk.
    cloud: Vec<Track>,
    /// Nothing half done: no open question, no half-typed field, no session with others.
    #[serde(skip)]
    quiet: bool,

    track: Option<Track>,
    at_ms: u64,
    playing: bool,
    show: u32,
    rect: [i32; 4],
    above: i64,
    front: bool,
    from: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
enum Page {
    #[default]
    Home,
    Search,
    Library,
    Together,
    Likes,
    Playlist(usize),
    CloudPlaylist(usize),
    /// Somebody on SoundCloud, and one of their playlists.
    Profile(String),
    ProfileList(String, usize),
    /// A station or another playlist that SoundCloud made.
    Station(String),
    /// New tracks of the people the listener follows.
    Feed,
    /// The rhythm game.
    Rhythm,
    /// A shared rhythm with its marks and comments.
    Map(String),
    /// Music from other services.
    Transfer,
    /// Private messages: all conversations, and one of them.
    Talks,
    Talk(String),
    /// One track with its comments, by the id it has here.
    Track(String),
    /// A playlist of anybody on SoundCloud.
    List(String),
    Settings,
    CloudLibrary,
    Invites,
    Queue,
}
enum Event {
    Connected(Result<api::Session, String>, bool),
    Found(
        Result<ghoulcloud::catalog::TrackPage, String>,
        api::Session,
        String,
        bool,
    ),
    AccountRefresh(Result<api::AccountData, String>, api::Session, bool),
    AccountMoreLikes(Result<ghoulcloud::catalog::TrackPage, String>, api::Session),
    AccountMorePlaylists(
        Result<(Vec<ghoulcloud::catalog::ProviderPlaylist>, Option<url::Url>), String>,
        api::Session,
    ),
    Cover(String, Result<egui::ColorImage, String>),
    Imported(Vec<Track>, usize),
    /// The file dialog was closed. Nothing was picked when it is empty.
    Picked(Vec<PathBuf>),
    Account(Result<(api::Session, api::AccountData), String>),
    /// The sign-in page, in case the browser did not open.
    LoginPage(String),
    AccountDisconnected(Result<(), String>),
    Invites(Result<ghoulcloud::service::Invites, String>),
    /// The version ready for the next start, and whether nobody asked for the check.
    Update(Result<Option<String>, String>, bool),
    Station(
        String,
        Result<ghoulcloud::catalog::Station, String>,
        api::Session,
    ),
    /// Selections for this listener.
    Picks(Vec<ghoulcloud::catalog::Station>, api::Session),
    LikedStations(
        Result<Vec<ghoulcloud::catalog::Station>, String>,
        api::Session,
    ),
    StationLiked(String, bool, Result<(), String>, api::Session),
    /// Somebody's profile, or a shelf of it (true: one more page of it).
    Visited(
        String,
        Option<(ghoulcloud::catalog::Shelf, bool)>,
        Result<ghoulcloud::catalog::Sheet, String>,
        api::Session,
    ),
    /// An invitation was accepted in Discord: the code of the session.
    JoinRoom(String),
    /// What a worker brought, and what to do with it here.
    Then(Box<dyn FnOnce(&mut App) + Send>),
}
/// The end of a message that waits for the listener.
const LASTS: f64 = 1e9;
/// The place of SoundCloud's logo among the covers.
const LOGO: &str = "soundcloud-logo";
/// Separate requests do not block each other: likes may load while a search runs.
#[derive(Clone, Copy, Default)]
struct Busy {
    app: bool,
    account: bool,
    search: bool,
    invites: bool,
    update: bool,
    profile: bool,
    station: bool,
    picks: bool,
}
struct InviteNew {
    label: String,
    people: u32,
    days: u32,
}
struct InviteEdit {
    id: String,
    label: String,
    left: u32,
    days: Option<u32>,
    remove: bool,
}
/// A filtered and sorted list, rebuilt only when something it depends on changes.
struct View {
    key: u64,
    rows: Arc<Vec<Track>>,
}
struct App {
    state: State,
    path: PathBuf,
    page: Page,
    last_page: Page,
    /// Bumped by every change of the library or the account lists.
    rev: u64,
    views: HashMap<&'static str, View>,
    dirty: bool,

    engine: Engine,
    deck: Deck,
    flow: Flow,
    muted: Option<f32>,
    discord: Discord,

    query: String,
    query_at: Option<f64>,
    search_focus: bool,
    remote: Arc<Vec<Track>>,
    remote_query: String,
    remote_next: Option<url::Url>,
    token: Option<api::Session>,
    account: Option<api::Session>,
    account_data: Option<api::AccountData>,
    client_id: String,
    client_secret: String,
    login_cancel: Option<Arc<AtomicBool>>,
    login_page: Option<String>,
    /// The sign-in server that came with this copy of the program.
    server: Option<api::Server>,
    invite: String,
    /// Sign-out, or a switch to another account (true), waits for a yes.
    leaving: Option<bool>,
    /// Start a new sign-in as soon as the sign-out is through.
    switch: bool,
    account_trouble: String,
    busy: Busy,

    likes_filter: String,
    likes_from: usize,
    library_filter: String,
    library_sort: usize,
    new_playlist: String,
    naming: bool,
    playlist_rename: Option<(usize, String)>,
    pending_playlist_delete: Option<usize>,
    /// The same for a playlist on SoundCloud, by its name there.
    pending_cloud_delete: Option<String>,
    /// Edit Menu mode, and the entry that is being dragged with the pointer offset inside it.
    menu_edit: bool,
    /// The chosen entry is held by the hand, so far below its upper edge.
    menu_hold: Option<f32>,
    menu_drag: Option<(ghoulcloud::Nav, f32)>,

    status: String,
    /// When somebody was last seen at the window.
    touched: f64,
    toast: (String, f64),
    styled: Option<Palette>,
    invites: Option<ghoulcloud::service::Invites>,
    invite_new: InviteNew,
    invite_edit: Option<InviteEdit>,
    invites_ended: bool,
    /// Whether Discord runs here. Looked up once, for the one question about it.
    discord_here: Option<bool>,
    /// The card settings the Discord thread knows.
    told: ghoulcloud::presence::Prefs,
    club: club_page::Club,
    transfer: transfer_page::Transfer,
    atlas: atlas::Atlas,
    skins: dress::Skins,
    rhythm: game::Rhythm,
    /// A round that runs. It has the whole window.
    game: Option<Box<game::Game>>,
    /// The two colors of every cover that was seen, by the id of its track.
    tints: HashMap<String, [ghoulcloud::paint::Rgb; 2]>,
    /// The colors on their way to those of the cover, and when they were there last.
    tinted: Option<(ghoulcloud::paint::Glass, f64)>,
    recoloring: bool,
    /// The first word of the name while it is being typed.
    word: Option<String>,
    /// The name Windows was told.
    told_name: String,
    /// The mark the glass knows.
    told_mark: ghoulcloud::mark::Mark,
    /// The same for the picture of the window. None: Windows was not told yet.
    told_icon: Option<ghoulcloud::mark::Mark>,
    icon_view: Option<egui::TextureHandle>,
    update: Option<Result<Option<String>, String>>,
    visits: HashMap<String, profile_page::Visit>,
    social: social::Social,
    stations: HashMap<String, ghoulcloud::catalog::Station>,
    /// Pressed, but not here yet: the station and the track it was made from.
    station_wanted: Option<(String, Track)>,
    station_trouble: String,
    picks: Vec<ghoulcloud::catalog::Station>,
    picks_at: Option<f64>,
    liked_stations: Vec<ghoulcloud::catalog::Station>,
    /// They are asked for once, when the first page needs them.
    liked_asked: bool,
    shelf: ghoulcloud::catalog::Shelf,
    /// Where "Back" leads from a profile.
    back: Vec<Page>,
    /// Shared with the thread that restarts the app.
    trace: Arc<std::sync::Mutex<Resume>>,
    /// After a restart: the page and its place, until they could be shown again.
    page_wanted: Option<Page>,
    scroll_wanted: Option<f32>,
    /// The version before, for the small mark after a restart.
    updated_from: Option<String>,
    /// The window as Windows knows it. 0: none.
    window: isize,
    party: Party,
    together: Arc<ghoulcloud::together::View>,
    /// The name and the choice that the session thread knows.
    told_party: (Option<String>, bool),
    pending_join: Option<String>,
    room_code: String,
    importing: bool,
    covers: HashMap<String, Option<egui::TextureHandle>>,
    cover_inflight: HashSet<String>,
    events: mpsc::Receiver<Event>,
    sender: mpsc::Sender<Event>,
}
impl App {
    fn blank(state: State, path: PathBuf, engine: Engine, discord: Discord, party: Party) -> Self {
        let (sender, events) = mpsc::channel();
        Self {
            told: state.discord.clone(),
            club: club_page::Club::default(),
            transfer: transfer_page::Transfer::default(),
            atlas: atlas::Atlas::default(),
            skins: dress::Skins::default(),
            rhythm: game::Rhythm::default(),
            game: None,
            tints: HashMap::new(),
            tinted: None,
            recoloring: false,
            word: None,
            told_name: String::new(),
            told_mark: Default::default(),
            told_icon: None,
            icon_view: None,
            update: None,
            state,
            path,
            page: Page::Home,
            last_page: Page::Home,
            rev: 0,
            views: HashMap::new(),
            dirty: false,
            engine,
            deck: Deck::default(),
            flow: Flow::default(),
            muted: None,
            discord,
            query: String::new(),
            query_at: None,
            search_focus: false,
            remote: Arc::default(),
            remote_query: String::new(),
            remote_next: None,
            token: None,
            account: None,
            account_data: None,
            client_id: String::new(),
            client_secret: String::new(),
            login_cancel: None,
            login_page: None,
            server: api::server(),
            invite: String::new(),
            leaving: None,
            switch: false,
            account_trouble: String::new(),
            busy: Busy::default(),
            likes_filter: String::new(),
            likes_from: 0,
            library_filter: String::new(),
            library_sort: 0,
            new_playlist: String::new(),
            naming: false,
            playlist_rename: None,
            pending_playlist_delete: None,
            pending_cloud_delete: None,
            menu_edit: false,
            menu_hold: None,
            menu_drag: None,
            status: String::new(),
            touched: 0.,
            toast: (String::new(), 0.),
            styled: None,
            invites: None,
            invite_new: InviteNew {
                label: String::new(),
                people: 1,
                days: 30,
            },
            invite_edit: None,
            invites_ended: false,
            discord_here: None,
            visits: HashMap::new(),
            social: Default::default(),
            stations: HashMap::new(),
            station_wanted: None,
            station_trouble: String::new(),
            picks: vec![],
            picks_at: None,
            liked_stations: vec![],
            liked_asked: false,
            shelf: Default::default(),
            back: vec![],
            trace: Arc::default(),
            page_wanted: None,
            scroll_wanted: None,
            updated_from: None,
            window: 0,
            party,
            together: Arc::default(),
            told_party: (None, false),
            pending_join: None,
            room_code: String::new(),
            importing: false,
            covers: HashMap::new(),
            cover_inflight: HashSet::new(),
            events,
            sender,
        }
    }
    /// The lists of a restart. Called after every change of what comes next.
    fn trace_lists(&self) {
        let Ok(mut r) = self.trace.lock() else { return };
        r.flow = self.flow.clone();
        r.queue = self.state.queue.clone();
        r.recent = self.state.recent.clone();
        let ids: HashSet<&str> = r
            .flow
            .all()
            .chain(r.queue.iter().map(String::as_str))
            .chain(r.recent.iter().map(String::as_str))
            .collect();
        let cloud = self.state.cloud.values();
        let cloud = cloud
            .filter(|t| ids.contains(t.id.as_str()))
            .cloned()
            .collect();
        drop(ids);
        r.cloud = cloud;
    }
    /// The page of a restart, once per frame.
    fn trace_page(&self, scroll: f32) {
        let Ok(mut r) = self.trace.lock() else { return };
        r.page = self.page_wanted.clone().unwrap_or(self.page.clone());
        r.last_page = self.last_page.clone();
        r.back.clone_from(&self.back);
        r.scroll = self.scroll_wanted.unwrap_or(scroll);
        r.query.clone_from(&self.query);
        r.shelf = self.shelf;
        r.muted = self.muted;
        let b = &self.busy;
        let busy = b.app || b.account || b.invites || self.importing || self.login_cancel.is_some();
        let asking = self.leaving.is_some()
            || self.naming
            || self.menu_edit
            || self.playlist_rename.is_some()
            || self.pending_playlist_delete.is_some()
            || self.invite_edit.is_some();
        let typed = [
            &self.invite,
            &self.room_code,
            &self.new_playlist,
            &self.invite_new.label,
            &self.client_id,
            &self.client_secret,
            &self.social.draft,
        ]
        .iter()
        .any(|s| !s.is_empty());
        let room = self.together.room.is_some() || !self.together.calls.is_empty();
        r.quiet = !(busy || asking || typed || room || self.dirty || self.pending_join.is_some());
    }
    /// Goes on where the version before stopped.
    fn go_on_from(&mut self, r: &Resume) {
        for t in &r.cloud {
            self.state.cloud.insert(t.id.clone(), t.clone());
        }
        self.state.queue.clone_from(&r.queue);
        self.state.recent.clone_from(&r.recent);
        self.flow = r.flow.clone();
        if let Some(t) = &r.track {
            // It may have moved on by itself while the window was minimized.
            if self.flow.now() != Some(t.id.as_str()) {
                self.state.moved_to(&mut self.flow, &t.id);
            }
        }
        self.last_page = r.last_page.clone();
        self.back.clone_from(&r.back);
        self.query.clone_from(&r.query);
        self.shelf = r.shelf;
        self.muted = r.muted;
        if r.page == Page::Search {
            self.query_at = Some(0.);
        }
        self.page_wanted = Some(r.page.clone());
        self.scroll_wanted = Some(r.scroll).filter(|y| *y > 0.);
        self.updated_from = Some(r.from.clone());
        self.send_plan();
    }
    /// A page of the account can be shown only after the account is back.
    fn show_wanted(&mut self, now: f64) {
        let Some(page) = &self.page_wanted else {
            return;
        };
        let needs = match page {
            Page::CloudPlaylist(i) => Some(*i),
            Page::Profile(_)
            | Page::ProfileList(..)
            | Page::Station(_)
            | Page::Feed
            | Page::Track(_)
            | Page::List(_)
            | Page::Invites => Some(0),
            _ => None,
        };
        let there = self.account_data.as_ref();
        let ready = match (needs, page) {
            (None, _) => true,
            (Some(i), Page::CloudPlaylist(_)) => there.is_some_and(|d| d.playlists.len() > i),
            (Some(_), _) => there.is_some(),
        };
        if ready {
            // A playlist of somebody is gone with the old version: their profile is next to it.
            self.page = match page.clone() {
                Page::ProfileList(urn, _) => Page::Profile(urn),
                page => page,
            };
            if self.page == Page::Invites {
                self.open_invites();
            }
        }
        if ready || now > 30. {
            self.page_wanted = None;
        }
    }
    fn owner(&self) -> bool {
        self.account.as_ref().is_some_and(api::Session::owner)
    }
    /// The colors of this moment.
    /// The colors that follow the cover of the track on the deck. They flow into the next ones.
    fn adapted(&mut self, now: f64) -> Option<Palette> {
        let a = self.state.adapt;
        let track = self.deck.track.as_ref().filter(|_| a.on);
        let Some(t) = track else {
            self.tinted = None;
            self.recoloring = false;
            return None;
        };
        let calm = self.state.reduced_motion;
        let to = match self.tints.get(&t.id) {
            Some(c) => a.glass(*c, &self.state.paint, now, calm),
            // Its cover is on the way: stay with the last one until then.
            None => self.tinted?.0,
        };
        let shown = match self.tinted {
            Some((from, at)) if !calm && from != to => {
                let part = 1. - (-(now - at).clamp(0., 0.1) as f32 * 5.).exp();
                let next = ghoulcloud::paint::toward(&from, &to, part);
                // Whole numbers stop short of the end.
                if next == from {
                    to
                } else {
                    next
                }
            }
            _ => to,
        };
        self.recoloring = shown != to;
        self.tinted = Some((shown, now));
        Some(of_glass(shown, a.gradient))
    }
    fn palette(&self, seconds: f64) -> Palette {
        if self.state.paint.on || self.state.adapt.on {
            custom(&self.state.paint, seconds, self.state.reduced_motion)
        } else if self.state.black() {
            custom(&Default::default(), 0., true)
        } else {
            palette(self.state.theme)
        }
    }
    /// Tells the card about new settings.
    fn tell_discord(&mut self) {
        if self.told != self.state.discord {
            self.told = self.state.discord.clone();
            self.discord
                .set(self.told.clone(), self.state.lang == Language::Russian);
        }
    }
    fn say(&mut self, en: &'static str, ru: &'static str) {
        self.status = tr(self.state.lang, en, ru).into();
    }
    fn view(
        &mut self,
        slot: &'static str,
        key: impl std::hash::Hash,
        make: impl FnOnce(&Self) -> Vec<Track>,
    ) -> Arc<Vec<Track>> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.rev, key).hash(&mut h);
        let key = h.finish();
        if let Some(v) = self.views.get(slot).filter(|v| v.key == key) {
            return v.rows.clone();
        }
        let rows = Arc::new(make(self));
        self.views.insert(
            slot,
            View {
                key,
                rows: rows.clone(),
            },
        );
        rows
    }
}
