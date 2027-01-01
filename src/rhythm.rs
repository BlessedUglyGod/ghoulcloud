//! The rhythm game without a window or a sound card: finding the beats in a piece of music, laying
//! circles out for them, and judging the presses. A track of SoundCloud is heard from its stream in
//! memory. When that fails, the picture of its loudness has to do.
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

/// The field the circles lie on, whatever the window is.
pub const WIDE: f32 = 512.;
pub const HIGH: f32 = 384.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Maker {
    /// Found in the sound by the app.
    #[default]
    Auto,
    /// The listener gave the tempo, the app the rest.
    Tempo,
    /// Every hit was tapped.
    Own,
}
/// The way `Ear::chart` hears now, see `Chart::heard`.
pub const HEARD: u8 = 2;
/// A moment of the track. `force` is how strong it is, 1 to 100. `keys` were pressed at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hit {
    pub ms: u32,
    pub force: u8,
    pub keys: u8,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chart {
    pub id: u64,
    pub track: String,
    pub title: String,
    pub artist: String,
    pub maker: Maker,
    /// Beats a minute, 0 when there is no steady one.
    pub bpm: f32,
    #[serde(with = "tight")]
    pub hits: Vec<Hit>,
    /// Best score for the first four levels, and for those that came later: older versions read four.
    pub best: [u32; 4],
    pub best_more: [u32; 3],
    /// Which way of hearing found the hits. Older ones are heard again.
    pub heard: u8,
    pub played: u32,
    /// Its name on the server, when it was shared or came from there.
    pub shared: String,
    /// Somebody else made it.
    pub by: String,
    /// The track itself when it is one of SoundCloud. Such a rhythm stays on this PC.
    pub of: Option<Box<crate::Track>>,
    /// Made from a map of OSU: every circle has the place its author gave it.
    pub osu: Option<Box<crate::osu::Osu>>,
}
/// Rows of three numbers as one short line of text. Lists of older versions are read as well.
pub mod tight {
    use super::Hit;
    use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serializer};
    pub trait Row: Sized {
        fn row(&self) -> [i32; 3];
        fn of(row: [i32; 3]) -> Self;
    }
    impl Row for [i32; 3] {
        fn row(&self) -> [i32; 3] {
            *self
        }
        fn of(row: [i32; 3]) -> Self {
            row
        }
    }
    impl Row for Hit {
        fn row(&self) -> [i32; 3] {
            [self.ms as i32, self.force as i32, self.keys as i32]
        }
        fn of([ms, force, keys]: [i32; 3]) -> Self {
            Self {
                ms: ms.max(0) as u32,
                force: force.clamp(0, 100) as u8,
                keys: keys.clamp(1, 8) as u8,
            }
        }
    }
    pub fn serialize<T: Row, S: Serializer>(all: &[T], s: S) -> Result<S::Ok, S::Error> {
        let rows: Vec<[i32; 3]> = all.iter().map(T::row).collect();
        s.serialize_str(&crate::ghost::pack(&rows))
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either<T> {
        Text(String),
        List(Vec<T>),
    }
    pub fn deserialize<'de, T, D>(d: D) -> Result<Vec<T>, D::Error>
    where
        T: Row + DeserializeOwned,
        D: Deserializer<'de>,
    {
        match Either::<T>::deserialize(d)? {
            Either::List(all) => Ok(all),
            Either::Text(text) => crate::ghost::unpack(&text, 20_000)
                .map(|rows| rows.into_iter().map(T::of).collect())
                .ok_or_else(|| serde::de::Error::custom("damaged rows")),
        }
    }
}
impl Chart {
    /// A round on it, not yet played.
    pub fn round(&self, level: Level) -> Round {
        let Some(o) = &self.osu else {
            // What somebody tapped is theirs: nothing is added and only what is too close is left out.
            let hits = if self.maker == Maker::Own {
                self.hits.clone()
            } else {
                pick(&self.hits, level, self.bpm)
            };
            return Round::new(lay(&hits, level, self.id), level);
        };
        let circle = |(h, [x, y, n]): (&Hit, &[i32; 3])| {
            Some(Circle {
                ms: h.ms.checked_add_signed(o.shift)?,
                x: *x as f32,
                y: *y as f32,
                keys: 1,
                number: (*n).clamp(1, 99) as u8,
            })
        };
        let circles = self.hits.iter().zip(&o.places).filter_map(circle);
        let mut r = Round::new(circles.collect(), level);
        r.radius = o.radius.clamp(6., 60.);
        r.approach = o.approach.clamp(300, 2000);
        r
    }
    pub fn best(&mut self, level: Level) -> &mut u32 {
        let i = level as usize;
        match i.checked_sub(4) {
            Some(i) => &mut self.best_more[i],
            None => &mut self.best[i],
        }
    }
    /// The levels to choose from. A map of OSU is one level by itself.
    pub fn levels(&self) -> &'static [Level] {
        if self.osu.is_some() {
            &[Level::Normal]
        } else {
            &Level::ALL
        }
    }
    /// From a file somebody sent. Nothing in it is trusted.
    pub fn read(text: &str) -> Option<Self> {
        let c: Self = serde_json::from_str(text).ok()?;
        c.of.is_some().then(|| c.clean())?
    }
    /// Only what is possible and harmless. Without a track of SoundCloud it belongs to no track yet.
    pub fn clean(mut self) -> Option<Self> {
        let c = &mut self;
        let order = c.hits.windows(2).all(|w| w[0].ms < w[1].ms);
        let some = (4..=6000).contains(&c.hits.len());
        let keys = |h: &Hit| (1..=8).contains(&h.keys) && h.force <= 100;
        if !(order && some && c.hits.iter().all(keys)) || !c.bpm.is_finite() {
            return None;
        }
        (c.best, c.best_more) = Default::default();
        (c.played, c.shared) = (0, String::new());
        c.track.clear();
        if c.osu
            .as_ref()
            .is_some_and(|o| o.places.len() != c.hits.len())
        {
            return None;
        }
        let short = |s: &str| s.chars().count() <= 200;
        let Some(t) = c.of.as_deref_mut() else {
            let fine = !c.title.is_empty() && [&c.title, &c.artist, &c.by].iter().all(|s| short(s));
            return fine.then_some(self);
        };
        let crate::Source::SoundCloud(url) = &t.source else {
            return None;
        };
        crate::catalog::official_track_url(url)?;
        t.facts.wave = t
            .facts
            .wave
            .take()
            .filter(|w| crate::catalog::official_wave_url(w).is_some());
        t.cover_url = t
            .cover_url
            .take()
            .filter(|w| crate::catalog::official_artwork_url(w).is_some());
        // The app writes "sc:" before the name SoundCloud gives a track.
        let urn = t.id.strip_prefix("sc:").unwrap_or(&t.id);
        let urn = urn.strip_prefix("soundcloud:tracks:")?;
        let fine =
            !urn.is_empty() && urn.len() < 25 && urn.bytes().all(|b| b.is_ascii_alphanumeric());
        if !fine || ![&t.title, &t.artist, &c.by].iter().all(|s| short(s)) {
            return None;
        }
        t.id = format!("sc:soundcloud:tracks:{urn}");
        (c.track, c.title, c.artist) = (t.id.clone(), t.title.clone(), t.artist.clone());
        Some(self)
    }
}
/// What a hit sounds like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kit {
    /// A mechanical keyboard.
    #[default]
    Keys,
    /// A soft low drum.
    Soft,
    Wood,
    /// Switches: smooth, clicking, with a bump, heavy and deep.
    Red,
    Blue,
    Brown,
    Black,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Serialize, Deserialize)]
