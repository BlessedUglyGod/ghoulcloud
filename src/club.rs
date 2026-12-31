//! Shared rhythms, comments, stickers and messages, in the words of the server (server/club.mjs).
use crate::rhythm::{Hit, Maker};
use crate::{Source, Track};
use serde::{Deserialize, Serialize};

/// Somebody in the app. The profile is there only when the server knows it is theirs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub urn: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Song {
    pub song: String,
    pub title: String,
    pub artist: String,
    pub seconds: u64,
    pub maps: u32,
    pub plays: u32,
    pub genre: String,
    pub hard: f32,
    pub stars: f32,
    pub marks: u32,
    pub made: u64,
}
/// A map of OSU by its number. The map itself comes from its author's page.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Named {
    pub set: u32,
    pub map: u32,
    pub shift: i32,
    pub creator: String,
    pub version: String,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Marks {
    pub like: i8,
    pub stars: f32,
}
/// A rhythm somebody shared.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Map {
    pub id: String,
    pub song: String,
    pub title: String,
    pub artist: String,
    pub seconds: u64,
    pub maker: Maker,
    pub bpm: f32,
    pub count: u32,
    pub made: u64,
    pub plays: u32,
    pub says: u32,
    pub by: Person,
    pub likes: u32,
    pub dislikes: u32,
    /// The mean of all marks, 0 when there are none.
    pub stars: f32,
    pub marks: u32,
    pub my: Marks,
    pub mine: bool,
    /// The number of the track on SoundCloud, when it was made for one.
    pub cloud: String,
    pub genre: String,
    pub hard: f32,
    pub osu: Option<Named>,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Say {
    pub id: String,
    /// The comment this one answers.
    pub to: Option<String>,
    pub text: String,
    pub sticker: Option<String>,
    pub made: u64,
    pub mine: bool,
    /// May be deleted by whoever looks at it.
    pub drop: bool,
    /// None: written without a name.
    pub by: Option<Person>,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Talk {
    pub with: Person,
    pub last: String,
    pub at: u64,
    pub unread: u32,
    pub mine: bool,
    pub blocked: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Line {
    pub id: String,
    pub text: String,
    /// A round to play against comes with it.
    pub ghost: bool,
    pub sticker: Option<String>,
    pub made: u64,
    pub mine: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Letters {
    pub with: Person,
    pub blocked: bool,
    pub lines: Vec<Line>,
}
/// Points and the place among everybody.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Rank {
    pub pp: u32,
    pub place: u32,
    pub plays: u32,
    pub level: u32,
    pub people: u32,
}
impl Rank {
    /// The same in every language, as players write it.
    pub fn line(&self) -> String {
        format!("{}pp · #{} worldwide", self.pp, self.place)
    }
}
/// What the last round brought.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Gain {
    pub score: u32,
    pub pp: u32,
    pub plus: i32,
    pub counted: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Place {
    pub place: u32,
    pub pp: u32,
    pub level: u32,
    pub plays: u32,
    pub mine: bool,
    pub with: Person,
    pub discord: String,
}
/// Everything an answer may carry. What was not asked for is empty.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Answer {
    pub rank: Option<Rank>,
    pub gain: Option<Gain>,
    pub top: Vec<Place>,
    pub show: String,
    pub discord: String,
    pub ghost: String,
    pub genres: Vec<String>,
    pub more: bool,
    pub known: bool,
    pub songs: Vec<Song>,
    pub maps: Vec<Map>,
    pub map: Option<Map>,
    pub hits: Vec<(u32, u8, u8)>,
    pub says: Vec<Say>,
    pub talks: Vec<Talk>,
    pub person: Option<Person>,
    pub id: String,
    pub png: String,
    /// Parts of the app that the owner of the server has switched off for everybody.
    pub off: Vec<String>,
}
pub fn packed(hits: &[Hit]) -> Vec<(u32, u8, u8)> {
    let mut last = None;
    let mut out = vec![];
    for h in hits {
        // The server wants every moment after the one before.
        if last.is_none_or(|l| h.ms > l) {
            out.push((h.ms, h.force.min(100), h.keys.clamp(1, 8)));
            last = Some(h.ms);
        }
    }
    out
}
pub fn unpacked(hits: &[(u32, u8, u8)]) -> Vec<Hit> {
    let hit = |&(ms, force, keys): &(u32, u8, u8)| Hit { ms, force, keys };
    hits.iter().map(hit).collect()
}
/// The same circles for everybody who plays a shared rhythm.
pub fn seed(id: &str) -> u64 {
    id.bytes().fold(0xCBF2_9CE4_8422_2325, |n: u64, b| {
        (n ^ b as u64).wrapping_mul(0x100_0000_01B3)
    })
}
fn plain(s: &str) -> String {
    let low = s.to_lowercase();
    let words = low.split(|c: char| !c.is_alphanumeric());
    words
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
/// The listener's own file with this song in it.
pub fn own_file<'a>(tracks: &'a [Track], m: &Map) -> Option<&'a Track> {
    let name = plain(&format!("{} {}", m.artist, m.title));
    tracks.iter().find(|t| {
        matches!(t.source, Source::Local(_))
            && t.seconds.is_some_and(|n| n.abs_diff(m.seconds) <= 3)
            && plain(&format!("{} {}", t.artist, t.title)) == name
    })
}
/// Comments with their answers right below them, and how deep each one stands (0 or 1).
pub fn threads(says: &[Say]) -> Vec<(&Say, usize)> {
    fn top<'a>(says: &'a [Say], s: &'a Say) -> &'a str {
        let mut at = s;
        for _ in 0..says.len() {
            let above = at
                .to
                .as_ref()
                .and_then(|t| says.iter().find(|x| x.id == *t));
            match above {
                Some(x) => at = x,
                None => break,
            }
        }
        &at.id
    }
    let mut out = vec![];
    // The newest talk first, inside of it in the order it was said.
    for s in says.iter().rev().filter(|s| top(says, s) == s.id) {
        out.push((s, 0));
        let under = says.iter().filter(|x| x.id != s.id && top(says, x) == s.id);
        out.extend(under.map(|x| (x, 1)));
    }
    out
}

