//! Ghosts on the disk, and on their way to a friend and back.
use super::*;
use ghoulcloud::club;
use ghoulcloud::ghost::{Challenge, Ghost, Refused};
use ghoulcloud::rhythm::Maker;
use std::path::Path;

fn name_of(g: &Ghost) -> String {
    let who = if g.by.is_empty() {
        "me".to_owned()
    } else {
        ghoulcloud::oauth::pkce_challenge(&g.by)[..12].to_owned()
    };
    format!("{}-{}-{who}.json", g.chart, g.level as u8)
}
fn put(path: &Path, text: &[u8]) -> std::io::Result<()> {
    let temp = path.with_extension("tmp");
    std::fs::create_dir_all(path.parent().unwrap_or(path))?;
    std::fs::write(&temp, text)?;
    std::fs::rename(&temp, path)
}
impl App {
    fn ghosts_dir(&self) -> PathBuf {
        self.path.with_file_name("ghosts")
    }
    // shortcut: all are kept in memory, a few KB each; read them by rhythm when somebody has thousands.
    pub(super) fn load_ghosts(&mut self) {
        let files = std::fs::read_dir(self.ghosts_dir())
            .into_iter()
            .flatten()
            .flatten();
        let files = files.filter(|f| f.path().extension().is_some_and(|e| e == "json"));
        let texts = files.filter_map(|f| std::fs::read_to_string(f.path()).ok());
        self.rhythm.ghosts = texts
            .filter_map(|t| serde_json::from_str(&t).ok())
            .collect();
    }
    pub(super) fn keep_ghost(&mut self, g: Ghost) {
        let text = serde_json::to_vec(&g).unwrap_or_default();
        if put(&self.ghosts_dir().join(name_of(&g)), &text).is_err() {
            self.say("The ghost was not saved.", "Призрак не сохранился.");
        }
        let same = |x: &Ghost| x.chart == g.chart && x.level == g.level && x.by == g.by;
        self.rhythm.ghosts.retain(|x| !same(x));
        self.rhythm.ghosts.push(g);
    }
    /// The rhythm is deleted, nobody can play against these any more.
    pub(super) fn drop_ghosts(&mut self, chart: u64) {
        let dir = self.ghosts_dir();
        for g in self.rhythm.ghosts.iter().filter(|g| g.chart == chart) {
            let _ = std::fs::remove_file(dir.join(name_of(g)));
        }
        self.rhythm.ghosts.retain(|g| g.chart != chart);
    }
    /// The rhythm and the listener's own round on it, as a friend gets them.
    pub(super) fn challenge(&self, g: &Ghost, t: &Track) -> Option<String> {
        let mut chart = self.rhythm.charts.iter().find(|c| c.id == g.chart)?.clone();
        // Where the file lies on this PC and what was scored on it is nobody's business.
        chart.track.clear();
        (chart.best, chart.best_more) = Default::default();
        chart.played = 0;
        // A map of OSU is only named: the friend has it from its author as well.
        if let Some(o) = &mut chart.osu {
            o.places.clear();
            chart.hits.clear();
        }
        let mut ghost = g.clone();
        let me = self.account_data.as_ref().map(|d| d.username.clone());
        ghost.by = me.unwrap_or_else(|| "NullCloud".into());
        let sent = Challenge {
            chart,
            seconds: t.seconds.unwrap_or_default(),
            ghost,
        };
        serde_json::to_string(&sent).ok()
    }
    /// The same as a file in the clipboard: Ctrl+V sends it in any chat.
    pub(super) fn send_ghost(&mut self, g: &Ghost, t: &Track) {
        let Some(sent) = self.challenge(g, t) else {
            return;
        };
        let plain = |c: char| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                ' '
            }
        };
        let name: String = t.title.chars().take(50).map(plain).collect();
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        let name = if name.is_empty() { "NullCloud" } else { &name };
        let path = self.ghosts_dir().join("send").join(format!("{name}.ghost"));
        let done = put(&path, sent.as_bytes()).is_ok()
            // The clipboard of a checking window is that of the person at the PC.
            && (cfg!(feature = "puppet") || arboard::Clipboard::new()
                .and_then(|mut c| c.set().file_list(&[&path]))
                .is_ok());
        if done {
            self.say(
                "Copied. Press Ctrl+V in a chat with your friend.",
                "Скопировано. Нажми Ctrl+V в чате с другом.",
            );
        } else {
            self.say("The file could not be copied.", "Файл не скопировался.");
        }
    }
    pub(super) fn take_ghost(&mut self, path: &Path) {
        let small = path.metadata().is_ok_and(|m| m.len() < 4_000_000);
        let text = small.then(|| std::fs::read_to_string(path).ok()).flatten();
        self.accept(&text.unwrap_or_default());
    }
    pub(super) fn accept(&mut self, text: &str) {
        self.list_maps();
        let c = match Challenge::read(text, |n| self.map_by_number(n)) {
            Ok(c) => c,
            Err(Refused::Osu(_)) if !self.atlas.ready => {
                self.say(
                    "Looking through your OSU maps. Try again in a few seconds.",
                    "Смотрю твои карты OSU. Попробуй ещё раз через пару секунд.",
                );
                return;
            }
            Err(Refused::Osu(set)) => {
                self.open_map_page(set);
                self.say(
                    "This is played on a map of OSU. Download it on the page and drop it here.",
                    "Это вызов на карте из OSU. Скачай её на открытой странице и перетащи сюда.",
                );
                return;
            }
            Err(Refused::Nonsense) => {
                self.say(
                    "This is not a ghost for NullCloud.",
                    "Это не призрак для NullCloud.",
                );
                return;
            }
        };
        self.load_charts();
        let (mut chart, ghost) = (c.chart, c.ghost);
        let track = match chart.of.as_deref() {
            Some(t) => t.clone(),
            None => {
                let want = club::Map {
                    title: chart.title.clone(),
                    artist: chart.artist.clone(),
                    seconds: c.seconds,
                    ..Default::default()
                };
                let Some(t) = club::own_file(&self.state.tracks, &want) else {
                    let text = tr(
                        self.state.lang,
                        "First add your own file with this track:",
                        "Сначала добавь свой файл с этим треком:",
                    );
                    self.status = format!("{text} {} – {}", chart.artist, chart.title);
                    return;
                };
                t.clone()
            }
        };
        if !self
            .rhythm
            .charts
            .iter()
            .any(|x| x.id == chart.id && !x.hits.is_empty())
        {
            chart.track = track.id.clone();
            if chart.maker == Maker::Auto {
                // Found on the friend's PC: here it is a rhythm like any other and stays as it is.
                chart.maker = Maker::Own;
            }
            if chart.by.is_empty() {
                chart.by = ghost.by.clone();
            }
            self.rhythm.charts.retain(|x| x.id != chart.id);
            self.rhythm.charts.push(chart);
            self.save_charts();
        }
        let id = ghost.chart;
        self.state.game.level = ghost.level;
        self.state.game.ghost = true;
        self.save();
        self.rhythm.rival = ghost.by.clone();
        let text = tr(
            self.state.lang,
            "You are challenged by",
            "Тебе бросили вызов:",
        );
        self.status = format!("{text} {}, {}", ghost.by, ghost.score);
        self.keep_ghost(ghost);
        self.round_for(&track);
        self.rhythm_pick(id);
    }
}
