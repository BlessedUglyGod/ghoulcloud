//! The shipping window with stand-ins for sound, Discord, the network and the disk.
//! Everything under src/desktop that decides what a press means or how it looks is the real file.
use eframe::egui::{
    self, Align, Color32 as C, Frame, Layout, Pos2, Rect, RichText as R, Sense, Stroke, Vec2,
};
use ghoulcloud::{flow::Flow, format_time, Language, Source, State, Theme, Track};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::Duration,
};
mod api {
    use super::*;
    #[derive(Clone, Default)]
    pub struct Session {
        pub by_server: bool,
        pub owner: bool,
    }
    impl Session {
        pub fn owner(&self) -> bool {
            self.owner
        }
        pub fn by_server(&self) -> bool {
            self.by_server
        }
    }
    #[derive(Clone)]
    pub struct Server;
    impl Server {
        pub fn page(&self, path: &str) -> Option<String> {
            Some(format!("https://sign-in.example{path}"))
        }
    }
    pub fn refused() -> Option<String> {
        None
    }
    pub fn server() -> Option<Server> {
        None
    }
    pub fn open_page(url: &str) -> Result<(), ()> {
        crate::that(url)
    }
    #[derive(Clone, Default)]
    pub struct AccountData {
        pub key: String,
        pub username: String,
        pub me: Option<ghoulcloud::catalog::Profile>,
        pub likes: Vec<Track>,
        pub playlists: Vec<ghoulcloud::catalog::ProviderPlaylist>,
        pub next_likes: Option<url::Url>,
        pub next_playlists: Option<url::Url>,
    }
    pub fn saved_key_path() -> Option<PathBuf> {
        None
    }
    pub fn forget_account() {}
    pub fn set_voice(_: Option<Session>) {}
}
const VERSION: &str = env!("CARGO_PKG_VERSION");
const UPDATES: bool = true;

#[path = "../../../src/desktop/atlas.rs"]
mod atlas;
#[path = "../../../src/desktop/club_page.rs"]
mod club_page;
#[path = "../../../src/desktop/dress.rs"]
mod dress;
#[path = "../../../src/desktop/transfer_page.rs"]
mod transfer_page;
mod player {
    pub struct Sound;
}
#[path = "../../../src/desktop/controls.rs"]
mod controls;
#[path = "../../../src/desktop/desk.rs"]
mod desk;
#[path = "fingers.rs"]
mod fingers;
#[path = "../../../src/desktop/game.rs"]
mod game;
#[path = "../../../src/desktop/glass.rs"]
mod glass;
#[path = "../../../src/desktop/icons.rs"]
mod icons;
#[path = "../../../src/desktop/invites.rs"]
mod invites;
#[path = "lens.rs"]
mod lens;
#[path = "../../../src/desktop/letters.rs"]
mod letters;
#[path = "../../../src/desktop/motion.rs"]
mod motion;
#[path = "../../../src/desktop/pages.rs"]
mod pages;
#[path = "../../../src/desktop/profile_page.rs"]
mod profile_page;
#[path = "../../../src/desktop/settings.rs"]
mod settings;
#[path = "../../../src/desktop/shell.rs"]
mod shell;
#[path = "../../../src/desktop/social.rs"]
mod social;
#[path = "../../../src/desktop/station_page.rs"]
mod station_page;
#[path = "../../../src/desktop/theme.rs"]
mod theme;
#[path = "../../../src/desktop/together_page.rs"]
mod together_page;
#[path = "../../../src/desktop/track_rows.rs"]
mod track_rows;
#[path = "../../../src/desktop/transport.rs"]
mod transport;
use glass::*;
use icons::*;
use letters::readable;
use theme::*;

include!("../../../src/desktop/model.rs");

