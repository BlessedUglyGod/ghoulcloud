use eframe::egui::{
    self, Align, Color32 as C, Frame, Layout, Pos2, Rect, RichText as R, Sense, Stroke, Vec2,
};
use ghoulcloud::{flow::Flow, format_time, Language, Source, State, Theme, Track};
use lofty::{
    file::{AudioFile, TaggedFileExt},
    tag::Accessor,
};
use std::collections::{HashMap, HashSet};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
#[path = "api.rs"]
mod api;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const TITLE: &str = "GhoulCloud";

#[path = "desktop/account.rs"]
mod account;
#[path = "desktop/controls.rs"]
mod controls;
#[path = "desktop/desk.rs"]
mod desk;
#[path = "desktop/discord.rs"]
mod discord;
#[path = "desktop/glass.rs"]
mod glass;
#[path = "desktop/icons.rs"]
mod icons;
#[path = "desktop/invite_link.rs"]
mod invite_link;
#[path = "desktop/invites.rs"]
mod invites;
#[path = "desktop/live.rs"]
mod live;
#[path = "desktop/local_library.rs"]
mod local_library;
#[path = "desktop/media.rs"]
mod media;
#[path = "desktop/motion.rs"]
mod motion;
#[path = "desktop/pages.rs"]
mod pages;
#[path = "desktop/party.rs"]
mod party;
#[path = "desktop/player.rs"]
mod player;
#[path = "desktop/settings.rs"]
mod settings;
#[path = "desktop/shell.rs"]
mod shell;
#[path = "desktop/single_instance.rs"]
mod single_instance;
#[path = "desktop/tape.rs"]
mod tape;
#[path = "desktop/theme.rs"]
mod theme;
#[path = "desktop/together_page.rs"]
mod together_page;
#[path = "desktop/track_rows.rs"]
mod track_rows;
#[path = "desktop/transport.rs"]
mod transport;
#[path = "desktop/updater.rs"]
mod updater;
use discord::{Discord, Link};
use glass::*;
use icons::*;
use party::{Me, Party};
pub use player::{self_test, stream_test};
use player::{Deck, Engine, Note};
use theme::*;
use updater::UPDATES;

include!("desktop/model.rs");

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
/// The deck in Discord's terms. Anything that is not audible right now is None.
fn playing(d: &Deck) -> Option<ghoulcloud::presence::Playing> {
    let t = d.track.as_ref().filter(|_| d.playing)?;
    Some(ghoulcloud::presence::Playing {
        title: t.title.clone(),
        artist: if t.artist == Track::NO_ARTIST {
            String::new()
        } else {
            t.artist.clone()
        },
        cover_url: t.cover_url.clone(),
        started_ms: unix_ms().saturating_sub(d.position().as_millis() as u64),
        length_ms: d.length.map(|n| n.as_millis() as u64),
    })
}
fn window(cc: &eframe::CreationContext<'_>) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
        _ => None,
    }
}
impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let base = api::local_app_data().unwrap_or_else(|| PathBuf::from("."));
        let mut path = base.join("GhoulCloud").join("library.json");
        let (state, status) = if path.exists() {
            match State::load(&path) {
                Ok(s) => (s, String::new()),
                Err(e) => {
                    path = base.join("GhoulCloud").join("library-recovery.json");
                    let recovered = if path.exists() {
                        match State::load(&path) {
                            Ok(s) => s,
                            Err(_) => {
                                path = base
                                    .join("GhoulCloud")
                                    .join(format!("library-recovery-{}.json", unix_ms() / 1000));
                                State::default()
                            }
                        }
                    } else {
                        State::default()
                    };
                    (recovered,format!("Library could not be loaded: {e}. Original preserved; recovery library selected."))
                }
            }
        } else {
            let mut fresh = State::default();
            if api::windows_speaks_russian() {
                fresh.lang = Language::Russian;
            }
            (fresh, String::new())
        };
        fonts(&cc.egui_ctx);
        let ctx = cc.egui_ctx.clone();
        let (joins, joined) = mpsc::channel::<String>();
        let discord = Discord::new(
            state.discord.clone(),
            state.lang == Language::Russian,
            move || ctx.request_repaint(),
            {
                let (tx, ctx) = (joins.clone(), cc.egui_ctx.clone());
                move |code| {
                    let _ = tx.send(code);
                    // The person pressed Join in Discord and expects the app in front of them.
                    single_instance::show_running(TITLE);
                    ctx.request_repaint();
                }
            },
        );
        let teller = discord.teller();
        let ctx = cc.egui_ctx.clone();
        let keys = Arc::new(std::sync::OnceLock::<media::Keys>::new());
        let shown = keys.clone();
        let engine = Engine::new(
            state.volume,
            move || ctx.request_repaint(),
            move |deck| {
                teller.tell(playing(deck));
                if let Some(keys) = shown.get() {
                    keys.show(deck);
                }
            },
        );
        // Without them everything else still works, so a refusal by Windows is not an error.
        if let Some(k) = window(cc).and_then(|w| media::Keys::new(w, engine.remote()).ok()) {
            let _ = keys.set(k);
        }
        let ctx = cc.egui_ctx.clone();
        let party = Party::new(engine.hand(), discord.teller(), move || {
            ctx.request_repaint()
        });
        let mut app = Self::blank(state, path, engine, discord, party);
        let tx = app.sender.clone();
        thread::spawn(move || {
            for code in joined {
                let _ = tx.send(Event::JoinRoom(code));
            }
        });
        invite_link::register(app.state.discord.enabled);
        app.status = status;
        app.watch_updates(cc.egui_ctx.clone());
        if app.server.is_some() {
            app.restore_account();
        } else if api::saved_key_path().is_some_and(|p| p.is_file()) {
            app.connect_saved();
        }
        app
    }
    fn save(&mut self) {
        self.dirty = true;
        self.rev += 1;
        if let Err(e) = self.state.save(&self.path) {
            self.status = format!(
                "{}: {e}",
                tr(
                    self.state.lang,
                    "Changes were not saved",
                    "Изменения не сохранились"
                )
            )
        } else {
            self.dirty = false
        }
    }
}
pub fn run() -> eframe::Result<()> {
    let Some(instance) = single_instance::InstanceGuard::try_acquire() else {
        single_instance::show_running(TITLE);
        return Ok(());
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280., 780.])
            .with_min_inner_size([940., 600.])
            .with_title(TITLE)
            .with_icon(native_icon()),
        ..Default::default()
    };
    let result = eframe::run_native(
        "GhoulCloud",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    );
    drop(instance);
    updater::go_on();
    result
}
