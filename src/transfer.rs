//! Moving music here from other services: reading the lists they or their exporters give out, and
//! telling whether what a search finds is the same track.
use crate::{osu::words, skin::Zip, Track};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Read, Seek};

/// More than anybody has liked, and still quick to go through.
const MOST: usize = 20_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Got {
    #[default]
    Waiting,
    /// The same track. False: somebody has to look at it.
    Found(Box<Track>, bool),
    Missing,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub title: String,
    pub artist: String,
    pub seconds: Option<u64>,
    pub got: Got,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct List {
    pub name: String,
    pub rows: Vec<Row>,
    pub take: bool,
    /// Into the favorites instead of a playlist of its own.
    pub loved: bool,
}
impl Row {
    fn new(title: &str, artist: &str, seconds: Option<u64>) -> Option<Self> {
        let short = |s: &str| {
            let s: String = s.chars().filter(|c| !c.is_control()).take(200).collect();
            s.trim().to_owned()
        };
        let (title, artist) = (short(title), short(artist));
        (!title.is_empty()).then_some(Self {
            title,
            artist,
            seconds: seconds.filter(|s| (5..36_000).contains(s)),
            got: Got::Waiting,
        })
    }
    pub fn query(&self) -> String {
        // The first of several artists is enough, brackets only confuse a search.
        let artist = self
            .artist
            .split([',', ';', '&'])
            .next()
            .unwrap_or_default();
        let title = bare(&self.title);
        format!("{} {}", artist.trim(), title.trim())
            .trim()
            .to_owned()
    }
    /// The best of what was found.
    pub fn pick(&self, found: &[Track]) -> Got {
        let rated = found.iter().map(|t| (self.like(t), t));
        let best = rated.reduce(|a, b| if b.0 .0 > a.0 .0 { b } else { a });
        match best {
            Some(((v, sure), t)) if v >= 0.55 => Got::Found(Box::new(t.clone()), sure),
            _ => Got::Missing,
        }
    }
    /// How much alike, 0 to 1, and whether that is certain.
    fn like(&self, t: &Track) -> (f32, bool) {
        let there = words(&format!("{} {}", t.title, t.artist));
        let part = |want: &[String]| {
            let n = want.iter().filter(|w| there.contains(w)).count();
            n as f32 / want.len().max(1) as f32
        };
        let title = words(&bare(&self.title));
        let title = if title.is_empty() {
            words(&self.title)
        } else {
            title
        };
        let artists: Vec<Vec<String>> = self.artist.split([',', ';', '&']).map(words).collect();
        let artist = artists.iter().filter(|a| !a.is_empty()).map(|a| part(a));
        let artist = artist.reduce(f32::max);
        // Another version of the song: it says so, and the list did not.
        let own = words(&format!("{} {}", self.title, self.artist));
        let other = VERSIONS
            .iter()
            .any(|v| there.iter().any(|w| w == v) != own.iter().any(|w| w == v));
        let apart = self
            .seconds
            .zip(t.seconds)
            .map(|(a, b)| a.abs_diff(b) as f32 / a as f32);
        let mut v = part(&title) * 0.65 + artist.unwrap_or(0.4) * 0.35;
        if other {
            v -= 0.25;
        }
        match apart {
            Some(d) if d > 0.25 => v -= 0.3,
            Some(d) if d > 0.05 => v -= 0.08,
            _ => {}
        }
        let close = apart.is_none_or(|d| d <= 0.05);
        // Words the list knows nothing of: a mix, a translation, somebody else's version.
        let named = words(&t.title);
        let odd = |w: &&String| !own.contains(w) && !PLAIN.contains(&w.as_str());
        let odd = named.iter().filter(odd).count();
        v -= (odd as f32 * 0.04).min(0.24);
        // From the artist's own page, and heard by many: likelier the real one.
        let by = words(&t.artist);
        if artists
            .iter()
            .any(|a| !a.is_empty() && a.iter().all(|w| by.contains(w)))
        {
            v += 0.06;
        }
        v += (t.facts.plays.unwrap_or(0) as f32 + 1.).log10() * 0.006;
        (
            v,
            part(&title) >= 0.99
                && artist.is_some_and(|a| a >= 0.99)
                && !other
                && close
                && odd <= 1,
        )
    }
}
const VERSIONS: [&str; 22] = [
    "remix",
    "slowed",
    "reverb",
    "sped",
    "speed",
    "nightcore",
    "cover",
    "live",
    "karaoke",
    "instrumental",
    "acapella",
    "8d",
    "mashup",
    "edit",
    "bootleg",
    "flip",
    "ремикс",
    "кавер",
    "минус",
    "караоке",
    "bass",
    "acoustic",
];
/// Words people add to a name without changing the song.
const PLAIN: [&str; 24] = [
    "official",
    "audio",
    "video",
    "music",
    "lyrics",
    "lyric",
    "prod",
    "by",
    "feat",
    "ft",
    "with",
    "and",
    "x",
    "hq",
    "hd",
    "explicit",
    "clean",
    "remastered",
    "remaster",
    "original",
    "премьера",
    "клип",
    "трека",
    "текст",
];
fn bare(s: &str) -> String {
    let mut deep = 0;
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '(' | '[' => deep += 1,
            ')' | ']' => deep = (deep - 1).max(0),
            _ if deep == 0 => out.push(c),
            _ => {}
        }
    }
    if out.trim().is_empty() {
        s.to_owned()
    } else {
        out
    }
}
/// Rows of a table: quotes may hold separators and line breaks.
fn table(text: &str, sep: char) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut inside) = (vec![], vec![], String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if inside && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' if inside || cell.trim().is_empty() => inside = !inside,
            '\r' if !inside => {}
            '\n' if !inside => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
                if rows.len() > MOST {
                    return rows;
                }
            }
            c if c == sep && !inside => row.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}