fn unix_ms() -> u64 {
    1_700_000_000_000
}
/// Same surface as the audio thread's handle. Obeys at once, makes no sound, keeps a log.
#[derive(Clone, Debug, Default)]
struct Deck {
    track: Option<Track>,
    playing: bool,
    loading: bool,
    ready: bool,
    length: Option<Duration>,
    at: Duration,
}
impl Deck {
    fn position(&self) -> Duration {
        self.at
    }
}
#[allow(dead_code)]
enum Note {
    Next(Track),
    Back(Track),
    Skipped(Track, String),
    More(String, Vec<Track>),
    Resting,
    Ended,
    Sound(String),
}
#[derive(Default)]
struct Engine {
    deck: RefCell<Deck>,
    log: RefCell<Vec<String>>,
    plan: RefCell<Vec<String>>,
    notes: RefCell<VecDeque<Note>>,
}
impl Engine {
    fn did(&self, s: impl Into<String>) {
        self.log.borrow_mut().push(s.into());
    }
    fn deck(&self) -> Deck {
        self.deck.borrow().clone()
    }
    fn note(&self) -> Option<Note> {
        self.notes.borrow_mut().pop_front()
    }
    fn load(&self, t: Track) {
        self.did(format!("load {}", t.title));
        *self.deck.borrow_mut() = Deck {
            length: t.seconds.map(Duration::from_secs),
            track: Some(t),
            playing: true,
            loading: false,
            at: Duration::ZERO,
            ready: true,
        };
    }
    fn play(&self) {
        self.did("play");
        self.deck.borrow_mut().playing = true;
    }
    fn pause(&self) {
        self.did("pause");
        self.deck.borrow_mut().playing = false;
    }
    fn seek(&self, to: Duration) {
        self.did(format!("seek {}", to.as_secs()));
        self.deck.borrow_mut().at = to;
    }
    fn touch(&self) {}
    fn volume(&self, v: f32) {
        self.did(format!("volume {:.0}", v * 100.));
    }
    fn show(&self, t: Track) {
        self.did(format!("show {}", t.title));
        *self.deck.borrow_mut() = Deck {
            length: t.seconds.map(Duration::from_secs),
            track: Some(t),
            ..Deck::default()
        };
    }
    fn alone(&self) {
        self.did("alone");
    }
    fn knock(&self, grade: u8, _: ghoulcloud::rhythm::Kit, _: u16, _: u8) {
        self.did(format!("knock {grade}"));
    }
    fn sound(&self, _: Arc<player::Sound>, _: u8) {
        self.did("sound of a skin");
    }
    fn prepare(&self, t: Track) {
        self.show(t);
        self.deck.borrow_mut().ready = true;
    }
    fn stop(&self) {
        self.did("stop");
        *self.deck.borrow_mut() = Deck::default();
    }
    fn ahead(&self, tracks: Vec<Track>, _behind: Vec<Track>, _repeat: bool) {
        *self.plan.borrow_mut() = tracks.into_iter().map(|t| t.title).collect();
    }
}
#[allow(dead_code)]
#[derive(Clone)]
enum Link {
    Off,
    Ready,
    Shown,
    Closed,
    Refused(String),
}
mod discord {
    pub fn here() -> bool {
        true
    }
}
struct Me {
    session: api::Session,
    name: String,
    visible: bool,
    urn: Option<String>,
}
/// The session thread: keeps what was asked, shows what a test puts in.
#[derive(Default)]
struct Party {
    view: RefCell<Arc<ghoulcloud::together::View>>,
    asked: RefCell<Vec<ghoulcloud::together::Op>>,
}
impl Party {
    fn me(&self, _: Option<Me>) {}
    fn ask(&self, op: ghoulcloud::together::Op) {
        self.asked.borrow_mut().push(op);
    }
    fn view(&self) -> Arc<ghoulcloud::together::View> {
        self.view.borrow().clone()
    }
    fn notice(&self) -> Option<String> {
        None
    }
}
struct Discord;
impl Discord {
    fn round(&self, _: Option<ghoulcloud::presence::Round>) {}
    fn link(&self) -> Link {
        Link::Ready
    }
    fn set(&self, _: ghoulcloud::presence::Prefs, _: bool) {}
}
impl App {
    fn connect_saved(&mut self) {}
    fn connect(&mut self) {}
    fn restore_account(&mut self) {}
    fn login_account(&mut self) {
        self.engine.did("sign in");
    }
    fn refresh_account(&mut self) {
        self.engine.did("refresh");
    }
    fn disconnect_account(&mut self) {
        self.engine
            .did(if self.switch { "switch" } else { "sign out" });
    }
    fn check_update(&mut self) {
        self.engine.did("check update");
    }
    fn auto_updates(&mut self, on: bool) {
        self.state.updates_off = !on;
    }
    fn ask_station(&mut self, urn: &str) {
        self.busy.station = true;
        self.engine.did(format!("station {urn}"));
    }
    fn ask_liked_stations(&mut self) {}
    fn ask_feed(&mut self, more: bool) {
        self.engine.did(format!("feed {more}"));
    }
    fn ask_heard(&mut self) {}
    fn ask_track(&mut self, id: &str) {
        self.engine.did(format!("track {id}"));
        self.social.track_trouble = "asked".into();
    }
    fn ask_talk(&mut self, id: &str, more: bool) {
        self.social.talks.entry(id.into()).or_default().next = None;
        self.engine.did(format!("talk {id} {more}"));
    }
    fn send_comment(&mut self, id: &str, at: Option<u64>) {
        let text = self.social.draft.trim().to_owned();
        self.engine.did(format!("comment {id} {at:?} {text}"));
    }
    fn ask_names(&mut self, what: &'static str) {
        if self.social.asked.insert(what) {
            self.engine.did(format!("names {what}"));
        }
    }
    fn do_deed(&mut self, deed: ghoulcloud::catalog::Deed, on: bool, _: Option<Track>) {
        self.engine.did(format!("deed {deed:?} {on}"));
    }
    fn ask_found(&mut self, what: social::Looking, query: &str) {
        self.social.waiting += 1;
        self.engine.did(format!("find {what:?} {query}"));
    }
    fn ask_list(&mut self, urn: &str, more: bool) {
        self.engine.did(format!("list {urn} {more}"));
    }
    fn follow_link(&mut self, link: url::Url) {
        self.engine.did(format!("link {link}"));
    }
    fn ask_wave(&mut self, _: &str, _: &str) {}
    fn ask_picks(&mut self) {
        self.engine.did("picks");
    }
    fn like_station(&mut self, urn: &str, on: bool) {
        self.engine.did(format!("like {on} {urn}"));
    }
    fn ask_profile(
        &mut self,
        urn: &str,
        what: Option<(ghoulcloud::catalog::Shelf, Option<url::Url>)>,
    ) {
        self.busy.profile = true;
        self.engine
            .did(format!("profile {urn} {:?}", what.map(|w| w.0)));
    }
    fn restart_updated(&mut self) {
        self.engine.did("restart");
    }
    fn change_invites(&mut self, c: ghoulcloud::service::Change) {
        self.engine.did(format!("{c:?}"));
    }
    fn search_cloud(&mut self) {
        self.query_at = None;
        self.engine.did(format!("search {}", self.query.trim()));
    }
    fn search_more(&mut self) {}
    fn more_account_likes(&mut self) {
        self.engine.did("more likes");
        if let Some(d) = &mut self.account_data {
            d.next_likes = None;
        }
    }
    fn more_account_playlists(&mut self) {}
    fn want_logo(&mut self) {}
    fn follow_mark(&mut self, _: &egui::Context) {}
    fn follow_icon(&mut self, _: &egui::Context) {}
    fn delete_cloud_list(&mut self, urn: String) {
        self.engine.did(format!("delete {urn}"));
    }
    fn load_charts(&mut self) {}
    fn load_transfer(&mut self) {}
    fn save_transfer(&mut self) {
        self.engine.did("lists saved");
    }
    fn take_lists(&mut self, _: Vec<PathBuf>) {}
    fn pick_lists(&mut self) {
        self.engine.did("pick lists");
    }
    fn paste_lists(&mut self) {}
    fn start_transfer(&mut self, _: &egui::Context) {
        self.engine.did("look for tracks");
        self.transfer.going = Some(Arc::new(AtomicBool::new(true)));
    }
    fn list_maps(&mut self) {}
    fn maps_for(&mut self, _: &Track) {}
    fn family_for(&mut self, c: &ghoulcloud::rhythm::Chart) {
        let rows = self.atlas.rows.iter();
        let mine = rows.filter(|r| r.head.as_ref().is_some_and(|h| atlas::of_set(c, h)));
        let beats = mine.filter_map(|r| self.read_map(r));
        self.atlas.family = Some((c.id, beats.map(atlas::Found::of).collect()));
    }
    fn read_map(&self, r: &atlas::Row) -> Option<ghoulcloud::osu::Beat> {
        ghoulcloud::osu::Beat::read(&r.path.to_string_lossy())
    }
    fn map_by_number(&self, _: u32) -> Option<ghoulcloud::rhythm::Chart> {
        None
    }
    fn aligned(&self, _: &ghoulcloud::rhythm::Chart, _: &Track) -> i32 {
        120
    }
    fn take_maps(&mut self, _: Vec<PathBuf>) {}
    fn open_map_page(&mut self, set: u32) {
        self.engine.did(format!("page of map {set}"));
    }
    fn fetch_cloud_map(&mut self, m: &ghoulcloud::club::Map, _: egui::Context) {
        self.engine.did(format!("cloud map {}", m.cloud));
    }
    fn keep_ghost(&mut self, g: ghoulcloud::ghost::Ghost) {
        self.rhythm
            .ghosts
            .retain(|x| x.level != g.level || x.by != g.by);
        self.rhythm.ghosts.push(g);
    }
    fn drop_ghosts(&mut self, _: u64) {}
    fn send_ghost(&mut self, g: &ghoulcloud::ghost::Ghost, _: &Track) {
        self.engine.did(format!("challenge {}", g.score));
    }
    fn take_ghost(&mut self, _: &std::path::Path) {}
    fn challenge(&self, g: &ghoulcloud::ghost::Ghost, _: &Track) -> Option<String> {
        Some(format!("round of {}", g.score))
    }
    fn accept(&mut self, text: &str) {
        self.engine.did(format!("accept {text}"));
    }
    fn list_skins(&mut self, _: &egui::Context) {}
    fn take_skins(&mut self, from: Vec<PathBuf>) {
        self.engine.did(format!("skins {}", from.len()));
    }
    fn pick_skin(&mut self) {
        self.engine.did("pick a skin");
    }
    fn drop_skin(&mut self, id: &str) {
        self.engine.did(format!("drop skin {id}"));
    }
    fn look_of(&mut self, id: &str, _: &egui::Context) -> Option<Arc<dress::Look>> {
        self.skins.looks.get(id).cloned()
    }
    fn take_rhythm(&mut self, _: &std::path::Path) {}
    fn save_charts(&mut self) {
        self.engine
            .did(format!("charts {}", self.rhythm.charts.len()));
    }
    /// A steady beat of two in a second instead of a file.
    fn listen_to(&mut self, t: &Track) {
        use ghoulcloud::rhythm::{Chart, Ear};
        let flux = (0..6000)
            .map(|i| if i % 50 == 1 { 9. } else { 0.1 })
            .collect();
        let ear = Ear {
            flux,
            ..Ear::default()
        };
        let (bpm, hits) = ear.chart();
        self.rhythm.ears.push((t.id.clone(), Arc::new(ear)));
        self.rhythm.charts.push(Chart {
            id: 7,
            track: t.id.clone(),
            title: t.title.clone(),
            bpm,
            hits,
            ..Chart::default()
        });
    }
    fn words_of(&self, _: &Track) -> Option<String> {
        Some("[00:01.00] first line\n[00:03.50][00:06.00] twice".into())
    }
    fn club_call(
        &mut self,
        body: serde_json::Value,
        then: impl FnOnce(&mut App, Result<serde_json::Value, String>) + Send + 'static,
    ) {
        let op = body["op"].as_str().unwrap_or_default().to_owned();
        self.engine.did(format!("club {body}"));
        // Answered at once from what the test has laid out.
        let answer = self.club.raw.get(&op).cloned();
        if let Some(a) = answer {
            then(self, Ok(serde_json::from_slice(&a).unwrap()));
        }
    }
    fn load_shelf(&mut self) {}
    fn save_shelf(&mut self) {
        self.engine.did("shelf");
    }
    fn pick_sticker(&mut self, _: &egui::Context) {
        self.engine.did("pick sticker");
    }
    fn paste_sticker(&mut self, _: &egui::Context) {}
    fn turn_cut(&mut self, _: &egui::Context) {}
    fn keep_sticker(&mut self, _: &egui::Context) {}
    fn sticker_file(&self, id: &str) -> Option<String> {
        Some(format!("png of {id}"))
    }
    fn want_sticker(&mut self, _: &str, _: &egui::Context) {}
    fn store_sticker(&mut self, _: &str) -> bool {
        true
    }
    fn follow_name(&mut self, _: &egui::Context) {}
    fn pick_mark(&mut self, icon: bool) {
        self.engine.did(format!("pick {icon}"));
    }
    fn make_shortcut(&mut self) {
        self.engine.did("shortcut");
    }
    fn import(&mut self) {
        self.engine.did("import");
    }
    fn import_paths(&mut self, _: Vec<PathBuf>) {}
    fn track_art(&mut self, ui: &mut egui::Ui, size: Vec2, p: Palette, index: usize, _: &Track) {
        artwork(ui, size, p, index);
    }
    fn save(&mut self) {
        self.rev += 1;
        self.dirty = false;
    }
    fn new() -> Self {
        Self::blank(
            State::default(),
            PathBuf::new(),
            Engine::default(),
            Discord,
            Party::default(),
        )
    }
}

include!("harness_tail.inc");

#[path = "motion_check.rs"]
mod motion_check;
pub fn check_motion(dir: Option<&std::path::Path>, part: Option<usize>) {
    motion_check::run(dir, part);
}
#[path = "use_check.rs"]
mod use_check;
pub fn check_use() {
    use_check::run();
}