/// Stickers of this listener. The pictures lie in files named after their ids.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shelf {
    pub fav: Vec<String>,
    pub recent: Vec<String>,
}
impl Shelf {
    const RECENT: usize = 24;
    pub fn used(&mut self, id: &str) {
        self.recent.retain(|x| x != id);
        self.recent.insert(0, id.into());
        self.recent.truncate(Self::RECENT);
    }
    pub fn keep(&mut self, id: &str) {
        if !self.fav.iter().any(|x| x == id) {
            self.fav.insert(0, id.into());
        }
    }
}
/// Makes the ground around a thing clear when all four corners have nearly the same color.
/// False: there is no such ground, nothing was changed.
pub fn cut_out(points: &mut [u8], w: usize, h: usize) -> bool {
    if w < 8 || h < 8 || points.len() < w * h * 4 {
        return false;
    }
    let at = |x: usize, y: usize| (y * w + x) * 4;
    let corner = |i: usize| -> [i32; 3] { std::array::from_fn(|c| points[i + c] as i32) };
    let ends = [at(1, 1), at(w - 2, 1), at(1, h - 2), at(w - 2, h - 2)].map(corner);
    if points[at(1, 1) + 3] < 128 {
        return false;
    }
    let far = |a: [i32; 3], b: [i32; 3]| (0..3).map(|i| (a[i] - b[i]).pow(2)).sum::<i32>();
    let ground: [i32; 3] = std::array::from_fn(|c| ends.iter().map(|e| e[c]).sum::<i32>() / 4);
    if ends.iter().any(|e| far(*e, ground) > 900) {
        return false;
    }
    let mut seen = vec![false; w * h];
    let mut todo: Vec<usize> = (0..w).flat_map(|x| [x, (h - 1) * w + x]).collect();
    todo.extend((0..h).flat_map(|y| [y * w, y * w + w - 1]));
    let mut gone = 0;
    while let Some(i) = todo.pop() {
        if seen[i] {
            continue;
        }
        let d = far(corner_of(points, i), ground);
        if d > 1700 {
            continue;
        }
        seen[i] = true;
        gone += 1;
        points[i * 4 + 3] = if d < 700 { 0 } else { 110 };
        let (x, y) = (i % w, i / w);
        if x > 0 {
            todo.push(i - 1);
        }
        if x + 1 < w {
            todo.push(i + 1);
        }
        if y > 0 {
            todo.push(i - w);
        }
        if y + 1 < h {
            todo.push(i + w);
        }
    }
    gone > w * h / 20
}
fn corner_of(points: &[u8], i: usize) -> [i32; 3] {
    std::array::from_fn(|c| points[i * 4 + c] as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn say(id: &str, to: Option<&str>) -> Say {
        Say {
            id: id.into(),
            to: to.map(str::to_owned),
            ..Say::default()
        }
    }
    #[test]
    fn answers_stand_under_what_they_answer() {
        let all = [
            say("a", None),
            say("b", None),
            say("a1", Some("a")),
            say("a2", Some("a1")),
            say("lost", Some("gone")),
        ];
        let t = threads(&all);
        let t: Vec<_> = t.iter().map(|(s, d)| (s.id.as_str(), *d)).collect();
        assert_eq!(t, [("lost", 0), ("b", 0), ("a", 0), ("a1", 1), ("a2", 1)]);
        let ring = [say("x", Some("y")), say("y", Some("x"))];
        threads(&ring);
    }
    #[test]
    fn the_same_song_under_another_spelling() {
        let t = Track {
            title: "Night Bus (Remix)".into(),
            artist: "FIXTURE".into(),
            seconds: Some(121),
            ..Track::local("a.mp3".into())
        };
        let m = Map {
            title: "night bus   remix".into(),
            artist: "Fixture".into(),
            seconds: 119,
            ..Map::default()
        };
        assert!(own_file(std::slice::from_ref(&t), &m).is_some());
        let other = Map { seconds: 90, ..m };
        assert!(own_file(&[t], &other).is_none());
    }
    #[test]
    fn hits_travel_and_come_back() {
        let h = |ms, force, keys| Hit { ms, force, keys };
        let there = packed(&[h(5, 125, 0), h(5, 1, 1), h(9, 40, 3)]);
        assert_eq!(there, [(5, 100, 1), (9, 40, 3)]);
        assert_eq!(unpacked(&there), [h(5, 100, 1), h(9, 40, 3)]);
        assert_ne!(seed("abc"), seed("abd"));
    }
    #[test]
    fn a_plain_ground_goes_and_a_photo_stays() {
        let (w, h) = (40, 40);
        let mut p = vec![250u8; w * h * 4];
        for y in 12..28 {
            for x in 12..28 {
                p[(y * w + x) * 4..][..3].copy_from_slice(&[200, 30, 30]);
            }
        }
        assert!(cut_out(&mut p, w, h));
        assert_eq!((p[3], p[(20 * w + 20) * 4 + 3]), (0, 250));
        let mut photo: Vec<u8> = (0..w * h)
            .flat_map(|i| [(i % 251) as u8, (i / 9) as u8, 90, 255])
            .collect();
        let before = photo.clone();
        assert!(!cut_out(&mut photo, w, h));
        assert_eq!(photo, before);
    }
    #[test]
    fn shelves_have_no_doubles() {
        let mut s = Shelf::default();
        for i in 0..40 {
            s.used(&i.to_string());
        }
        s.used("39");
        s.used("20");
        assert_eq!((s.recent.len(), s.recent[0].as_str()), (24, "20"));
        for i in 0..500 {
            s.keep(&(i % 400).to_string());
        }
        assert_eq!(s.fav.len(), 400);
    }
}