pub enum Level {
    Easy,
    #[default]
    Normal,
    Hard,
    Insane,
    Expert,
    Master,
    Beyond,
}
impl Level {
    pub const ALL: [Level; 7] = [
        Level::Easy,
        Level::Normal,
        Level::Hard,
        Level::Insane,
        Level::Expert,
        Level::Master,
        Level::Beyond,
    ];
    /// The shortest time between two circles.
    fn gap(self) -> u32 {
        [320, 200, 140, 95, 80, 65, 45][self as usize]
    }
    /// What is played: everything as strong as this, and circles a second, at least and at most.
    /// `Ear::drums` gives drums the most force, then cymbals, then the rest.
    fn taste(self) -> (u8, f32, f32) {
        [
            (78, 1.2, 2.),
            (64, 1.8, 3.),
            (44, 2.6, 4.2),
            (24, 3.5, 5.5),
            (20, 4.6, 6.),
            (1, 6., 7.5),
            (1, 10., 14.),
        ][self as usize]
    }
    /// How long a circle is seen before its moment.
    pub fn approach(self) -> u32 {
        [1250, 950, 700, 520, 470, 420, 380][self as usize]
    }
    pub fn radius(self) -> f32 {
        [50., 46., 42., 38., 35., 30., 22.][self as usize]
    }
    /// How far the hand has to go, field points in a second.
    fn speed(self) -> f32 {
        [260., 380., 500., 680., 950., 1700., 3400.][self as usize]
    }
    /// The longest way between two circles.
    fn reach(self) -> f32 {
        [190., 200., 210., 220., 230., 250., 250.][self as usize]
    }
    fn keys(self) -> u8 {
        [1, 1, 3, 8, 8, 8, 8][self as usize]
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub level: Level,
    /// Milliseconds from the deck to the ear.
    pub lag: i32,
    pub sounds: bool,
    pub kit: Kit,
    /// Loudness of the hits in per cent, apart from the music.
    pub loud: u8,
    /// Tracks of SoundCloud too. Nothing is on before the listener says so.
    pub cloud: bool,
    /// Skins for the circles, the digits, the sounds and the cursor. All empty: nobody chose yet.
    pub skins: [String; 4],
    /// The first choice of a style was offered and answered.
    pub styled: bool,
    /// Play against the best round, one's own or a friend's.
    pub ghost: bool,
}
/// Our own look, drawn by the app, with the kits of sounds.
pub const GLASS: &str = "glass";
/// The skin of those who have not chosen one.
pub const FIRST_SKIN: &str = "nc-minimalist";
impl Settings {
    /// What is really on, part by part. A part that was left empty beside chosen ones is ours.
    pub fn worn(&self) -> [String; 4] {
        let none = self.skins.iter().all(String::is_empty);
        let rest = if none { FIRST_SKIN } else { GLASS };
        let mut worn = self.skins.clone();
        for s in worn.iter_mut().filter(|s| s.is_empty()) {
            *s = rest.into();
        }
        // Somebody who picked a kit of sounds before there were skins keeps hearing it.
        if none && self.kit != Kit::Keys {
            worn[2] = GLASS.into();
        }
        worn
    }
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            level: Level::Normal,
            lag: 30,
            sounds: true,
            kit: Kit::Keys,
            loud: 60,
            cloud: false,
            skins: Default::default(),
            styled: false,
            ghost: true,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub ms: u32,
    pub x: f32,
    pub y: f32,
    /// So many different keys at once.
    pub keys: u8,
    /// Counts from 1 within a phrase.
    pub number: u8,
}
struct Dice(u64);
impl Dice {
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}
/// The circles of a level: for every eight seconds the strongest hits first. Quiet parts stay
/// sparse and loud ones full, as they are in the music.
pub fn pick(hits: &[Hit], level: Level, bpm: f32) -> Vec<Hit> {
    const PART: u32 = 8000;
    let mut all = hits.to_vec();
    if level >= Level::Expert {
        all = between(&all, level, bpm);
    }
    let (enough, least, most) = level.taste();
    let gap = level.gap();
    let mut out: std::collections::BTreeMap<u32, Hit> = Default::default();
    let mut rest = &all[..];
    while let Some(first) = rest.first() {
        let end = (first.ms / PART + 1) * PART;
        let n = rest.partition_point(|h| h.ms < end);
        let (mut part, more) = (rest[..n].to_vec(), &rest[n..]);
        rest = more;
        // Only the time in which something sounds counts.
        let time = part
            .windows(2)
            .map(|w| (w[1].ms - w[0].ms).min(1000))
            .sum::<u32>() as f32
            / 1000.;
        let (least, most) = ((least * time) as usize + 1, (most * time) as usize + 1);
        part.sort_by_key(|h| (std::cmp::Reverse(h.force), h.ms));
        let mut count = 0;
        for h in part {
            if count >= most || h.force < enough && count >= least {
                break;
            }
            let near = (h.ms + 1).saturating_sub(gap)..h.ms + gap;
            if out.range(near).next().is_none() {
                out.insert(h.ms, h);
                count += 1;
            }
        }
    }
    out.into_values().collect()
}
/// Quarters of a beat between the hits, and eighths for the last level. The server allows the same
/// moments in judge.mjs: whole milliseconds only.
fn between(hits: &[Hit], level: Level, bpm: f32) -> Vec<Hit> {
    if !(20. ..=999.).contains(&bpm) {
        return hits.to_vec();
    }
    let quarter = 15_000. / bpm as f64;
    let mut out: Vec<Hit> = vec![];
    for (i, h) in hits.iter().enumerate() {
        out.push(*h);
        let Some(next) = hits.get(i + 1) else { break };
        let d = next.ms.saturating_sub(h.ms);
        let n = (d as f64 / quarter).round() as u32;
        // More than two beats without a hit is a rest.
        if !(1..=8).contains(&n) {
            continue;
        }
        for k in 1..n * 2 {
            if k % 2 == 0 || level == Level::Beyond {
                out.push(Hit {
                    ms: h.ms + d * k / (n * 2),
                    // A run up to the next hit is likelier than one after it.
                    force: [18, 3][k as usize % 2] - (n * 2 - k).min(2) as u8,
                    keys: 1,
                });
            }
        }
    }
    if out.len() > 6000 {
        return hits.to_vec();
    }
    out
}
/// How the hand goes through one phrase.
#[derive(Clone, Copy)]
enum Figure {
    /// A curve, left or right.
    Bow(f32),
    /// Left and right of a line across the field.
    Zigzag(f32),
    /// Round the corners of a triangle, a square or a star.
    Corners(f32),
    /// There and back.
    Swing,
    /// Two close ones, then a jump.
    Pairs,
    Straight,
}
/// The same chart gives the same circles every time.
pub fn lay(hits: &[Hit], level: Level, seed: u64) -> Vec<Circle> {
    let mut kept: Vec<Hit> = vec![];
    for h in hits {
        match kept.last_mut() {
            Some(l) if h.ms < l.ms + level.gap() => {
                // Too close: the stronger one of the two stays, but never nearer to the one before.
                let before = kept.len().checked_sub(2).map(|i| kept[i].ms);
                if h.force > kept[kept.len() - 1].force.saturating_add(12)
                    && before.is_none_or(|b| h.ms >= b + level.gap())
                {
                    *kept.last_mut().expect("just seen") = *h;
                }
            }
            _ => kept.push(*h),
        }
    }
    let r = level.radius();
    let edge = r + 4.;
    let inside =
        |x: f32, y: f32| (edge..=WIDE - edge).contains(&x) && (edge..=HIGH - edge).contains(&y);
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for _ in 0..4 {
        dice.roll();
    }
    let (mut x, mut y) = (
        WIDE * (0.3 + 0.4 * dice.roll()),
        HIGH * (0.3 + 0.4 * dice.roll()),
    );
    let (mut way, mut line) = (0., 0.);
    let mut figure = Figure::Straight;
    let (mut wide, mut long, mut kind) = (1., 0, usize::MAX);
    let mut seen = [(x, y); 3];
    let mut out: Vec<Circle> = vec![];
    let mut number = 0;
    for h in kept {
        let dt = out.last().map_or(1000, |c| h.ms - c.ms);
        // A phrase ends with a rest, or at a strong hit once it is long enough.
        let over = number >= long || number + 2 >= long && h.force >= 78;
        number = if dt > 1400 || over { 1 } else { number + 1 };
        let usual = level.speed() * dt as f32 / 1000.;
        if number == 1 {
            long = 4 + (dice.roll() * 5.) as u8;
            // Never the same figure twice in a row.
            kind = match (dice.roll() * 6.) as usize {
                k if k == kind => (k + 1) % 6,
                k => k,
            };
            let side = if dice.roll() < 0.5 { -1. } else { 1. };
            figure = match kind {
                0 => Figure::Bow(side * (0.25 + 0.35 * dice.roll())),
                1 => Figure::Zigzag(side * (0.7 + 0.5 * dice.roll())),
                2 => Figure::Corners(
                    side * TAU * [1. / 3., 0.25, 0.4][(dice.roll() * 3.) as usize % 3],
                ),
                3 => Figure::Swing,
                4 => Figure::Pairs,
                _ => Figure::Straight,
            };
            wide = 0.8 + 0.5 * dice.roll();
            // Where the hand has not been lately.
            let mut best = (f32::MIN, x, y);
            for _ in 0..8 {
                let (nx, ny) = (
                    edge + (WIDE - 2. * edge) * dice.roll(),
                    edge + (HIGH - 2. * edge) * dice.roll(),
                );
                let far = seen.iter().map(|p| (p.0 - nx).hypot(p.1 - ny));
                let far = far.fold((x - nx).hypot(y - ny), f32::min);
                if far > best.0 {
                    best = (far, nx, ny);
                }
            }
            seen.rotate_left(1);
            seen[2] = (best.1, best.2);
            line = (best.2 - y).atan2(best.1 - x);
            way = line;
        }
        if !out.is_empty() {
            let odd = number % 2 == 1;
            let mut far = usual * wide;
            match figure {
                // The first step leads to another place of the field.
                _ if number == 1 => far = usual * 1.35,
                Figure::Bow(a) => way += a,
                Figure::Zigzag(a) => way = line + if odd { a } else { -a },
                Figure::Corners(a) => way += a,
                Figure::Swing => way += TAU * 0.5 + 0.35 * (dice.roll() - 0.3),
                Figure::Pairs if !odd => far = r * 1.25,
                Figure::Pairs => {
                    far *= 1.4;
                    way = line + 1.6 * (dice.roll() - 0.5);
                }
                Figure::Straight => {}
            }
            let pair = far == r * 1.25;
            let mut far = far.clamp(r * if pair { 1.25 } else { 2.1 }, level.reach());
            // The nearest direction that stays on the field and does not hide what is still there.
            let mut best = (f32::MIN, x, y, way);
            while best.0 == f32::MIN && far > 1. {
                for i in 0..24 {
                    let turn = (i + 1) / 2;
                    let w = way
                        + TAU / 24.
                            * if i % 2 == 0 {
                                -turn as f32
                            } else {
                                turn as f32
                            };
                    let (nx, ny) = (x + far * w.cos(), y + far * w.sin());
                    if !inside(nx, ny) {
                        continue;
                    }
                    let near = out
                        .iter()
                        .rev()
                        .skip(1)
                        .take_while(|c| c.ms + level.approach() > h.ms)
                        .map(|c| (c.x - nx).hypot(c.y - ny))
                        .fold(f32::MAX, f32::min);
                    let good = -turn as f32 - (r * 2.1 - near).max(0.) / r * 6.;
                    if good > best.0 {
                        best = (good, nx, ny, w);
                    }
                }
                far *= 0.8;
            }
            // Turned away from the edge: the line of the phrase turns with it.
            line += best.3 - way;
            (x, y, way) = (best.1, best.2, best.3);
        }
        out.push(Circle {
            ms: h.ms,
            x,
            y,
            keys: h.keys.clamp(1, level.keys()),
            number,
        });
    }
    out
}
/// Difficulty in stars, half a star is the smallest step.
pub fn stars(round: &Round) -> f32 {
    let (circles, radius) = (&round.circles, round.radius);
    let mut hard: Vec<f32> = circles
        .windows(2)
        .map(|w| {
            let dt = (w[1].ms - w[0].ms).max(40) as f32;
            let far = (w[1].x - w[0].x).hypot(w[1].y - w[0].y) / radius;
            (far * 0.55 + 1.5 + w[1].keys as f32 * 0.4) * 240. / dt
        })
        .collect();
    if hard.is_empty() {
        return 0.;
    }
    hard.sort_by(|a, b| b.total_cmp(a));
    let top = &hard[..hard.len().div_ceil(5)];
    let mean = top.iter().sum::<f32>() / top.len() as f32;
    ((mean.sqrt() * 1.75 * 2.).round() / 2.).clamp(0.5, 10.)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grade {
    Great,
    Good,
    Late,
    Miss,
}
impl Grade {
    /// Milliseconds to either side.
    pub const OPEN: i64 = 140;
    fn of(off: i64) -> Self {
        match off.abs() {
            0..=56 => Grade::Great,
            57..=95 => Grade::Good,
            _ => Grade::Late,
        }
    }
    fn points(self) -> u32 {
        [300, 100, 50, 0][self as usize]
    }
}
/// One round.
#[derive(Clone, Debug)]
pub struct Round {
    pub circles: Vec<Circle>,
    pub done: Vec<Option<Grade>>,
    /// Keys that already hit the circle, for those that need several.
    hands: Vec<Vec<u16>>,
    first: usize,
    pub radius: f32,
    /// How long a circle is seen before its moment.
    pub approach: u32,
    pub combo: u32,
    pub longest: u32,
    pub score: u32,
    pub counts: [u32; 4],
    /// How early (less than zero) or late the presses were.
    pub offs: Vec<i32>,
}
impl Round {
    pub fn new(circles: Vec<Circle>, level: Level) -> Self {
        Self {
            done: vec![None; circles.len()],
            hands: vec![vec![]; circles.len()],
            circles,
            first: 0,
            radius: level.radius(),
            approach: level.approach(),
            combo: 0,
            longest: 0,
            score: 0,
            counts: [0; 4],
            offs: vec![],
        }
    }
    /// The same circles from the start.
    pub fn fresh(&self) -> Self {
        Self {
            radius: self.radius,
            approach: self.approach,
            ..Self::new(self.circles.clone(), Level::Normal)
        }
    }
    fn mark(&mut self, i: usize, g: Grade) {
        self.done[i] = Some(g);
        self.counts[g as usize] += 1;
        if g == Grade::Miss {
            self.combo = 0;
        } else {
            self.combo += 1;
            self.longest = self.longest.max(self.combo);
            let more = g.points() * self.combo.saturating_sub(1).min(200) / 25;
            self.score += (g.points() + more) * self.circles[i].keys as u32;
        }
        while self.done.get(self.first).is_some_and(Option::is_some) {
            self.first += 1;
        }
    }
    /// A key went down at `ms` with the pointer at a place of the field. Answers which circle it
    /// hit, and how, once the circle has all its keys.
    pub fn press(&mut self, ms: i64, key: u16, x: f32, y: f32) -> Option<(usize, Option<Grade>)> {
        // The oldest circle first, as the eye reads them. A little beyond the edge still counts.
        let near = |c: &Circle| (c.x - x).hypot(c.y - y) <= self.radius * 1.12;
        let i = (self.first..self.circles.len())
            .take_while(|i| self.circles[*i].ms as i64 <= ms + Grade::OPEN)
            .find(|i| self.done[*i].is_none() && near(&self.circles[*i]))?;
        let off = ms - self.circles[i].ms as i64;
        if off > Grade::OPEN || self.hands[i].contains(&key) {
            return None;
        }
        self.hands[i].push(key);
        if self.hands[i].len() < self.circles[i].keys as usize {
            return Some((i, None));
        }
        self.offs.push(off as i32);
        let g = Grade::of(off);
        self.mark(i, g);
        Some((i, Some(g)))
    }
    /// Circles whose moment is over.
    pub fn pass(&mut self, ms: i64) -> Vec<usize> {
        let over: Vec<usize> = (self.first..self.circles.len())
            .take_while(|i| self.circles[*i].ms as i64 + Grade::OPEN < ms)
            .filter(|i| self.done[*i].is_none())
            .collect();
        over.iter().for_each(|i| self.mark(*i, Grade::Miss));
        over
    }
    pub fn over(&self) -> bool {
        self.first >= self.circles.len()
    }
    pub fn accuracy(&self) -> f32 {
        let all: u32 = self.counts.iter().sum();
        if all == 0 {
            return 1.;
        }
        let worth = [300, 100, 50, 0];
        let got: u32 = self.counts.iter().zip(worth).map(|(n, w)| n * w).sum();
        got as f32 / (all * 300) as f32
    }
    pub fn rank(&self) -> &'static str {
        let a = self.accuracy();
        match self.counts[3] {
            _ if a >= 1. => "SS",
            0 if a >= 0.95 => "S",
            _ if a >= 0.92 => "A",
            _ if a >= 0.83 => "B",
            _ if a >= 0.7 => "C",
            _ => "D",
        }
    }
    /// The usual slip in milliseconds, when there were enough presses to tell.
    pub fn slip(&self) -> Option<i32> {
        if self.offs.len() < 12 {
            return None;
        }
        let mut v = self.offs.clone();
        v.sort_unstable();
        Some(v[v.len() / 2])
    }
}

/// Presses of a recording. Keys that went down together become one hit.
pub fn recorded(presses: &[(u32, u16)]) -> Vec<Hit> {
    const TOGETHER: u32 = 30;
    let mut all = presses.to_vec();
    all.sort_unstable();
    let mut out: Vec<(Hit, Vec<u16>)> = vec![];
    for (ms, key) in all {
        match out.last_mut() {
            Some((h, keys)) if ms < h.ms + TOGETHER => {
                if !keys.contains(&key) {
                    keys.push(key);
                    h.keys = keys.len().min(8) as u8;
                }
            }
            _ => out.push((
                Hit {
                    ms,
                    force: 60,
                    keys: 1,
                },
                vec![key],
            )),
        }
    }
    out.into_iter().map(|(h, _)| h).collect()
}

/// How much new sound there is in every hundredth of a second.
#[derive(Default)]
pub struct Ear {
    pub flux: Vec<f32>,
    /// The same for the kick, the snare and the cymbals alone. Empty when only a picture was seen.
    pub parts: [Vec<f32>; 3],
}
/// A steady beat through the whole track from a few taps. The picture of the loudness, when there
/// is one, says exactly how long a beat is and where the music rests.
pub fn steady(taps: &[u32], length: u32, wave: Option<&[u8]>) -> Option<(f32, Vec<Hit>)> {
    if taps.len() < 4 {
        return None;
    }
    let (mean, middle, beat) = line_through(taps);
    if !(180. ..=2500.).contains(&beat) {
        return None;
    }
    let ear = wave.map(|w| Ear::seen(w, length));
    let seen = ear.as_ref().and_then(|e| e.near(beat / 10., 0.03));
    let seen = seen.filter(|(_, clear)| *clear).map(|(period, _)| period);
    let beat = seen.map_or_else(
        || {
            // Most music that keeps a beat has a whole number of them in a minute.
            let bpm = 60_000. / beat;
            let whole = bpm.round();
            60_000.
                / if (bpm / whole - 1.).abs() < 0.012 {
                    whole
                } else {
                    bpm
                }
        },
        |period| period * 10.,
    );
    let first = (mean - middle * beat).rem_euclid(beat);
    Some((60_000. / beat, grid(first, beat, length, wave)))
}
/// Circles on every beat where music is, the places between for the harder levels.
fn grid(first: f32, beat: f32, length: u32, wave: Option<&[u8]>) -> Vec<Hit> {
    let mean = |w: &[u8]| w.iter().map(|v| *v as f32).sum::<f32>() / w.len().max(1) as f32;
    let rises = |w: &[u8]| -> Vec<u8> {
        let steps = w.windows(2).map(|v| v[1].saturating_sub(v[0]));
        std::iter::once(0).chain(steps).collect()
    };
    let seen = wave
        .filter(|w| !w.is_empty())
        .map(|w| (w, mean(w), rises(w)));
    let mut out = vec![];
    for i in 0.. {
        let ms = first + beat * i as f32 / 4.;
        if ms >= length as f32 {
            break;
        }
        let base = match i % 16 {
            0 => 80,
            8 => 70,
            4 | 12 => 55,
            2 | 6 | 10 | 14 => 30,
            _ => 10,
        };
        // How much louder it gets right here, and whether there is any music at all.
        let mut jump = 0;
        if let Some((w, usual, rise)) = &seen {
            let at = (ms / length.max(1) as f32 * w.len() as f32) as usize;
            let part = |by: usize| at.saturating_sub(by).min(w.len())..(at + by + 1).min(w.len());
            if w[part(3)].iter().all(|v| (*v as f32) < usual * 0.25) {
                continue;
            }
            jump = rise[part(1)].iter().copied().max().unwrap_or(0) as i32;
        }
        // Between the beats only where something sounds. Without a picture: a run before the bar turns.
        let there = match i % 4 {
            0 => true,
            2 => jump > 20 || seen.is_none(),
            _ => jump > 45 || seen.is_none() && i % 16 > 12,
        };
        if there {
            out.push(Hit {
                ms: ms as u32,
                force: (base + jump / 6).min(100) as u8,
                keys: 1,
            });
        }
    }
    out
}
/// The mean of the taps, the middle of their numbers, and the length of a beat.
fn line_through(taps: &[u32]) -> (f32, f32, f32) {
    let n = taps.len() as f32;
    let (mx, my) = (
        (n - 1.) / 2.,
        taps.iter().map(|t| *t as f32).sum::<f32>() / n,
    );
    let (mut up, mut down) = (0., 0.);
    for (i, t) in taps.iter().enumerate() {
        up += (i as f32 - mx) * (*t as f32 - my);
        down += (i as f32 - mx).powi(2);
    }
    (my, mx, up / down)
}
const STEP: f32 = 0.01;
const SIZE: usize = 1024;
fn fft(re: &mut [f32], im: &mut [f32], turns: &[(f32, f32)]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let skip = n / len;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (c, s) = turns[k * skip];
                let (a, b) = (start + k, start + k + len / 2);
                let (r, i) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - r, im[a] - i);
                re[a] += r;
                im[a] += i;
            }
        }
        len *= 2;
    }
}
impl Ear {
    /// `sound` is one channel. `go` is asked now and then whether anybody still waits.
    pub fn listen(sound: &[f32], rate: u32, go: &dyn Fn() -> bool) -> Option<Self> {
        let turns: Vec<(f32, f32)> = (0..SIZE / 2)
            .map(|k| (-TAU * k as f32 / SIZE as f32).sin_cos())
            .map(|(s, c)| (c, s))
            .collect();
        let window: Vec<f32> = (0..SIZE)
            .map(|i| 0.5 - 0.5 * (TAU * i as f32 / SIZE as f32).cos())
            .collect();
        let hop = rate as f32 * STEP;
        let bin = rate as f32 / SIZE as f32;
        let bands: Vec<(usize, usize, f32)> = [
            (30., 140., 1.6),
            (140., 400., 1.),
            (400., 2000., 0.9),
            (2000., 9000., 0.8),
        ]
        .iter()
        .map(|&(a, b, w)| {
            let at = |f: f32| ((f / bin) as usize).clamp(1, SIZE / 2 - 1);
            (at(a), at(b).max(at(a) + 1), w)
        })
        .collect();
        let mut last = vec![0f32; SIZE / 2];
        let (mut re, mut im) = (vec![0f32; SIZE], vec![0f32; SIZE]);
        let frames = (sound.len() as f32 / hop) as usize;
        let mut flux = Vec::with_capacity(frames);
        let mut parts: [Vec<f32>; 3] = Default::default();
        let drums = [(35., 120.), (1800., 5500.), (7000., 10_500.)].map(|(a, b): (f32, f32)| {
            let at = |f: f32| ((f / bin) as usize).clamp(1, SIZE / 2 - 1);
            (at(a), at(b).max(at(a) + 1))
        });
        for f in 0..frames {
            if f % 500 == 0 && !go() {
                return None;
            }
            // The newest sound of this frame is that of its own moment.
            let end = ((f + 1) as f32 * hop) as usize;
            for i in 0..SIZE {
                let at = (end + i).checked_sub(SIZE);
                re[i] = at.and_then(|a| sound.get(a)).copied().unwrap_or(0.) * window[i];
                im[i] = 0.;
            }
            fft(&mut re, &mut im, &turns);
            let rises: Vec<f32> = (0..SIZE / 2)
                .map(|k| {
                    let loud = (1. + 60. * (re[k] * re[k] + im[k] * im[k]).sqrt()).ln();
                    (loud - std::mem::replace(&mut last[k], loud)).max(0.)
                })
                .collect();
            let mean = |a: usize, b: usize| rises[a..b].iter().sum::<f32>() / (b - a) as f32;
            let all: f32 = bands.iter().map(|&(a, b, w)| w * mean(a, b)).sum();
            for (p, (a, b)) in parts.iter_mut().zip(drums) {
                p.push(mean(a, b));
            }
            flux.push(all);
        }
        Some(Self { flux, parts })
    }
    /// The same from the picture of the loudness: a column is about a tenth of a second.
    pub fn seen(wave: &[u8], length: u32) -> Self {
        let frames = length as usize / 10;
        let wide = frames as f32 / wave.len().max(1) as f32;
        let mut flux = vec![0.; frames];
        for (i, w) in wave.windows(2).enumerate() {
            let rise = w[1].saturating_sub(w[0]) as f32;
            let from = ((i + 1) as f32 * wide) as usize;
            let to = ((i + 2) as f32 * wide) as usize;
            for f in flux.iter_mut().take(to.max(from + 1)).skip(from) {
                *f = rise;
            }
        }
        Self {
            flux,
            ..Self::default()
        }
    }
    /// The length of a beat within `by` of this one, both in frames, and whether it stands out.
    fn near(&self, rough: f32, by: f32) -> Option<(f32, bool)> {
        let (mut best, mut sum, mut n) = ((0., rough), 0., 0.);
        let mut period = rough * (1. - by);
        while period <= rough * (1. + by) {
            let v = self.best_start(period).0;
            if v > best.0 {
                best = (v, period);
            }
            (sum, n) = (sum + v, n + 1.);
            period += 0.01;
        }
        (best.0 > 0.).then_some((best.1, best.0 > sum / n * 1.2))
    }
    /// A rhythm from the picture alone. `says`: beats a minute as SoundCloud knows them, often one off.
    pub fn guess(wave: &[u8], length: u32, says: Option<u32>) -> (f32, Vec<Hit>) {
        let ear = Self::seen(wave, length);
        let told = says.filter(|n| (50..=230).contains(n));
        let told = told.and_then(|n| ear.near(6000. / n as f32, 1.6 / n as f32));
        let Some(bpm) = told.map(|t| 6000. / t.0).or(ear.tempo().map(|t| t.0)) else {
            return (0., ear.peaks());
        };
        let whole = bpm.round();
        let bpm = if (bpm - whole).abs() < 0.06 {
            whole
        } else {
            bpm
        };
        let beat = 60_000. / bpm;
        let first = ear.best_start(beat / 10.).1 * 10.;
        // A column rises when the sound is somewhere in it, not only at its start.
        let first = (first + ear.lean(beat / 10.)).rem_euclid(beat);
        (bpm, grid(first, beat, length, Some(wave)))
    }
    /// The best start of a comb is the edge of a plateau: its middle is what is wanted.
    fn lean(&self, period: f32) -> f32 {
        let (top, from) = self.best_start(period);
        let mut to = from;
        while to < from + period * 0.5 && self.comb(period, to) > top * 0.92 {
            to += 0.5;
        }
        (to - from) * 5.
    }
    fn around(&self, i: usize, by: usize) -> &[f32] {
        &self.flux[i.saturating_sub(by)..(i + by + 1).min(self.flux.len())]
    }
    /// The window needs a moment to notice a sound.
    fn ms(i: usize) -> u32 {
        ((i as f32 * STEP - 0.012).max(0.) * 1000.) as u32
    }
    fn frame(ms: f32) -> usize {
        ((ms / 1000. + 0.012) / STEP).round() as usize
    }
    /// Moments that stand out in one band, and how much, 1 is as much as the strongest have.
    fn tops(v: &[f32], above: f32) -> Vec<(usize, f32)> {
        let mut sorted = v.to_vec();
        sorted.sort_by(f32::total_cmp);
        let loud = sorted.get(sorted.len() * 98 / 100).copied().unwrap_or(0.);
        if loud <= 0. {
            return vec![];
        }
        let around = |i: usize, by: usize| &v[i.saturating_sub(by)..(i + by + 1).min(v.len())];
        let top = |i: &usize| {
            let wide = around(*i, 35);
            let usual = wide.iter().sum::<f32>() / wide.len() as f32;
            let most = around(*i, 4).iter().copied().fold(0., f32::max);
            v[*i] >= most && v[*i] > usual * 1.5 + loud * above
        };
        (1..v.len())
            .filter(top)
            .map(|i| (i, (v[i] / loud).min(1.)))
            .collect()
    }
    /// Everything that can be tapped along to, by what it is: snares and kicks are the strongest,
    /// then cymbals, then voices and the rest.
    fn drums(&self) -> Vec<Hit> {
        let [kick, snare, hat] = [0, 1, 2].map(|i| Self::tops(&self.parts[i], 0.25));
        let other = Self::tops(&self.flux, 0.2);
        let mut all: Vec<usize> = [&kick, &snare, &hat, &other]
            .into_iter()
            .flatten()
            .map(|t| t.0)
            .collect();
        all.sort_unstable();
        let mut out: Vec<Hit> = vec![];
        let mut i = 0;
        while i < all.len() {
            let from = all[i];
            let n = all[i..].partition_point(|f| *f <= from + 4);
            i += n;
            let there = |v: &[(usize, f32)]| {
                let v = v[v.partition_point(|t| t.0 < from)..].iter();
                v.take_while(|t| t.0 <= from + 4)
                    .map(|t| t.1)
                    .fold(0., f32::max)
            };
            let [k, s, h, o] = [&kick, &snare, &hat, &other].map(|v| there(v));
            // A bass note rises as a kick does, but hardly anything else rises with it.
            let force = if s >= 0.5 && h >= 0.2 {
                68. + 24. * o
            } else if k >= 0.4 && o >= 0.35 {
                62. + 26. * o
            } else if h >= 0.3 {
                34. + 24. * o
            } else {
                14. + 40. * o
            };
            // The moment is that of the strongest rise of them all.
            let at = (from..(from + 5).min(self.flux.len()))
                .max_by(|a, b| self.flux[*a].total_cmp(&self.flux[*b]));
            let ms = Self::ms(at.unwrap_or(from));
            if out.last().is_none_or(|l| ms >= l.ms + 40) {
                out.push(Hit {
                    ms,
                    force: force as u8,
                    keys: 1,
                });
            }
        }
        out
    }
    fn peaks(&self) -> Vec<Hit> {
        let mut sorted = self.flux.clone();
        sorted.sort_by(f32::total_cmp);
        let loud = sorted.get(sorted.len() * 98 / 100).copied().unwrap_or(0.);
        if loud <= 0. {
            return vec![];
        }
        let mut out: Vec<Hit> = vec![];
        for i in 1..self.flux.len() {
            let v = self.flux[i];
            let wide = self.around(i, 35);
            let usual = wide.iter().sum::<f32>() / wide.len() as f32;
            let top = self.around(i, 4).iter().copied().fold(0., f32::max);
            if v < top || v < usual * 1.45 + loud * 0.08 {
                continue;
            }
            let ms = Self::ms(i);
            if out.last().is_some_and(|h| ms < h.ms + 60) {
                continue;
            }
            out.push(Hit {
                ms,
                force: (v / loud * 80.).clamp(1., 100.) as u8,
                keys: 1,
            });
        }
        out
    }
    /// How much sound falls on a steady beat of this length that starts here, both in frames.
    fn comb(&self, period: f32, from: f32) -> f32 {
        let (mut at, mut sum, mut n) = (from, 0., 0);
        while (at as usize) < self.flux.len() {
            sum += self.flux[at as usize];
            at += period;
            n += 1;
        }
        sum / n.max(1) as f32
    }
    fn best_start(&self, period: f32) -> (f32, f32) {
        let mut best = (0., 0.);
        let mut from = 0.;
        while from < period {
            let v = self.comb(period, from);
            if v > best.0 {
                best = (v, from);
            }
            from += 0.5;
        }
        best
    }
    /// Beats a minute and the moment of the first beat, when the track has a steady one.
    pub fn tempo(&self) -> Option<(f32, f32)> {
        let n = self.flux.len();
        if n < 800 {
            return None;
        }
        let mean = self.flux.iter().sum::<f32>() / n as f32;
        let v: Vec<f32> = self.flux.iter().map(|x| (x - mean).max(0.)).collect();
        // Steps of a quarter of a frame would cost too much here: rough first, then fine.
        let mut best = (0., 0);
        for lag in 31..=100 {
            let mut sum = 0.;
            for k in [1usize, 2, 4] {
                let far = lag * k;
                if far < n {
                    let s: f32 = v[far..].iter().zip(&v).map(|(a, b)| a * b).sum();
                    sum += s / (n - far) as f32;
                }
            }
            // People tap near two beats a second.
            let bpm = 6000. / lag as f32;
            let like = (-((bpm / 125.).log2() / 0.7).powi(2) / 2.).exp();
            if sum * like > best.0 {
                best = (sum * like, lag);
            }
        }
        if best.1 == 0 {
            return None;
        }
        let mut fine = (0., 0., 0.);
        let mut period = best.1 as f32 - 1.;
        // A long track shows a wrong tempo early: a hundredth of a frame is half a second there.
        while period <= best.1 as f32 + 1. {
            let (v, from) = self.best_start(period);
            if v > fine.0 {
                fine = (v, period, from);
            }
            period += 0.01;
        }
        let (v, period, from) = fine;
        (v > mean * 1.35).then(|| (6000. / period, from * 10. - 12.))
    }
    /// A tempo found by ear may be two thirds or twice the real one. The one whose quarters catch the
    /// most hits beyond chance is right.
    fn metre(&self, (bpm, first): (f32, f32), hits: &[Hit]) -> (f32, f32) {
        let mut best = (f32::MIN, bpm, first);
        for k in [1., 1.5, 2. / 3., 4. / 3., 0.75, 2., 0.5] {
            let Some((period, _)) = self.near(6000. / (bpm * k), 0.006) else {
                continue;
            };
            let bpm = 6000. / period;
            if !(58. ..=210.).contains(&bpm) {
                continue;
            }
            let (from, quarter) = (self.best_start(period).1 * 10. - 12., period * 2.5);
            let on = |h: &&Hit| {
                let n = (h.ms as f32 - from) / quarter;
                (n - n.round()).abs() * quarter < 24.
            };
            let (mut all, mut good) = (0., 0.);
            for h in hits {
                all += h.force as f32;
                good += if on(&h) { h.force as f32 } else { 0. };
            }
            let more = good / f32::max(all, 1.) - (48. / quarter).min(1.);
            if more > best.0 + 0.01 {
                best = (more, bpm, from);
            }
        }
        // Half of a quick tempo fits as well. People count the quick one.
        match best.1 {
            slow if slow < 88. => (slow * 2., best.2),
            bpm => (bpm, best.2),
        }
    }
    /// Everything together: strong moments, pulled to the beat when there is one.
    pub fn chart(&self) -> (f32, Vec<Hit>) {
        let heard = self.parts.iter().all(|p| p.len() == self.flux.len());
        let hits = if heard { self.drums() } else { self.peaks() };
        let Some((bpm, first)) = self.tempo().map(|t| self.metre(t, &hits)) else {
            return (0., hits);
        };
        let quarter = 60_000. / bpm / 4.;
        let grid = |ms: u32| {
            let n = ((ms as f32 - first) / quarter).round();
            (n as i64, first + n * quarter)
        };
        let near = |h: &Hit| (grid(h.ms).1 - h.ms as f32).abs() < 28.;
        // Voices do not keep to the beat, drums do.
        let strong = hits.iter().filter(|h| !heard || h.force >= 60);
        let fits = strong.clone().filter(|h| near(h)).count();
        if fits * 100 < strong.count() * 60 {
            return (0., hits);
        }
        let mut out: Vec<Hit> = vec![];
        for h in hits {
            let (n, ms) = grid(h.ms);
            if !heard && !near(&h) && h.force < 45 {
                continue;
            }
            let mut h = h;
            if near(&h) {
                h.ms = ms.max(0.) as u32;
            }
            // On the beat it matters more.
            let more = match (n.rem_euclid(4), heard) {
                (0, true) => 8,
                (2, true) => 4,
                (0, false) => 25,
                (2, false) => 10,
                _ => 0,
            };
            h.force = (h.force + more).min(100);
            if out.last().is_none_or(|l| h.ms > l.ms + 40) {
                out.push(h);
            }
        }
        (bpm, out)
    }
    /// The listener tapped a few beats. The rest of the track follows them.
    pub fn follow(&self, taps: &[u32]) -> Option<(f32, Vec<Hit>)> {
        if taps.len() < 4 {
            return None;
        }
        // A straight line through the taps: its slope is the length of a beat.
        let (my, mx, beat) = line_through(taps);
        if !(180. ..=2500.).contains(&beat) {
            return None;
        }
        // Hands are not exact. The sound decides within a few per cent.
        let rough = beat / 10.;
        let mut best = (0., rough, 0.);
        let mut period = rough * 0.965;
        while period <= rough * 1.035 {
            let (v, from) = self.best_start(period);
            if v > best.0 {
                best = (v, period, from);
            }
            period += 0.01;
        }
        let (_, period, from) = best;
        // The found beat may lie between the taps: move it to where the hand was.
        let hand = (my / 10. + 1.2 - mx * rough).rem_euclid(period);
        let off = (from - hand + period * 0.5).rem_euclid(period) - period * 0.5;
        let from = if off.abs() < period * 0.22 {
            from
        } else {
            hand
        };
        let usual = self.flux.iter().sum::<f32>() / self.flux.len().max(1) as f32;
        let mut out = vec![];
        let mut i = 0;
        loop {
            let at = from + period * i as f32 / 4.;
            if at as usize >= self.flux.len() {
                break;
            }
            let v = self
                .around(at as usize, 2)
                .iter()
                .copied()
                .fold(0., f32::max);
            let strong = v / (usual * 4.).max(1e-6);
            let quiet = self.around(at as usize, 80).iter().sum::<f32>() < usual * 20.;
            // Beats are there as long as music is, the places between only when they sound.
            let base = [55., 0., 25., 0.][i % 4];
            if !quiet && (i % 4 == 0 || strong > [0., 0.9, 0.55, 0.9][i % 4]) {
                out.push(Hit {
                    ms: (at * 10. - 12.).max(0.) as u32,
                    force: (base + strong * 40.).clamp(1., 100.) as u8,
                    keys: 1,
                });
            }
            i += 1;
        }
        Some((6000. / period, out))
    }
    /// Where a tap most likely was meant: at the nearest strong moment, if one is close.
    pub fn settle(&self, ms: u32) -> u32 {
        let i = Self::frame(ms as f32);
        if i >= self.flux.len() {
            return ms;
        }
        let from = i.saturating_sub(4);
        let near = self.around(i, 4);
        let (k, top) = near
            .iter()
            .enumerate()
            .fold((0, 0.), |b, (k, v)| if *v > b.1 { (k, *v) } else { b });
        let usual = near.iter().sum::<f32>() / near.len() as f32;
        if top > usual * 1.8 {
            Self::ms(from + k)
        } else {
            ms
        }
    }
}

