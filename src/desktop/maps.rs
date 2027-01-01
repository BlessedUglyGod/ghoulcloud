//! Maps of OSU on this PC: the list of them, the ones for a track, and archives dropped on the window.
use super::*;
use atlas::{Found, Row};
use ghoulcloud::osu::{Beat, Head};
use ghoulcloud::rhythm::{Chart, Ear};
use ghoulcloud::skin::Zip;
use std::path::Path;

/// More than any map has.
const HEAVY: u64 = 20 << 20;

fn text_of(path: &Path) -> Option<String> {
    let small = path.metadata().ok()?.len() < HEAVY;
    let bytes = small.then(|| std::fs::read(path).ok())??;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}
/// The names stand at the start, the circles are not needed for the list.
fn names_of(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut start = vec![];
    let file = std::fs::File::open(path).ok()?;
    file.take(6000).read_to_end(&mut start).ok()?;
    Some(String::from_utf8_lossy(&start).into_owned())
}
fn maps_in(dir: &Path) -> Vec<PathBuf> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let files = files.map(|f| f.path());
    files
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("osu")))
        .collect()
}
/// Folders with maps: those of OSU, and those taken from archives.
fn songs(own: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = skins::homes().iter().map(|h| h.join("Songs")).collect();
    all.push(own.to_owned());
    all
}
/// Only what is new is read, the rest is remembered from the last time.
fn scan(own: &Path, memory: &Path) -> Vec<Row> {
    let old: Vec<Row> = std::fs::read(memory)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let count = old.len();
    let mut old: HashMap<PathBuf, Row> = old.into_iter().map(|r| (r.path.clone(), r)).collect();
    let (mut rows, mut fresh) = (vec![], false);
    for dir in songs(own) {
        for set in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            for path in maps_in(&set.path()) {
                if let Some(r) = old.remove(&path) {
                    rows.push(r);
                    continue;
                }
                fresh = true;
                let head = names_of(&path).and_then(|t| Head::read(&t));
                // Those of the other games are remembered as well, not to be read again.
                rows.push(Row { path, head });
            }
        }
    }
    if fresh || rows.len() != count {
        let temp = memory.with_extension("tmp");
        let done = serde_json::to_vec(&rows).map_err(|_| ());
        let done = done.and_then(|b| std::fs::write(&temp, b).map_err(|_| ()));
        if done.is_ok() {
            let _ = std::fs::rename(&temp, memory);
        }
    }
    rows.retain(|r| r.head.is_some());
    rows
}
fn unpack(archive: &Path, own: &Path) -> Option<Head> {
    let file = std::io::BufReader::new(std::fs::File::open(archive).ok()?);
    let mut zip = Zip::open(file)?;
    let mut last = None;
    for i in 0..zip.names.len() {
        if !zip.names[i].to_lowercase().ends_with(".osu") {
            continue;
        }
        let Some(bytes) = zip.read(i) else { continue };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let Some(b) = Beat::read(&text) else { continue };
        // The name comes from us, not from the archive. The music and the pictures stay in it.
        let id = &ghoulcloud::oauth::pkce_challenge(&text)[..16];
        let dir = own.join(if b.head.set > 0 {
            b.head.set.to_string()
        } else {
            id.to_owned()
        });
        std::fs::create_dir_all(&dir).ok()?;
        std::fs::write(dir.join(format!("{id}.osu")), text).ok()?;
        last = Some(b.head);
    }
    last
}
impl App {
    fn own_maps(&self) -> PathBuf {
        self.path.with_file_name("osu")
    }
    pub(super) fn list_maps(&mut self) {
        if std::mem::replace(&mut self.atlas.asked, true) {
            return;
        }
        let (own, tx) = (self.own_maps(), self.sender.clone());
        let memory = self.path.with_file_name("osu-maps.json");
        thread::spawn(move || {
            let rows = scan(&own, &memory);
            let _ = tx.send(Event::Then(Box::new(move |app: &mut App| {
                app.atlas.rows = Arc::new(rows);
                app.atlas.ready = true;
                app.atlas.found = None;
                app.atlas.family = None;
            })));
        });
    }
    /// The maps for this track, the easiest first.
    pub(super) fn maps_for(&mut self, t: &Track) {
        let busy = self.atlas.looking.as_ref() == Some(&t.id);
        let done = self.atlas.found.as_ref().is_some_and(|f| f.track == t.id);
        if !self.atlas.ready || busy || done {
            return;
        }
        self.atlas.looking = Some(t.id.clone());
        let (rows, t, tx) = (self.atlas.rows.clone(), t.clone(), self.sender.clone());
        thread::spawn(move || {
            let mine = rows
                .iter()
                .filter(|r| r.head.as_ref().is_some_and(|h| h.fits(&t.title, &t.artist)));
            let beats = mine
                .take(200)
                .filter_map(|r| Beat::read(&text_of(&r.path)?));
            let end = t
                .seconds
                .map_or(u32::MAX, |s| (s as u32).saturating_mul(1000) + 4000);
            let beats = beats.filter(|b| b.end <= end && !b.other_speed(t.facts.bpm));
            let mut beats: Vec<Found> = beats.map(Found::of).collect();
            beats.sort_by(|a, b| a.stars.total_cmp(&b.stars));
            let _ = tx.send(Event::Then(Box::new(move |app: &mut App| {
                app.atlas.looking = None;
                app.atlas.found = Some(atlas::ForTrack { track: t.id, beats });
            })));
        });
    }
    /// All levels of the map this rhythm was made from, the easiest first.
    pub(super) fn family_for(&mut self, c: &Chart) {
        let Some(o) = c.osu.as_ref().filter(|_| self.atlas.ready) else {
            return;
        };
        if self.atlas.family.as_ref().is_some_and(|f| f.0 == c.id) {
            return;
        }
        // Another level of the same map: the list stays.
        if let Some(f) = self.atlas.family.as_mut() {
            if f.1.iter().any(|x| o.map > 0 && x.beat.head.map == o.map) {
                f.0 = c.id;
                return;
            }
        }
        self.atlas.family = Some((c.id, vec![]));
        let (rows, c, tx) = (self.atlas.rows.clone(), c.clone(), self.sender.clone());
        thread::spawn(move || {
            let mine = rows
                .iter()
                .filter(|r| r.head.as_ref().is_some_and(|h| atlas::of_set(&c, h)));
            let beats = mine.filter_map(|r| Beat::read(&text_of(&r.path)?));
            let mut beats: Vec<Found> = beats.map(Found::of).collect();
            beats.sort_by(|a, b| a.stars.total_cmp(&b.stars));
            let _ = tx.send(Event::Then(Box::new(move |app: &mut App| {
                let here = app.atlas.family.as_ref().is_some_and(|f| f.0 == c.id);
                if here {
                    app.atlas.family = Some((c.id, beats));
                }
            })));
        });
    }
    pub(super) fn read_map(&self, r: &Row) -> Option<Beat> {
        Beat::read(&text_of(&r.path)?)
    }
    pub(super) fn map_by_number(&self, map: u32) -> Option<Chart> {
        let same = |r: &&Row| r.head.as_ref().is_some_and(|h| h.map == map);
        let row = self.atlas.rows.iter().find(same).filter(|_| map > 0)?;
        Some(self.read_map(row)?.chart)
    }
    /// Where the hits fall on the sound of this track.
    pub(super) fn aligned(&self, c: &Chart, t: &Track) -> i32 {
        if let Some((_, ear)) = self.rhythm.ears.iter().find(|(id, _)| *id == t.id) {
            return ear.align(&c.hits);
        }
        let wave = self.social.waves.get(&t.id).cloned().flatten();
        let ear = wave
            .zip(t.seconds)
            .map(|(w, s)| Ear::seen(&w, s as u32 * 1000));
        ear.map_or(0, |e| e.align(&c.hits))
    }
    pub(super) fn take_maps(&mut self, archives: Vec<PathBuf>) {
        let (own, tx) = (self.own_maps(), self.sender.clone());
        thread::spawn(move || {
            let took: Vec<Head> = archives.iter().filter_map(|a| unpack(a, &own)).collect();
            let _ = tx.send(Event::Then(Box::new(move |app: &mut App| {
                let Some(h) = took.last() else {
                    app.say(
                        "There is no map for this game in the archive.",
                        "В архиве нет карты для этой игры.",
                    );
                    return;
                };
                app.atlas.asked = false;
                app.list_maps();
                let (title, artist) = h.shown();
                app.atlas.query = format!("{artist} {title}");
                app.show_maps();
                app.say(
                    "The map is here. It will be offered for its track.",
                    "Карта добавлена. Она сама найдётся у своего трека.",
                );
            })));
        });
    }
    pub(super) fn open_map_page(&mut self, set: u32) {
        if set > 0 && api::open_page(&format!("https://osu.ppy.sh/beatmapsets/{set}")).is_err() {
            self.say(
                "The page could not be opened.",
                "Не получилось открыть страницу.",
            );
        }
    }
}
