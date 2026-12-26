// Shared by the Windows client and the headless UI check through include!.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Page {
    Home,
    Search,
    Library,
    Together,
    Likes,
    Playlist(usize),
    CloudPlaylist(usize),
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
    /// An invitation was accepted in Discord: the code of the session.
    JoinRoom(String),
}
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
    /// Edit Menu mode, and the entry that is being dragged with the pointer offset inside it.
    menu_edit: bool,
    menu_drag: Option<(ghoulcloud::Nav, f32)>,

    status: String,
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
    update: Option<Result<Option<String>, String>>,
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
            menu_edit: false,
            menu_drag: None,
            status: String::new(),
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
    fn owner(&self) -> bool {
        self.account.as_ref().is_some_and(api::Session::owner)
    }
    /// The colors of this moment.
    fn palette(&self, seconds: f64) -> Palette {
        if self.state.paint.on {
            custom(&self.state.paint, seconds, self.state.reduced_motion)
        } else {
            palette(self.state.theme)
        }
    }
    /// Tells the card about new settings, but not about half-typed ones.
    fn tell_discord(&mut self, ctx: &egui::Context) {
        let typing = ctx.memory(|m| {
            m.focused().is_some_and(|f| {
                ["discord-label", "discord-link"].iter().any(|i| f == egui::Id::new(i))
            })
        });
        if !typing && self.told != self.state.discord {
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
