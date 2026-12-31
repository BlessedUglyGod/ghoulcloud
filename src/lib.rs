pub mod catalog;
pub mod club;
pub mod flow;
pub mod ghost;
pub mod hls;
pub mod mark;
pub mod oauth;
pub mod osu;
pub mod paint;
pub mod presence;
pub mod rhythm;
pub mod service;
pub mod skin;
pub mod together;
pub mod transfer;
pub mod update;

use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum Source {
    Local(PathBuf),
    SoundCloud(String),
    Demo,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub seconds: Option<u64>,
    #[serde(default)]
    pub cover_url: Option<String>,
    pub source: Source,
    #[serde(default)]
    pub facts: Facts,
}
/// How the glass of the window bends the light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Matter {
    Water,
    #[default]
    Glass,
    Diamond,
}
/// What SoundCloud tells about a track besides its name. Nothing for files from this PC.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    /// The profile of the author.
    pub author: Option<String>,
    /// A picture of how loud it is, from start to end.
    pub wave: Option<String>,
    pub genre: Option<String>,
    /// Beats a minute, roughly.
    pub bpm: Option<u32>,
    pub plays: Option<u64>,
    pub likes: Option<u64>,
    pub reposts: Option<u64>,
    pub comments: Option<u64>,
    /// Liked by the listener who asked.
    pub liked: bool,
}
impl Track {
    /// Stored when a file names no artist. The window shows it in the chosen language.
    pub const NO_ARTIST: &'static str = "Local file";
    pub fn local(path: PathBuf) -> Self {
        let title = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        Self {
            id: format!("local:{}", path.to_string_lossy()),
            title,
            artist: Self::NO_ARTIST.into(),
            seconds: None,
            cover_url: None,
            source: Source::Local(path),
            facts: Facts::default(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlist {
    pub name: String,
    pub tracks: Vec<String>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    Pink,
    Blue,
    Amber,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    English,
    Russian,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub tracks: Vec<Track>,
    pub liked: HashSet<String>,
    pub playlists: Vec<Playlist>,
    pub queue: Vec<String>,
    pub recent: Vec<String>,
    pub theme: Theme,
    pub lang: Language,
    pub volume: f32,
    pub repeat: bool,
    pub shuffle: bool,
    pub reduced_motion: bool,
    /// The listener's own menu order. Empty means the default one.
    #[serde(deserialize_with = "known_nav")]
    pub nav: Vec<Nav>,
    pub discord: presence::Prefs,
    /// The listener's own colors. The three ready glasses stay in `theme`, so older versions still read the file.
    pub paint: paint::Paint,
    /// The rhythm game.
    pub game: rhythm::Settings,
    /// Colors from the cover of the track that plays.
    pub adapt: paint::Adapt,
    /// The black desk instead of `theme`. None: never chosen, see `black`.
    pub black: Option<bool>,
    pub updates_off: bool,
    /// What the glass is made of.
    pub matter: Matter,
    /// What a press on an empty place leaves behind.
    pub mark: mark::Mark,
    /// The picture of the window and of the shortcut.
    pub icon: mark::Mark,
    /// The listener was told once that the name is theirs to choose.
    pub name_asked: bool,
    /// Comments of others stay on the page of the track and do not come up while it plays.
    pub comments_off: bool,
    /// May others in NullCloud see the listener in the list. None: not asked yet.
    pub visible: Option<bool>,
    /// Catalog tracks saved here, and the account that saved each. The account is a one-way label.
    pub owners: HashMap<String, String>,
    /// The first sign-in went through, so no invitation is asked for again.
    pub member: bool,
    /// Whose catalog tracks may be shown right now.
    #[serde(skip)]
    pub viewer: Option<String>,
    /// Catalog tracks on the way through the deck. In memory only, gone with the account.
    #[serde(skip)]
    pub cloud: HashMap<String, Track>,
}
/// Menu entries. Unknown names from a newer version are dropped on load.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Nav {
    Home,
    Feed,
    Favorites,
    Library,
    Together,
    Rhythm,
    Account,
    Settings,
}
impl Nav {
    pub const DEFAULT: [Nav; 8] = [
        Nav::Home,
        Nav::Feed,
        Nav::Favorites,
        Nav::Library,
        Nav::Together,
        Nav::Rhythm,
        Nav::Account,
        Nav::Settings,
    ];
}
fn known_nav<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Nav>, D::Error> {
    let raw = serde_json::Value::deserialize(d)?;
    Ok(raw
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| serde_json::from_value(v.clone()).ok())
        .collect())
}
impl Default for State {
    fn default() -> Self {
        Self {
            tracks: vec![],
            liked: HashSet::new(),
            playlists: vec![],
            queue: vec![],
            recent: vec![],
            theme: Theme::Pink,
            lang: Language::English,
            volume: 0.65,
            repeat: false,
            shuffle: false,
            reduced_motion: false,
            nav: vec![],
            discord: presence::Prefs::default(),
            paint: paint::Paint::default(),
            adapt: paint::Adapt::default(),
            game: rhythm::Settings::default(),
            black: None,
            updates_off: false,
            matter: Matter::default(),
            mark: mark::Mark::default(),
            icon: mark::Mark::default(),
            name_asked: false,
            comments_off: false,
            visible: None,
            owners: HashMap::new(),
            member: false,
            viewer: None,
            cloud: HashMap::new(),
        }
    }
}
impl State {
    /// Pink was the color nobody had to choose, so it gives way. Blue and amber were chosen.
    pub fn black(&self) -> bool {
        self.black.unwrap_or(self.theme == Theme::Pink)
    }
    /// Tracks another account saved stay out of sight until it signs in again.
    pub fn shown(&self, t: &Track) -> bool {
        self.owners
            .get(&t.id)
            .is_none_or(|o| Some(o) == self.viewer.as_ref())
    }
    pub fn find(&self, id: &str) -> Option<&Track> {
        self.saved(id).or_else(|| self.cloud.get(id))
    }
    /// Only what is kept in the library file.
    pub fn saved(&self, id: &str) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id && self.shown(t))
    }
    /// Remember catalog tracks while they are in use.
    pub fn meet(&mut self, tracks: &[Track]) {
        for t in tracks {
            if matches!(t.source, Source::SoundCloud(_)) {
                self.cloud.insert(t.id.clone(), t.clone());
            }
        }
    }
    /// Without an account nothing of the catalog stays in the queue or in the history.
    pub fn drop_cloud(&mut self) {
        self.cloud.clear();
        let keep: HashSet<&str> = self
            .tracks
            .iter()
            .filter(|t| matches!(t.source, Source::Local(_)))
            .map(|t| t.id.as_str())
            .collect();
        self.queue.retain(|id| keep.contains(id.as_str()));
        self.recent.retain(|id| keep.contains(id.as_str()));
    }
    /// This account is in. Catalog tracks saved before accounts were told apart become its own.
    pub fn enter(&mut self, account: &str) {
        for t in &self.tracks {
            if matches!(t.source, Source::SoundCloud(_)) {
                self.owners
                    .entry(t.id.clone())
                    .or_insert_with(|| account.to_owned());
            }
        }
        self.viewer = Some(account.to_owned());
        self.member = true;
    }
    pub fn saved_by_viewer(&self) -> usize {
        self.owners
            .values()
            .filter(|o| Some(*o) == self.viewer.as_ref())
            .count()
    }
    /// Signed out for good: what this account saved from the catalog goes with it.
    pub fn leave(&mut self) {
        let Some(account) = self.viewer.take() else {
            return;
        };
        let gone: Vec<String> = self
            .owners
            .iter()
            .filter(|(_, o)| **o == account)
            .map(|(id, _)| id.clone())
            .collect();
        for id in gone {
            self.remove(&id);
        }
    }
    pub fn insert(&mut self, t: Track) {
        if matches!(t.source, Source::Demo) {
            return;
        }
        if let (Source::SoundCloud(_), Some(v)) = (&t.source, &self.viewer) {
            // Saved by somebody else before: it changes hands, together with the heart.
            if self
                .owners
                .insert(t.id.clone(), v.clone())
                .is_some_and(|old| old != *v)
            {
                self.liked.remove(&t.id);
                for p in &mut self.playlists {
                    p.tracks.retain(|x| *x != t.id);
                }
            }
        }
        if let Some(existing) = self.tracks.iter_mut().find(|past| past.id == t.id) {
            *existing = t;
        } else {
            self.tracks.push(t)
        }
    }
    /// Bulk import without quadratic repeated scanning; preserve original order and playlist IDs.
    pub fn insert_many(&mut self, tracks: impl IntoIterator<Item = Track>) {
        let mut positions: HashMap<String, usize> = self
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id.clone(), i))
            .collect();
        for t in tracks {
            if matches!(t.source, Source::Demo) || t.id.is_empty() {
                continue;
            }
            if let Some(&i) = positions.get(&t.id) {
                self.tracks[i] = t;
            } else {
                positions.insert(t.id.clone(), self.tracks.len());
                self.tracks.push(t);
            }
        }
    }

    pub fn rename_playlist(&mut self, index: usize, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty()
            || self
                .playlists
                .iter()
                .enumerate()
                .any(|(i, p)| i != index && p.name.trim().to_lowercase() == name.to_lowercase())
        {
            return false;
        }
        if let Some(p) = self.playlists.get_mut(index) {
            p.name = name.to_owned();
            true
        } else {
            false
        }
    }

    /// Always all entries, each once, whatever the file says.
    pub fn menu(&self) -> Vec<Nav> {
        let mut out: Vec<Nav> = vec![];
        for n in self.nav.iter().chain(&Nav::DEFAULT) {
            if !out.contains(n) {
                out.push(*n);
            }
        }
        out
    }
    pub fn move_menu(&mut self, from: usize, to: usize) -> bool {
        let mut m = self.menu();
        if from >= m.len() || to >= m.len() || from == to {
            return false;
        }
        let item = m.remove(from);
        m.insert(to, item);
        self.nav = if m == Nav::DEFAULT { vec![] } else { m };
        true
    }

    pub fn move_queue(&mut self, from: usize, to: usize) -> bool {
        if from >= self.queue.len() || to >= self.queue.len() || from == to {
            return false;
        }
        let item = self.queue.remove(from);
        self.queue.insert(to, item);
        true
    }

    pub fn add_local(&mut self, path: PathBuf) {
        self.insert(Track::local(path))
    }
    pub fn toggle_like(&mut self, id: &str) -> bool {
        if self.saved(id).is_none() {
            return false;
        }
        if !self.liked.remove(id) {
            self.liked.insert(id.to_owned());
            true
        } else {
            false
        }
    }
    pub fn enqueue(&mut self, id: &str) {
        if self.playable(id).is_some() {
            self.queue.push(id.into())
        }
    }
    pub fn create_playlist(&mut self, name: &str) -> Option<usize> {
        let name = name.trim();
        if name.is_empty()
            || self
                .playlists
                .iter()
                .any(|p| p.name.trim().to_lowercase() == name.to_lowercase())
        {
            return None;
        }
        self.playlists.push(Playlist {
            name: name.to_owned(),
            tracks: vec![],
        });
        Some(self.playlists.len() - 1)
    }
    pub fn add_to_playlist(&mut self, index: usize, id: &str) -> bool {
        if self.saved(id).is_none() {
            return false;
        }
        let Some(p) = self.playlists.get_mut(index) else {
            return false;
        };
        if p.tracks.iter().any(|v| v == id) {
            return false;
        }
        p.tracks.push(id.into());
        true
    }
    pub fn remember(&mut self, id: &str) {
        if self.find(id).is_none() {
            return;
        }
        self.recent.retain(|x| x != id);
        self.recent.insert(0, id.into());
        self.recent.truncate(50)
    }
    pub fn remove(&mut self, id: &str) {
        self.tracks.retain(|x| x.id != id);
        self.queue.retain(|x| x != id);
        self.recent.retain(|x| x != id);
        self.liked.remove(id);
        self.owners.remove(id);
        for p in &mut self.playlists {
            p.tracks.retain(|x| x != id)
        }
    }
    pub fn filtered(&self, query: &str) -> Vec<Track> {
        let q = query.trim().to_lowercase();
        self.tracks
            .iter()
            .filter(|t| self.shown(t))
            .filter(|t| {
                q.is_empty()
                    || t.title.to_lowercase().contains(&q)
                    || t.artist.to_lowercase().contains(&q)
            })
            .cloned()
            .collect()
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let mut s: Self = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        s.sanitize();
        Ok(s)
    }
    pub fn sanitize(&mut self) {
        self.volume = if self.volume.is_finite() {
            self.volume.clamp(0.0, 1.0)
        } else {
            0.65
        };
        let mut seen = HashSet::new();
        self.tracks.retain(|t| {
            !matches!(t.source, Source::Demo) && !t.id.is_empty() && seen.insert(t.id.clone())
        });
        let ids: HashSet<_> = self.tracks.iter().map(|t| t.id.clone()).collect();
        let local: HashSet<_> = self
            .tracks
            .iter()
            .filter(|t| matches!(t.source, Source::Local(_)))
            .map(|t| t.id.clone())
            .collect();
        self.liked.retain(|id| ids.contains(id));
        self.owners.retain(|id, _| ids.contains(id));
        self.queue.retain(|id| local.contains(id));
        let mut recent = HashSet::new();
        self.recent
            .retain(|id| ids.contains(id) && recent.insert(id.clone()));
        self.recent.truncate(50);
        let mut names = HashSet::new();
        self.playlists
            .retain(|p| !p.name.trim().is_empty() && names.insert(p.name.trim().to_lowercase()));
        for playlist in &mut self.playlists {
            let mut unique = HashSet::new();
            playlist
                .tracks
                .retain(|id| ids.contains(id) && unique.insert(id.clone()));
        }
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        // What was heard or queued from the catalog is nobody's business after the session.
        let own: HashSet<&str> = self
            .tracks
            .iter()
            .filter(|t| matches!(t.source, Source::Local(_)))
            .map(|t| t.id.as_str())
            .collect();
        let mut out = self.clone();
        out.queue.retain(|id| own.contains(id.as_str()));
        out.recent.retain(|id| own.contains(id.as_str()));
        let bytes = serde_json::to_vec_pretty(&out).map_err(|e| e.to_string())?;
        let temp = path.with_extension("tmp");
        fs::write(&temp, bytes).map_err(|e| e.to_string())?;
        fs::rename(&temp, path).map_err(|e| e.to_string())
    }
}
pub fn format_time(seconds: u64) -> String {
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            (seconds / 60) % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn motion_preference_round_trips_on_a_legacy_library() {
        let old = r#"{"theme":"Blue","lang":"Russian","volume":0.73,"shuffle":true}"#;
        let mut state: State = serde_json::from_str(old).unwrap();
        assert!(!state.reduced_motion && !state.black() && State::default().black());
        state.reduced_motion = true;
        let bytes = serde_json::to_vec(&state).unwrap();
        let saved: State = serde_json::from_slice(&bytes).unwrap();
        assert!(saved.reduced_motion && saved.shuffle);
        assert_eq!(
            (saved.theme, saved.lang, saved.volume),
            (Theme::Blue, Language::Russian, 0.73)
        );
    }
    #[test]
    fn bulk_import_preserves_references_and_order() {
        let mut s = State::default();
        let a = Track::local("a.wav".into());
        s.insert(a.clone());
        s.enqueue(&a.id);
        let p = s.create_playlist("Old").unwrap();
        s.add_to_playlist(p, &a.id);
        let b = Track::local("b.wav".into());
        let mut updated = a.clone();
        updated.title = "Updated".into();
        s.insert_many([b.clone(), updated.clone(), b.clone()]);
        assert_eq!(s.tracks, vec![updated, b]);
        assert_eq!(s.playlists[p].tracks, vec![a.id.clone()]);
        assert_eq!(s.queue, vec![a.id]);
    }

    #[test]
    fn rename_conflict_and_move_queue() {
        let mut s = State::default();
        let a = s.create_playlist("First").unwrap();
        s.create_playlist("Second").unwrap();
        assert!(!s.rename_playlist(a, "second"));
        assert!(s.rename_playlist(a, " Night "));
        assert_eq!(s.playlists[a].name, "Night");
        assert!(!s.rename_playlist(5, "No"));
        for path in ["a.wav", "b.wav", "c.wav"] {
            let t = Track::local(path.into());
            let id = t.id.clone();
            s.insert(t);
            s.enqueue(&id);
        }
        let last = s.queue[2].clone();
        assert!(s.move_queue(2, 0));
        assert!(!s.move_queue(2, 7));
        assert_eq!(s.queue[0], last);
    }

    #[test]
    fn accounts_do_not_see_each_other() {
        let link = |n: u32| Track {
            id: format!("sc:{n}"),
            title: format!("link {n}"),
            artist: "x".into(),
            seconds: None,
            cover_url: None,
            facts: Facts::default(),
            source: Source::SoundCloud(format!("https://soundcloud.com/a/{n}")),
        };
        let mut s = State::default();
        s.add_local("mine.wav".into());
        let mine = s.tracks[0].id.clone();
        s.insert(link(0)); // from 0.5.0, nobody's yet
        s.toggle_like("sc:0");
        s.enter("ann");
        s.insert(link(1));
        s.toggle_like("sc:1");
        let list = s.create_playlist("Both").unwrap();
        s.add_to_playlist(list, &mine);
        s.add_to_playlist(list, "sc:1");
        assert_eq!(s.saved_by_viewer(), 2);
        // The sign-in expired and somebody else came.
        s.enter("bob");
        assert_eq!(s.saved_by_viewer(), 0);
        assert!(s.find("sc:0").is_none() && s.find("sc:1").is_none());
        assert_eq!(s.filtered("").len(), 1, "files on this PC are common");
        s.insert(link(1));
        assert!(
            !s.liked.contains("sc:1"),
            "bob does not inherit ann's heart"
        );
        // Restart: hidden until an account is in.
        let text = serde_json::to_string(&s).unwrap();
        let mut s: State = serde_json::from_str(&text).unwrap();
        s.sanitize();
        assert_eq!(s.filtered("").len(), 1);
        s.enter("ann");
        assert!(s.find("sc:0").is_some() && s.find("sc:1").is_none());
        s.leave();
        assert!(s.viewer.is_none() && !text.contains("\"viewer\""));
        assert!(!s.tracks.iter().any(|t| t.id == "sc:0"));
        assert!(s.find(&mine).is_some() && s.member);
        s.enter("bob");
        assert!(s.find("sc:1").is_some(), "bob's own stays");
    }

    #[test]
    fn duplicate_import() {
        let mut s = State::default();
        s.add_local("song.wav".into());
        s.add_local("song.wav".into());
        assert_eq!(s.tracks.len(), 1)
    }
    #[test]
    fn library_likes_queue_remove() {
        let mut s = State::default();
        s.add_local("a.mp3".into());
        let id = s.tracks[0].id.clone();
        assert!(s.toggle_like(&id));
        s.enqueue(&id);
        let p = s.create_playlist("Favorites").unwrap();
        assert!(s.add_to_playlist(p, &id));
        assert!(!s.add_to_playlist(p, &id));
        s.remember(&id);
        s.remove(&id);
        assert!(
            s.queue.is_empty()
                && s.recent.is_empty()
                && s.liked.is_empty()
                && s.playlists[0].tracks.is_empty()
        )
    }
    #[test]
    fn search_and_persistence() {
        let mut s = State::default();
        s.add_local("Crimson.wav".into());
        assert_eq!(s.filtered("crIM").len(), 1);
        s.theme = Theme::Blue;
        s.volume = 0.3;
        let restored: State = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(restored.theme, Theme::Blue);
        assert_eq!(restored.volume, 0.3);
        assert_eq!(restored.tracks, s.tracks)
    }
    #[test]
    fn names_and_format() {
        let mut s = State::default();
        assert!(s.create_playlist(" ").is_none());
        assert!(s.create_playlist("Night").is_some());
        assert!(s.create_playlist("night").is_none());
        assert_eq!(format_time(123), "2:03")
    }
    #[test]
    fn disk_roundtrip_and_replace() {
        let path = std::env::temp_dir().join(format!(
            "ghoulcloud-test-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut state = State::default();
        state.add_local("night.wav".into());
        state.save(&path).unwrap();
        let id = state.tracks[0].id.clone();
        state.toggle_like(&id);
        state.save(&path).unwrap();
        let reloaded = State::load(&path).unwrap();
        assert!(reloaded.liked.contains(&id));
        assert_eq!(reloaded.tracks, state.tracks);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn catalog_tracks_queue_for_this_session_only() {
        let path =
            std::env::temp_dir().join(format!("ghoulcloud-cloud-{}.json", std::process::id()));
        let mut s = State::default();
        s.add_local("mine.wav".into());
        let t=catalog::provider_track(serde_json::from_str(r#"{"id":17,"title":"link fixture","permalink_url":"https://soundcloud.com/example/fixture"}"#).unwrap()).unwrap();
        s.enqueue(&t.id);
        assert!(s.queue.is_empty(), "unknown until it was shown");
        s.meet(&[t.clone()]);
        s.enqueue(&t.id);
        s.enqueue(&s.tracks[0].id.clone());
        s.remember(&t.id);
        assert_eq!((s.queue.len(), s.recent.len()), (2, 1));
        assert!(!s.toggle_like(&t.id), "a heart needs a saved track");
        s.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(!text.contains("sc:17") && !text.contains("link fixture"));
        s.drop_cloud();
        assert_eq!((s.queue.len(), s.recent.len()), (1, 0));
        assert!(s.find(&t.id).is_none());
    }
    #[test]
    fn sanitize_legacy_state() {
        let mut s = State::default();
        s.add_local("a.wav".into());
        let id = s.tracks[0].id.clone();
        s.tracks.push(s.tracks[0].clone());
        s.queue.extend(["unknown".into(), id.clone()]);
        s.liked.insert("bogus".into());
        s.recent.extend([id.clone(), id.clone(), "bad".into()]);
        s.playlists.push(Playlist {
            name: "Test".into(),
            tracks: vec![id.clone(), id.clone(), "bad".into()],
        });
        s.volume = 9.;
        s.sanitize();
        assert_eq!(s.tracks.len(), 1);
        assert_eq!(s.queue, vec![id.clone()]);
        assert!(s.liked.is_empty());
        assert_eq!(s.recent, vec![id.clone()]);
        assert_eq!(s.playlists[0].tracks, vec![id]);
        assert_eq!(s.volume, 1.)
    }
    #[test]
    fn menu_order_survives_restart_and_bad_files() {
        let mut s = State::default();
        assert_eq!(s.menu(), Nav::DEFAULT);
        assert!(s.move_menu(7, 0));
        assert!(!s.move_menu(0, 9));
        let saved = serde_json::to_string(&s).unwrap();
        let mut back: State = serde_json::from_str(&saved).unwrap();
        assert_eq!(back.menu()[0], Nav::Settings);
        assert_eq!(back.menu().len(), 8);
        assert!(back.move_menu(0, 7));
        assert!(back.nav.is_empty(), "the default order is not stored");
        let odd: State =
            serde_json::from_str(r#"{"nav":["library","podcasts","library",7]}"#).unwrap();
        assert_eq!(odd.menu()[..2], [Nav::Library, Nav::Home]);
        assert_eq!(odd.menu().len(), 8);
        // An order from before the feed existed: it comes last, the order stays.
        let six = r#"{"nav":["library","home","favorites","together","account","settings"]}"#;
        let old: State = serde_json::from_str(six).unwrap();
        assert_eq!((old.menu()[0], old.menu()[6]), (Nav::Library, Nav::Feed));
    }
    #[test]
    fn library_from_042_loads_unchanged() {
        let old = r#"{"tracks":[{"id":"local:a.wav","title":"a","artist":"b","seconds":3,"source":{"kind":"Local","value":"a.wav"}}],"liked":["local:a.wav"],"playlists":[],"queue":[],"recent":[],"theme":"Blue","lang":"English","volume":1.0,"repeat":false,"shuffle":false,"reduced_motion":false}"#;
        let mut s: State = serde_json::from_str(old).unwrap();
        s.sanitize();
        assert_eq!(
            (s.tracks.len(), s.liked.len(), s.theme),
            (1, 1, Theme::Blue)
        );
        assert!(
            !s.discord.enabled,
            "Discord stays off until it is turned on"
        );
    }
    #[test]
    fn unknown_favorite_and_unicode_name() {
        let mut s = State::default();
        assert!(!s.toggle_like("missing"));
        assert!(s.liked.is_empty());
        assert!(s.create_playlist("Ночь").is_some());
        assert!(s.create_playlist("НОЧЬ").is_none());
        assert_eq!(format_time(3661), "1:01:01");
    }
    #[test]
    fn unknown_cannot_enqueue() {
        let mut s = State::default();
        s.enqueue("bogus");
        assert!(s.queue.is_empty())
    }
}