/// A short sound for a hit. `grade` 0 is the brightest, 3 a slip. Every key has a tone of its own,
/// so a rhythm on several keys sounds like a small drum part.
pub fn knock(rate: u32, grade: u8, kit: Kit, key: u16) -> Vec<f32> {
    let grade = grade.min(3) as usize;
    let tone = 2f32.powf([0., 3., -2., 5., 7., -4., 2.][key as usize % 7] / 12.);
    let mut dice = Dice(key as u64 * 7919 + 77);
    let ring = |hz: f32, fall: f32, t: f32| (TAU * hz * t).sin() * (-t * fall).exp();
    let seconds = [0.13, 0.17, 0.09, 0.14, 0.15, 0.14, 0.16][kit as usize];
    let n = (rate as f32 * seconds) as usize;
    (0..n)
        .map(|i| {
            let t = i as f32 / rate as f32;
            let v = match kit {
                _ if grade == 3 => ring(140., 45., t) * 0.8,
                Kit::Keys => {
                    let hiss = dice.roll() * 2. - 1.;
                    // The key goes down, touches the plate, and comes up again.
                    let down = hiss * (-t * 900.).exp() * 0.55
                        + ring(2900. * tone, 420., t) * 0.35
                        + ring(1150. * tone, 210., t) * 0.45
                        + ring(310. * tone, 75., t) * 0.5;
                    let u = t - 0.062;
                    let up = if u > 0. {
                        hiss * (-u * 1300.).exp() * 0.16 + ring(3600. * tone, 520., u) * 0.12
                    } else {
                        0.
                    };
                    // A great hit gets the drum under it.
                    let drum = if grade == 0 { boom(t, tone) * 0.55 } else { 0. };
                    (down + up) * [1., 0.95, 0.8][grade] + drum
                }
                Kit::Red | Kit::Blue | Kit::Brown | Kit::Black => {
                    // The tick of the leaf, the stem on the plate, the body of the case, the way back up.
                    let (tick, plate, body, deep, back) = match kit {
                        Kit::Blue => (0.95, 0.5, 0.35, 330., 0.55),
                        Kit::Brown => (0.28, 0.45, 0.6, 270., 0.22),
                        Kit::Red => (0., 0.38, 0.75, 235., 0.16),
                        _ => (0., 0.16, 1., 165., 0.08),
                    };
                    let hiss = dice.roll() * 2. - 1.;
                    let small = tone.powf(0.5);
                    // A click comes before the key is all the way down.
                    let u = t - if tick > 0.5 { 0.011 } else { 0.004 };
                    let click =
                        tick * (hiss * 0.4 + ring(4200. * small, 60., t)) * (-t * 700.).exp();
                    let down = if u > 0. {
                        plate * (hiss * (-u * 800.).exp() * 0.6 + ring(1500. * small, 260., u))
                            + body
                                * (ring(deep * small, 62., u)
                                    + ring(deep * 2.4 * small, 130., u) * 0.45)
                    } else {
                        0.
                    };
                    let w = t - 0.07;
                    let up = if w > 0. {
                        back * (hiss * (-w * 1100.).exp() * 0.5
                            + ring(2600. * small, 420., w) * 0.6)
                    } else {
                        0.
                    };
                    let drum = if grade == 0 { boom(t, small) * 0.3 } else { 0. };
                    (click + down * 0.85 + up) * [1., 0.95, 0.8][grade] + drum
                }
                Kit::Soft => boom(t, tone) * [1., 0.85, 0.65][grade],
                Kit::Wood => {
                    let hz = [880., 660., 495.][grade] * tone;
                    ring(hz, 52., t) + ring(hz * 2.76, 120., t) * 0.35
                }
            };
            let rise = (t * 2500.).min(1.);
            let end = 1. - i as f32 / n as f32;
            v * rise * end * 0.5
        })
        .collect()
}
/// Pum: a tone that falls.
fn boom(t: f32, tone: f32) -> f32 {
    let turn = 62. * tone * t + (1. - (-t * 34.).exp()) * 120. * tone / 34.;
    (TAU * turn).sin() * (-t * 24.).exp()
}

