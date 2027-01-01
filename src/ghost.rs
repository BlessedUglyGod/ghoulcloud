//! A finished round kept as the way of the hand and its presses, to play against it later.
//! The score is not believed but played again: the same presses give the same points.
use crate::rhythm::{Chart, Circle, Level, Round};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};

/// Places are kept in eighths of a point of the field.
const FINE: f32 = 8.;
/// The hand is looked at so often, in milliseconds.
const STEP: i32 = 33;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ghost {
    pub chart: u64,
    pub level: Level,
    /// Empty: the listener's own.
    pub by: String,
    pub score: u32,
    /// The circles it was played on. Another layout makes it worthless.
    pub print: u64,
    path: String,
    taps: String,
}
/// Why a challenge cannot be taken.
#[derive(Debug, PartialEq)]
pub enum Refused {
    Nonsense,
    /// It is on a map of OSU the friend does not have: the number of its set.
    Osu(u32),
}
/// What goes to a friend: the rhythm as well, so that both play the same circles.
/// A map of OSU is only named, everybody has it from its author.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Challenge {
    pub chart: Chart,
    /// Of the track, to find the friend's own file.
    pub seconds: u64,
    pub ghost: Ghost,
}
/// The round as it is being played.
#[derive(Clone, Debug, Default)]
pub struct Run {
    /// Moment and place.
    path: Vec<[i32; 3]>,
    /// Moment, key and place.
    taps: Vec<[i32; 4]>,
}
fn fine(v: f32) -> i32 {
    (v * FINE).round().clamp(-30_000., 30_000.) as i32
}
/// A press as it is kept. The round is judged by the same, so that it can be played again exactly.
pub fn snap((x, y): (f32, f32)) -> (f32, f32) {
    (fine(x) as f32 / FINE, fine(y) as f32 / FINE)
}
/// Small steps take one byte, whatever the numbers are.
pub(crate) fn pack<const N: usize>(rows: &[[i32; N]]) -> String {
    let mut out = vec![];
    let mut last = [0; N];
    for row in rows {
        for (now, was) in row.iter().zip(&mut last) {
            let d = now.wrapping_sub(*was);
            *was = *now;
            let mut v = ((d << 1) ^ (d >> 31)) as u32;
            while v > 127 {
                out.push(v as u8 | 128);
                v >>= 7;
            }
            out.push(v as u8);
        }
    }
    STANDARD.encode(out)
}
pub(crate) fn unpack<const N: usize>(text: &str, most: usize) -> Option<Vec<[i32; N]>> {
    let bytes = STANDARD.decode(text).ok()?;
    let mut nums = vec![];
    let (mut v, mut shift) = (0u32, 0);
    for b in bytes {
        v |= ((b & 127) as u32).checked_shl(shift)?;
        if b > 127 {
            shift += 7;
            continue;
        }
        nums.push((v >> 1) as i32 ^ -((v & 1) as i32));
        (v, shift) = (0, 0);
    }
    if shift != 0 || nums.len() % N != 0 || nums.len() / N > most {
        return None;
    }
    let mut last = [0i32; N];
    let rows = nums.chunks_exact(N).map(|d| {
        for (was, d) in last.iter_mut().zip(d) {
            *was = was.wrapping_add(*d);
        }
        last
    });
    Some(rows.collect())
}
/// Tells two layouts of circles apart.
pub fn print(circles: &[Circle]) -> u64 {
    let parts = circles.iter();
    let parts = parts.flat_map(|c| [c.ms, c.x.to_bits(), c.y.to_bits(), c.keys as u32]);
    let start = 0xCBF2_9CE4_8422_2325u64;
    let all = parts.fold(start, |n, v| (n ^ v as u64).wrapping_mul(0x100_0000_01B3));
    // JSON of other programs loses the last bits of larger numbers.
    all >> 12
}
impl Run {
    pub fn see(&mut self, ms: f64, (x, y): (f32, f32)) {
        let ms = ms as i32;
        if ms >= 0 && self.path.last().is_none_or(|l| ms >= l[0] + STEP) {
            self.path.push([ms, fine(x), fine(y)]);
        }
    }
    /// A press that did something.
    pub fn tap(&mut self, ms: i64, key: u16, (x, y): (f32, f32)) {
        self.taps.push([ms as i32, key as i32, fine(x), fine(y)]);
        if self.path.last().is_none_or(|l| ms as i32 > l[0]) {
            self.path.push([ms as i32, fine(x), fine(y)]);
        }
    }
    /// Circles and presses for the server, which plays the round again.
    pub fn sent(&self, round: &Round) -> (String, String) {
        let place = |v: f32| (v * 1024.).round() as i32;
        let row = |c: &Circle| [c.ms as i32, place(c.x), place(c.y), c.keys as i32];
        let circles: Vec<[i32; 4]> = round.circles.iter().map(row).collect();
        (pack(&circles), pack(&self.taps))
    }
    pub fn ghost(&self, chart: u64, level: Level, round: &Round) -> Ghost {
        Ghost {
            chart,
            level,
            by: String::new(),
            score: round.score,
            print: print(&round.circles),
            path: pack(&self.path),
            taps: pack(&self.taps),
        }
    }
}
/// A ghost at play.
pub struct Shade {
    pub by: String,
    /// What it has in the end.
    pub score: u32,
    pub round: Round,
    run: Run,
    next: usize,
    /// When it pressed last.
    pub hit: f64,
}
impl Shade {
    pub fn new(g: &Ghost, round: &Round) -> Option<Self> {
        if g.print != print(&round.circles) {
            return None;
        }
        let run = Run {
            path: unpack(&g.path, 100_000)?,
            taps: unpack(&g.taps, 50_000)?,
        };
        let order = run.path.windows(2).all(|w| w[0][0] < w[1][0]);
        let new = || Self {
            by: g.by.clone(),
            score: g.score,
            round: round.fresh(),
            run: run.clone(),
            next: 0,
            hit: f64::MIN,
        };
        (order && !run.path.is_empty()).then(|| {
            // Played by the rules of today: an old one may be worth a little more by now.
            let mut whole = new();
            whole.step(1e9);
            Self {
                score: whole.round.score,
                ..new()
            }
        })
    }
    pub fn step(&mut self, ms: f64) {
        while let Some(&[at, key, x, y]) = self.run.taps.get(self.next) {
            if at as f64 > ms {
                break;
            }
            self.next += 1;
            self.hit = at as f64;
            self.round.pass(at as i64);
            let (x, y) = (x as f32 / FINE, y as f32 / FINE);
            self.round.press(at as i64, key as u16, x, y);
        }
        self.round.pass(ms as i64);
    }
    /// Where the hand was.
    pub fn place(&self, ms: f64) -> (f32, f32) {
        let path = &self.run.path;
        let i = path.partition_point(|p| p[0] as f64 <= ms);
        let a = path[i.saturating_sub(1)];
        let b = path[i.min(path.len() - 1)];
        let k = ((ms - a[0] as f64) / (b[0] - a[0]).max(1) as f64).clamp(0., 1.) as f32;
        let mix = |i: usize| (a[i] as f32 + (b[i] - a[i]) as f32 * k) / FINE;
        (mix(1), mix(2))
    }
}
impl Challenge {
    /// From a file somebody sent. Nothing in it is trusted, the score least of all.
    /// `own` finds a map of OSU on this PC.
    pub fn read(text: &str, own: impl Fn(u32) -> Option<Chart>) -> Result<Self, Refused> {
        let mut c: Self = serde_json::from_str(text).map_err(|_| Refused::Nonsense)?;
        if let Some(o) = c.chart.osu.take() {
            let mut mine = own(o.map).ok_or(Refused::Osu(o.set))?;
            if let Some(m) = &mut mine.osu {
                m.shift = o.shift.clamp(-60_000, 60_000);
            }
            (mine.of, mine.by) = (c.chart.of.take(), String::new());
            if mine.of.is_none() {
                (mine.title, mine.artist) = (c.chart.title, c.chart.artist);
            }
            c.chart = mine;
        }
        c.check().ok_or(Refused::Nonsense)
    }
    fn check(self) -> Option<Self> {
        let mut c = self;
        c.chart = c.chart.clean()?;
        let by: String = c.ghost.by.chars().filter(|c| !c.is_control()).collect();
        c.ghost.by = by.trim().chars().take(40).collect();
        if c.ghost.by.is_empty() {
            c.ghost.by = "?".into();
        }
        c.ghost.chart = c.chart.id;
        c.ghost.score = Shade::new(&c.ghost, &c.chart.round(c.ghost.level))?.score;
        Some(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rhythm::Hit;
    fn chart() -> Chart {
        let hit = |i: u32| Hit {
            ms: 900 + i * 370,
            force: 60,
            keys: if i % 9 == 8 { 2 } else { 1 },
        };
        Chart {
            id: 42,
            title: "Night Bus".into(),
            artist: "Fixture".into(),
            hits: (0..200).map(hit).collect(),
            ..Chart::default()
        }
    }
    /// Somebody plays: not every circle, not always on time.
    fn played(c: &Chart, level: Level) -> (Ghost, Round) {
        let mut round = c.round(level);
        let mut run = Run::default();
        let circles = round.circles.clone();
        for (i, o) in circles.iter().enumerate() {
            let ms = o.ms as i64 + (i as i64 * 37 % 170) - 45;
            round.pass(ms);
            run.see(ms as f64 - 150., (o.x - 9., o.y + 4.));
            if i % 23 == 22 {
                continue;
            }
            for key in 0..o.keys as u16 {
                if round.press(ms, 90 + key, o.x + 3.3, o.y).is_some() {
                    run.tap(ms, 90 + key, (o.x + 3.3, o.y));
                }
            }
        }
        round.pass(i64::MAX / 2);
        (run.ghost(c.id, level, &round), round)
    }
    #[test]
    fn a_ghost_plays_the_same_round_again() {
        let c = chart();
        for level in Level::ALL {
            let (g, round) = played(&c, level);
            assert!(round.counts.iter().all(|n| *n > 0), "{:?}", round.counts);
            let mut s = Shade::new(&g, &round).unwrap();
            // Frame by frame, as a window would.
            (0..6000).for_each(|f| s.step(f as f64 * 16.7));
            assert_eq!((s.round.score, s.round.counts), (round.score, round.counts));
            assert_eq!(s.round.longest, round.longest);
            let o = &round.circles[3];
            let (x, y) = s.place(o.ms as f64 + 71.);
            assert!((x - o.x).hypot(y - o.y) < 9., "it is near its circle");
            let size = serde_json::to_string(&g).unwrap().len();
            assert!(
                size < 6000,
                "{size} letters for {} circles",
                round.circles.len()
            );
            assert!(
                Shade::new(&g, &Round::new(round.circles[1..].to_vec(), level)).is_none(),
                "other circles"
            );
        }
    }
    #[test]
    fn a_challenge_from_a_file_is_played_through_not_believed() {
        let c = chart();
        let (mut ghost, round) = played(&c, Level::Hard);
        ghost.by = "  Bob\n".into();
        ghost.score = 99_999_999;
        let sent = Challenge {
            chart: c,
            seconds: 75,
            ghost,
        };
        let text = serde_json::to_string(&sent).unwrap();
        let got = Challenge::read(&text, |_| None).unwrap();
        assert_eq!(
            (got.ghost.by.as_str(), got.ghost.score),
            ("Bob", round.score)
        );
        let mut bad = sent.clone();
        bad.ghost.taps = STANDARD.encode([255; 40]);
        assert!(Challenge::read(&serde_json::to_string(&bad).unwrap(), |_| None).is_err());
        bad = sent.clone();
        bad.ghost.path = String::new();
        assert!(Challenge::read(&serde_json::to_string(&bad).unwrap(), |_| None).is_err());
        bad = sent;
        bad.chart.hits.truncate(2);
        assert!(Challenge::read(&serde_json::to_string(&bad).unwrap(), |_| None).is_err());
        let rows = [[i32::MIN, 5, -7], [i32::MAX, 0, 1 << 30]];
        assert_eq!(unpack::<3>(&pack(&rows), 9), Some(rows.to_vec()));
    }
}