/// "3:25", "205", "205000".
fn seconds(s: &str) -> Option<u64> {
    let s = s.trim();
    if s.contains(':') {
        let parts = s.split(':').map(|p| p.trim().parse::<u64>().ok());
        return parts.reduce(|a, b| Some(a? * 60 + b?)).flatten();
    }
    let n = s.parse::<f64>().ok()?;
    Some(if n > 20_000. { n / 1000. } else { n } as u64)
}
fn from_table(text: &str, name: &str) -> Vec<List> {
    let head = text.lines().next().unwrap_or_default();
    let count = |c: char| head.matches(c).count();
    let sep = [',', ';', '\t']
        .into_iter()
        .max_by_key(|c| count(*c))
        .unwrap_or(',');
    let rows = table(text, sep);
    let Some(head) = rows.first() else {
        return vec![];
    };
    let head: Vec<String> = head.iter().map(|h| h.trim().to_lowercase()).collect();
    let column = |names: &[&str]| names.iter().find_map(|n| head.iter().position(|h| h == n));
    let title = column(&[
        "track name",
        "title",
        "track",
        "song",
        "song name",
        "name",
        "название",
        "трек",
        "песня",
    ]);
    let artist = column(&[
        "artist name(s)",
        "artist name",
        "artists",
        "artist",
        "artist names",
        "исполнитель",
        "артист",
    ]);
    let (Some(title), Some(artist)) = (title, artist) else {
        return vec![];
    };
    let long = column(&[
        "duration (ms)",
        "track duration (ms)",
        "duration",
        "time",
        "length",
        "длительность",
    ]);
    let list = column(&["playlist name", "playlist", "плейлист"]);
    let mut out: Vec<List> = vec![];
    for r in &rows[1..] {
        let cell = |i: Option<usize>| i.and_then(|i| r.get(i)).map_or("", String::as_str);
        let Some(row) = Row::new(cell(Some(title)), cell(Some(artist)), seconds(cell(long))) else {
            continue;
        };
        let to = Some(cell(list).trim())
            .filter(|n| !n.is_empty())
            .unwrap_or(name);
        put(&mut out, to, row);
    }
    out
}
fn put(out: &mut Vec<List>, name: &str, row: Row) {
    match out.iter_mut().find(|l| l.name == name) {
        Some(l) => l.rows.push(row),
        None => out.push(List {
            name: name.chars().take(80).collect(),
            rows: vec![row],
            ..List::default()
        }),
    }
}
/// What Spotify sends when one asks for one's data.
fn from_json(text: &str, name: &str) -> Vec<List> {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return vec![];
    };
    let word = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_owned();
    let mut out = vec![];
    for p in v["playlists"].as_array().into_iter().flatten() {
        for i in p["items"].as_array().into_iter().flatten() {
            let t = &i["track"];
            if let Some(r) = Row::new(&word(t, "trackName"), &word(t, "artistName"), None) {
                put(&mut out, &word(p, "name"), r);
            }
        }
    }
    let plain = v["tracks"].as_array().or(v.as_array());
    for t in plain.into_iter().flatten() {
        let first = |names: [&str; 3]| names.iter().map(|n| word(t, n)).find(|s| !s.is_empty());
        let title = first(["track", "title", "name"]).unwrap_or_default();
        let artist = first(["artist", "artists", "artistName"]).unwrap_or_default();
        if let Some(r) = Row::new(&title, &artist, None) {
            put(&mut out, name, r);
        }
    }
    out
}
fn from_lines(text: &str, name: &str) -> Vec<List> {
    let mut out = vec![];
    let mut long = None;
    for line in text.lines().map(str::trim) {
        if let Some(info) = line.strip_prefix("#EXTINF:") {
            let (n, words) = info.split_once(',').unwrap_or(("", info));
            long = Some((seconds(n), words.to_owned()));
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (n, words) = long.take().unwrap_or_else(|| (None, line.to_owned()));
        if words.starts_with("http") {
            continue;
        }
        // "12. Artist - Title", with any kind of dash.
        let cut = words.trim_start_matches(|c: char| c.is_ascii_digit());
        let words = if cut.starts_with(['.', ')']) {
            cut[1..].trim()
        } else {
            words.as_str()
        };
        let parts = [" - ", " – ", " — ", "\t"]
            .iter()
            .find_map(|d| words.split_once(d));
        let (artist, title) = parts.unwrap_or(("", words));
        if let Some(r) = Row::new(title, artist, n) {
            put(&mut out, name, r);
        }
        if out.first().is_some_and(|l: &List| l.rows.len() >= MOST) {
            break;
        }
    }
    out
}
/// Any text one can get out of another service.
pub fn read(text: &str, name: &str) -> Vec<List> {
    let text = text.trim_start_matches('\u{feff}');
    let mut out = match text.trim_start().chars().next() {
        Some('{' | '[') => from_json(text, name),
        _ => from_table(text, name),
    };
    if out.is_empty() && !text.trim_start().starts_with('{') {
        out = from_lines(text, name);
    }
    for l in &mut out {
        let mut seen = std::collections::HashSet::new();
        l.rows
            .retain(|r| seen.insert((r.title.to_lowercase(), r.artist.to_lowercase())));
        l.take = true;
    }
    out
}
/// An archive with such files in it.
pub fn unpack<R: Read + Seek>(from: R) -> Vec<List> {
    let Some(mut zip) = Zip::open(from) else {
        return vec![];
    };
    let mut out: Vec<List> = vec![];
    for i in 0..zip.names.len() {
        let path = zip.names[i].replace('\\', "/");
        let file = path.rsplit('/').next().unwrap_or_default().to_owned();
        let low = file.to_lowercase();
        // The archive of Spotify also holds what was listened to and searched for: not wanted.
        let spotify = low.starts_with("playlist") || low == "yourlibrary.json";
        if !(low.ends_with(".csv") || low.ends_with(".txt") || low.ends_with(".json") && spotify) {
            continue;
        }
        let Some(bytes) = zip.read(i) else { continue };
        let name = if low == "yourlibrary.json" {
            LOVED
        } else {
            file.rsplit_once('.').map_or(file.as_str(), |n| n.0)
        };
        out.extend(read(&String::from_utf8_lossy(&bytes), name));
    }
    out
}
/// The name of the list of loved tracks, before the window gives it one in its own language.
pub const LOVED: &str = "\u{1}loved";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Source;
    fn track(title: &str, artist: &str, seconds: u64) -> Track {
        Track {
            id: format!("sc:{title}"),
            title: title.into(),
            artist: artist.into(),
            seconds: Some(seconds),
            cover_url: None,
            source: Source::SoundCloud("https://soundcloud.com/a/b".into()),
            facts: Default::default(),
        }
    }
    #[test]
    fn reads_what_other_services_give_out() {
        let csv = "\u{feff}\"Track URI\",\"Track Name\",\"Artist Name(s)\",\"Track Duration (ms)\"\r\n\"x\",\"Night, \"\"Bus\"\"\",\"Fixture,Other\",\"205000\"\r\n\"x\",\"\",\"Nobody\",\"1\"\r\n";
        let l = &read(csv, "My list")[0];
        assert_eq!(
            (l.name.as_str(), l.rows.len(), l.take),
            ("My list", 1, true)
        );
        assert_eq!(
            (l.rows[0].title.as_str(), l.rows[0].seconds),
            ("Night, \"Bus\"", Some(205))
        );
        let many = read("Название;Исполнитель;Плейлист;Длительность\nТрамвай;Фикстура;Утро;3:25\nБус;Фикстура;Вечер;\n", "x");
        assert_eq!(
            many.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(),
            ["Утро", "Вечер"]
        );
        assert_eq!(many[0].rows[0].seconds, Some(205));
        let text = read("1. Fixture - Night Bus\nФикстура — Трамвай\n\nJust a name\nhttps://x.example\nFixture - Night Bus", "t");
        let rows: Vec<_> = text[0]
            .rows
            .iter()
            .map(|r| (r.artist.as_str(), r.title.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                ("Fixture", "Night Bus"),
                ("Фикстура", "Трамвай"),
                ("", "Just a name")
            ]
        );
        let m3u = read(
            "#EXTM3U\n#EXTINF:205,Fixture - Night Bus\nC:\\music\\a.mp3\n",
            "m",
        );
        assert_eq!((m3u[0].rows.len(), m3u[0].rows[0].seconds), (1, Some(205)));
        let json = r#"{"playlists":[{"name":"Road","items":[{"track":{"trackName":"Tram","artistName":"Fixture"}},{"track":null}]}]}"#;
        assert_eq!(
            (
                read(json, "x")[0].name.as_str(),
                read(json, "x")[0].rows.len()
            ),
            ("Road", 1)
        );
        let json = r#"{"tracks":[{"artist":"Fixture","album":"A","track":"Tram"}],"albums":[]}"#;
        assert_eq!(read(json, LOVED)[0].rows[0].artist, "Fixture");
        for junk in ["", "{", "[1,2", "\"\"\"", ",,,\n,,", "{\"a\":1}"] {
            assert!(read(junk, "x").iter().all(|l| !l.rows.is_empty()), "{junk}");
        }
    }
    #[test]
    fn knows_the_same_track_from_another_version() {
        let row = |t: &str, a: &str, s| Row::new(t, a, s).unwrap();
        let r = row("Night Bus (feat. Somebody)", "Fixture, Other", Some(205));
        assert_eq!(r.query(), "Fixture Night Bus");
        let same = track("Fixture - Night Bus", "fixture official", 206);
        let slow = track("Fixture - Night Bus (slowed + reverb)", "someone", 260);
        let Got::Found(t, sure) = r.pick(&[slow.clone(), same.clone()]) else {
            panic!()
        };
        assert!(sure && *t == same);
        assert!(!matches!(r.pick(&[slow]), Got::Found(_, true)));
        assert_eq!(r.pick(&[track("Day Tram", "Nobody", 205)]), Got::Missing);
        assert_eq!(r.pick(&[]), Got::Missing);
        // A name alone is never certain, another length is not either.
        assert!(!matches!(
            row("Night Bus", "", None).pick(&[same.clone()]),
            Got::Found(_, true)
        ));
        let r = row("Night Bus", "Fixture", Some(100));
        assert!(!matches!(r.pick(&[same]), Got::Found(_, true)));
        // More words in the name than anybody asked for.
        let r = row("Night Bus", "Fixture", Some(205));
        let much = track("Somebody Night Bus Fixture in Russian", "aloe", 205);
        let plain = track("Night Bus", "Fixture", 206);
        assert!(!matches!(r.pick(&[much.clone()]), Got::Found(_, true)));
        assert!(matches!(r.pick(&[much, plain.clone()]), Got::Found(t, true) if *t == plain));
        // The list itself asks for the remix.
        let r = row("Night Bus Remix", "Fixture", None);
        assert!(matches!(
            r.pick(&[track("Night Bus (Remix)", "Fixture", 200)]),
            Got::Found(_, true)
        ));
    }
}