#[cfg(test)]
mod tests {
    use super::*;
    const RATE: u32 = 22_050;
    /// A drum on every beat, a quieter one between, over a hum.
    fn music(bpm: f32, seconds: f32, start: f32) -> (Vec<f32>, Vec<f32>) {
        let mut v: Vec<f32> = (0..(seconds * RATE as f32) as usize)
            .map(|i| (TAU * 220. * i as f32 / RATE as f32).sin() * 0.08)
            .collect();
        let (mut at, mut beats, mut i) = (start, vec![], 0);
        while at < seconds - 0.3 {
            let half = i % 2 == 1;
            if !half {
                beats.push(at * 1000.);
            }
            let from = (at * RATE as f32) as usize;
            let mut dice = Dice(i as u64 + 5);
            for k in 0..2500 {
                let t = k as f32 / RATE as f32;
                let low = (TAU * (60. + 90. * (-t * 40.).exp()) * t).sin() * (-t * 25.).exp();
                let hiss = (dice.roll() - 0.5) * (-t * 70.).exp();
                if let Some(x) = v.get_mut(from + k) {
                    *x += if half {
                        hiss * 0.3
                    } else {
                        low * 0.7 + hiss * 0.4
                    };
                }
            }
            at += 30. / bpm;
            i += 1;
        }
        (v, beats)
    }
    fn hit(ms: u32) -> Hit {
        Hit {
            ms,
            force: 50,
            keys: 1,
        }
    }
    #[test]
    fn finds_the_beat() {
        for (bpm, start) in [(128., 0.41), (93., 1.3), (150., 0.2)] {
            let (sound, beats) = music(bpm, 60., start);
            let ear = Ear::listen(&sound, RATE, &|| true).unwrap();
            let (found, hits) = ear.chart();
            // Twice or half as fast is the same beat, counted another way.
            let same = [1., 2., 0.5].iter().any(|k| (found * k - bpm).abs() < 0.4);
            assert!(same, "{bpm}: {found}");
            let off = |b: f32| {
                let near = hits.iter().map(|h| h.ms as f32 - b);
                near.min_by(|x, y| x.abs().total_cmp(&y.abs())).unwrap()
            };
            let good = beats.iter().filter(|b| off(**b).abs() < 25.).count();
            assert!(
                good * 100 > beats.len() * 93,
                "{bpm}: {good} of {}",
                beats.len()
            );
            let mean = beats.iter().map(|b| off(*b)).sum::<f32>() / beats.len() as f32;
            assert!(mean.abs() < 12., "{bpm}: {mean} ms off");
        }
        assert!(Ear::listen(&music(120., 20., 0.).0, RATE, &|| false).is_none());
        let silence = Ear::listen(&vec![0.; 200_000], RATE, &|| true).unwrap();
        assert!(silence.chart().1.is_empty());
    }
    #[test]
    fn a_few_taps_give_the_whole_track() {
        let (sound, beats) = music(104., 50., 0.7);
        let ear = Ear::listen(&sound, RATE, &|| true).unwrap();
        // A hand that is up to 30 ms off.
        let slip = [20., -30., 5., 25., -15., 10.];
        let taps: Vec<u32> = (0..6).map(|i| (beats[8 + i] + slip[i]) as u32).collect();
        let (bpm, hits) = ear.follow(&taps).unwrap();
        assert!((bpm - 104.).abs() < 0.4, "{bpm}");
        let near = |b: &f32| hits.iter().any(|h| (h.ms as f32 - b).abs() < 25.);
        let good = beats.iter().filter(|b| near(b)).count();
        assert!(good * 100 > beats.len() * 93, "{good} of {}", beats.len());
        assert!(ear.follow(&taps[..3]).is_none());
        assert!(ear.follow(&[5, 6, 7, 8]).is_none());
    }
    #[test]
    fn a_rhythm_from_a_file_is_not_trusted() {
        let of = |id: &str, url: &str| crate::Track {
            id: id.into(),
            title: "Night Bus".into(),
            artist: "Fixture".into(),
            seconds: Some(60),
            cover_url: Some("https://evil.example/a.jpg".into()),
            source: crate::Source::SoundCloud(url.into()),
            facts: Default::default(),
        };
        let good = Chart {
            hits: (1..9).map(|i| hit(i * 500)).collect(),
            shared: "somebody".into(),
            of: Some(Box::new(of(
                "soundcloud:tracks:7",
                "https://soundcloud.com/a/b",
            ))),
            ..Chart::default()
        };
        let read = |c: &Chart| Chart::read(&serde_json::to_string(c).unwrap());
        let c = read(&good).unwrap();
        assert_eq!(
            (c.track.as_str(), c.title.as_str()),
            ("sc:soundcloud:tracks:7", "Night Bus")
        );
        assert!(c.shared.is_empty() && c.of.unwrap().cover_url.is_none());
        for (id, url) in [
            ("soundcloud:tracks:7/../x", "https://soundcloud.com/a/b"),
            ("soundcloud:tracks:7", "https://evil.example/a/b"),
        ] {
            let of = Some(Box::new(of(id, url)));
            assert!(read(&Chart { of, ..good.clone() }).is_none());
        }
        let mut turned = good.clone();
        turned.hits.reverse();
        assert!(read(&turned).is_none() && Chart::read("[]").is_none());
        assert!(read(&Chart { of: None, ..good }).is_none());
    }
    #[test]
    fn keys_pressed_together_are_one_hit() {
        let h = recorded(&[(1000, 90), (1012, 88), (1015, 90), (1400, 1), (1020, 1)]);
        assert_eq!(h.len(), 2);
        assert_eq!((h[0].ms, h[0].keys, h[1].keys), (1000, 3, 1));
    }
    #[test]
    fn harder_levels_have_more_and_stay_on_the_field() {
        let hits: Vec<Hit> = (0..400)
            .map(|i| Hit {
                ms: 500 + i * 130,
                force: if i % 4 == 0 { 90 } else { 40 },
                keys: if i % 16 == 0 { 4 } else { 1 },
            })
            .collect();
        let mut last = (0, 0.);
        for level in Level::ALL {
            let more = pick(&hits, level, 15_000. / 130.);
            let c = lay(&more, level, 7);
            assert_eq!(c, lay(&more, level, 7));
            assert!(c.windows(2).all(|w| w[1].ms - w[0].ms >= level.gap()));
            for x in &c {
                assert!(
                    (0. ..=WIDE).contains(&x.x) && (0. ..=HIGH).contains(&x.y),
                    "{x:?}"
                );
            }
            let s = stars(&Round::new(c.clone(), level));
            assert!(
                c.len() >= last.0 && s >= last.1,
                "{level:?}: {} {s}",
                c.len()
            );
            last = (c.len(), s);
        }
        assert!(last.1 >= 8.5, "{}", last.1);
        assert_eq!(
            lay(&hits, Level::Easy, 1).iter().map(|c| c.keys).max(),
            Some(1)
        );
        assert_eq!(
            lay(&hits, Level::Insane, 1).iter().map(|c| c.keys).max(),
            Some(4)
        );
    }
    #[test]
    fn presses_are_judged() {
        let mut c = lay(
            &[hit(1000), hit(2000), hit(3000), hit(4000)],
            Level::Normal,
            3,
        );
        c[2].keys = 2;
        let at = c.clone();
        let mut r = Round::new(c, Level::Normal);
        assert_eq!(r.press(700, 1, at[0].x, at[0].y), None, "far too early");
        assert_eq!(r.press(1010, 1, at[0].x + 200., at[0].y), None, "beside it");
        assert_eq!(
            r.press(1010, 1, at[0].x, at[0].y),
            Some((0, Some(Grade::Great)))
        );
        assert_eq!(r.press(1020, 1, at[0].x, at[0].y), None, "only once");
        assert!(r.pass(2100).is_empty());
        assert_eq!(r.pass(2200), vec![1]);
        assert_eq!((r.combo, r.counts), (0, [1, 0, 0, 1]));
        // Two different keys, the same one twice is not enough.
        assert_eq!(r.press(2990, 1, at[2].x, at[2].y), Some((2, None)));
        assert_eq!(r.press(3000, 1, at[2].x, at[2].y), None);
        assert_eq!(
            r.press(3070, 2, at[2].x, at[2].y),
            Some((2, Some(Grade::Good)))
        );
        assert!(!r.over());
        assert_eq!(
            r.press(3880, 2, at[3].x, at[3].y),
            Some((3, Some(Grade::Late)))
        );
        assert!(r.over());
        assert!((r.accuracy() - 450. / 1200.).abs() < 0.001);
        assert_eq!((r.rank(), r.longest, r.slip()), ("D", 2, None));
    }
    /// What SoundCloud would draw: 1800 columns, the loudest moment of each.
    fn picture(sound: &[f32]) -> Vec<u8> {
        let wide = sound.len() as f32 / 1800.;
        let column = |i: usize| {
            let part = &sound[(i as f32 * wide) as usize..((i + 1) as f32 * wide) as usize];
            (part.iter().fold(0f32, |a, v| a.max(v.abs())) * 200.).min(255.) as u8
        };
        (0..1800).map(column).collect()
    }
    #[test]
    fn a_picture_of_the_loudness_is_enough_for_a_steady_beat() {
        for (bpm, start) in [(128., 0.41), (93., 1.3), (140., 0.2)] {
            let (sound, beats) = music(bpm, 180., start);
            let wave = picture(&sound);
            let slip = [20., -30., 5., 25., -15., 10., -20., 15.];
            let taps: Vec<u32> = (0..8).map(|i| (beats[20 + i] + slip[i]) as u32).collect();
            let off = |hits: &[Hit], b: f32| {
                let near = hits.iter().map(|h| h.ms as f32 - b);
                near.min_by(|x, y| x.abs().total_cmp(&y.abs())).unwrap()
            };
            for w in [Some(&wave[..]), None] {
                let (found, hits) = steady(&taps, 180_000, w).unwrap();
                assert!((found - bpm).abs() < 0.15, "{bpm}: {found}");
                let far = beats
                    .iter()
                    .map(|b| off(&hits, *b).abs())
                    .fold(0., f32::max);
                assert!(
                    far < 60.,
                    "{bpm}: {far} ms at worst, picture {}",
                    w.is_some()
                );
            }
            let (found, hits) = Ear::guess(&wave, 180_000, None);
            let same = [1., 2., 0.5].iter().any(|k| (found * k - bpm).abs() < 0.3);
            let mean = beats.iter().map(|b| off(&hits, *b)).sum::<f32>() / beats.len() as f32;
            eprintln!("{bpm}: {found}, {mean} ms");
            assert!(same && mean.abs() < 45., "{bpm}: {found}, {mean} ms off");
        }
        // One beat off, as SoundCloud often says it.
        let (sound, _) = music(130., 120., 0.3);
        assert_eq!(Ear::guess(&picture(&sound), 120_000, Some(131)).0, 130.);
        assert!(steady(&[5, 6, 7, 8], 1000, None).is_none());
        // Where the music rests nothing is to be hit.
        let mut wave = vec![200u8; 1800];
        wave[900..].fill(0);
        let hits = grid(0., 500., 180_000, Some(&wave));
        assert!(hits.last().unwrap().ms < 92_000 && hits.len() > 170);
    }
    #[test]
    fn a_knock_is_short_and_not_loud() {
        for kit in [
            Kit::Keys,
            Kit::Soft,
            Kit::Wood,
            Kit::Red,
            Kit::Blue,
            Kit::Brown,
            Kit::Black,
        ] {
            for (g, key) in [(0, 90), (1, 88), (2, 1), (3, 2)] {
                let k = knock(44_100, g, kit, key);
                assert!(k.len() < 8000 && k[0].abs() < 0.01);
                assert!(k.iter().all(|v| v.abs() < 0.95) && k.last().unwrap().abs() < 0.01);
                assert!(k.iter().any(|v| v.abs() > 0.1), "{kit:?} {g} is silent");
            }
        }
        assert_ne!(
            knock(44_100, 0, Kit::Keys, 90),
            knock(44_100, 0, Kit::Keys, 88)
        );
    }
    /// The same numbers are in server.test.mjs.
    #[test]
    fn circles_between_the_hits() {
        let hit = |(ms, force)| Hit { ms, force, keys: 1 };
        let hits = [(1000, 80), (1481, 40), (1721, 60), (6000, 80)].map(hit);
        let at =
            |level| -> Vec<u32> { between(&hits, level, 125.1).iter().map(|h| h.ms).collect() };
        assert_eq!(
            at(Level::Master),
            [1000, 1120, 1240, 1360, 1481, 1601, 1721, 6000]
        );
        let most = [
            1000, 1060, 1120, 1180, 1240, 1300, 1360, 1420, 1481, 1541, 1601, 1661, 1721, 6000,
        ];
        assert_eq!(at(Level::Beyond), most);
        assert_eq!(between(&hits, Level::Beyond, 0.), hits);
    }
    /// Snares on two and four, kicks on one and three, cymbals on every half.
    #[test]
    fn easy_levels_follow_the_drums() {
        let hits: Vec<Hit> = (0..480)
            .map(|i| Hit {
                ms: 1000 + i * 250,
                force: [84, 50, 94, 50][i as usize % 4],
                keys: 1,
            })
            .collect();
        let on = |level, force| {
            let all = pick(&hits, level, 120.);
            (all.len(), all.iter().all(|h| h.force >= force))
        };
        assert!(
            matches!(on(Level::Easy, 80), (230..=241, true)),
            "{:?}",
            on(Level::Easy, 80)
        );
        assert!(on(Level::Insane, 0).0 > 400);
        // A quiet part is played sparsely, not filled up.
        let rest = [1000, 1500, 9000, 17_000].map(|ms| Hit {
            ms,
            force: 20,
            keys: 1,
        });
        assert_eq!(pick(&rest, Level::Hard, 120.).len(), 4);
    }
    #[test]
    fn what_was_chosen_stays() {
        let mut s = Settings::default();
        assert_eq!(s.worn(), [FIRST_SKIN; 4]);
        s.kit = Kit::Blue;
        assert_eq!(s.worn(), [FIRST_SKIN, FIRST_SKIN, GLASS, FIRST_SKIN]);
        s.skins[0] = "one".into();
        assert_eq!(s.worn(), ["one", GLASS, GLASS, GLASS]);
    }
}
