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
const TITLE: &str = "NullCloud";
/// The app's name before 0.15.0. A window of that version may still be open.
const OLD_TITLE: &str = "GhoulCloud";

#[path = "desktop/account.rs"]
mod account;
#[path = "desktop/atlas.rs"]
mod atlas;
#[path = "desktop/club_page.rs"]
mod club_page;
#[path = "desktop/controls.rs"]
mod controls;
#[path = "desktop/desk.rs"]
mod desk;
#[path = "desktop/discord.rs"]
mod discord;
#[path = "desktop/dress.rs"]
mod dress;
#[path = "desktop/fingers.rs"]
mod fingers;
#[path = "desktop/game.rs"]
mod game;
#[path = "desktop/ghosts.rs"]
mod ghosts;
#[path = "desktop/glass.rs"]
mod glass;
#[path = "desktop/hear.rs"]
mod hear;
#[path = "desktop/icons.rs"]
mod icons;
#[path = "desktop/invite_link.rs"]
mod invite_link;
#[path = "desktop/invites.rs"]
mod invites;
#[path = "desktop/lens.rs"]
mod lens;
#[path = "desktop/letters.rs"]
mod letters;
#[path = "desktop/live.rs"]
mod live;
#[path = "desktop/local_library.rs"]
mod local_library;
#[path = "desktop/maps.rs"]
mod maps;
#[path = "desktop/mark.rs"]
mod mark;
#[path = "desktop/media.rs"]
mod media;
#[path = "desktop/motion.rs"]
mod motion;
#[path = "desktop/movers.rs"]
mod movers;
#[path = "desktop/pages.rs"]
mod pages;
#[path = "desktop/party.rs"]
mod party;
#[path = "desktop/player.rs"]
mod player;
#[path = "desktop/profile_page.rs"]
mod profile_page;
#[cfg(feature = "puppet")]
#[path = "desktop/puppet.rs"]
mod puppet;
#[path = "desktop/resume.rs"]
mod resume;
#[path = "desktop/settings.rs"]
mod settings;
#[path = "desktop/shell.rs"]
mod shell;
#[path = "desktop/single_instance.rs"]
mod single_instance;
#[path = "desktop/skins.rs"]
mod skins;
#[path = "desktop/social.rs"]
mod social;
#[path = "desktop/station_page.rs"]
mod station_page;
#[path = "desktop/stick.rs"]
mod stick;
#[path = "desktop/tape.rs"]
mod tape;
#[path = "desktop/theme.rs"]
mod theme;
#[path = "desktop/together_page.rs"]
mod together_page;
#[path = "desktop/track_rows.rs"]
mod track_rows;
#[path = "desktop/transfer_page.rs"]
mod transfer_page;
#[path = "desktop/transport.rs"]
mod transport;
#[path = "desktop/updater.rs"]
mod updater;
use discord::{Discord, Link};
use glass::*;
use icons::*;
use letters::readable;
use party::{Me, Party};
pub use player::{self_test, stream_test};
use player::{Deck, Engine, Note};
use theme::*;
use updater::{places, UPDATES};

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
        link: match &t.source {
            Source::SoundCloud(link) => Some(link.clone()),
            _ => None,
        },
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
    fn new(cc: &eframe::CreationContext<'_>, before: Option<Resume>, code: Option<String>) -> Self {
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
        if let Some(gl) = &cc.gl {
            if !cfg!(feature = "puppet") || std::env::var_os("GHOULCLOUD_PUPPET_PLAIN").is_none() {
                lens::start(gl);
            }
        }
        #[cfg(feature = "puppet")]
        puppet::listen(cc.egui_ctx.clone());
        let ctx = cc.egui_ctx.clone();
        let (joins, joined) = mpsc::channel::<String>();
        if let Some(code) = code {
            let _ = joins.send(code);
        }
        let (tx, wake) = (joins.clone(), cc.egui_ctx.clone());
        invite_link::listen(move |code| {
            let _ = tx.send(code);
            single_instance::show_running(&[]);
            wake.request_repaint();
        });
        let discord = Discord::new(
            state.discord.clone(),
            state.lang == Language::Russian,
            move || ctx.request_repaint(),
            {
                let (tx, ctx) = (joins.clone(), cc.egui_ctx.clone());
                move |code| {
                    let _ = tx.send(code);
                    // The person pressed Join in Discord and expects the app in front of them.
                    single_instance::show_running(&[]);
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
        app.window = window(cc).unwrap_or_default();
        if app.window != 0 {
            single_instance::sign_window(app.window);
        }
        if let Some(r) = before {
            app.go_on_from(&r);
            if let Some(t) = r.track.clone() {
                let at = Duration::from_millis(r.at_ms);
                app.engine.hand().load(t, at, r.playing);
            }
            resume::settle(app.window, &r);
        }
        app.watch_updates(cc.egui_ctx.clone(), app.window);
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
pub fn run(resumed: bool, code: Option<String>) -> eframe::Result<()> {
    let before = if resumed { resume::receive() } else { None };
    let mut instance = single_instance::InstanceGuard::try_acquire();
    // The version before is on its way out.
    for _ in 0..200 {
        if instance.is_some() || before.is_none() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
        instance = single_instance::InstanceGuard::try_acquire();
    }
    let Some(_instance) = instance else {
        if let Some(code) = &code {
            invite_link::hand_over(code);
        }
        single_instance::show_running(&[TITLE, OLD_TITLE]);
        return Ok(());
    };
    let quiet = before.as_ref().is_some_and(|r| !r.front);
    let large = before.as_ref().is_some_and(|r| r.show == resume::MAXIMIZED);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280., 780.])
            .with_min_inner_size([940., 600.])
            .with_title(TITLE)
            .with_active(!quiet)
            .with_maximized(large)
            // An empty one keeps eframe from putting its own over ours, see follow_icon.
            .with_icon(egui::IconData::default()),
        // On a desktop nobody sees, a swap would wait for the screen.
        vsync: !cfg!(feature = "puppet"),
        ..Default::default()
    };
    eframe::run_native(
        "NullCloud",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc, before, code)))),
    )
}
