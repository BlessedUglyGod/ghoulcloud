//! The rhythm game without a window or a sound card: finding the beats in a piece of music, laying
//! circles out for them, and judging the presses. Works on music files of the listener only.
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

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
    pub hits: Vec<Hit>,
    /// Best score for every level.
    pub best: [u32; 4],
    pub played: u32,
    /// Its name on the server, when it was shared or came from there.
    pub shared: String,
    /// Somebody else made it.
    pub by: String,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Level {
    Easy,
    #[default]
    Normal,
    Hard,
    Insane,
}
impl Level {
    pub const ALL: [Level; 4] = [Level::Easy, Level::Normal, Level::Hard, Level::Insane];
    /// The shortest time between two circles.
    fn gap(self) -> u32 {
        [520, 300, 170, 85][self as usize]
    }
    /// How long a circle is seen before its moment.
    pub fn approach(self) -> u32 {
        [1250, 950, 700, 520][self as usize]
    }
    pub fn radius(self) -> f32 {
        [46., 39., 33., 28.][self as usize]
    }
    /// How far the hand has to go, field points in a second.
    fn speed(self) -> f32 {
        [190., 330., 560., 800.][self as usize]
    }
    fn keys(self) -> u8 {
        [1, 1, 3, 8][self as usize]
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub level: Level,
    /// Milliseconds from the deck to the ear.
    pub lag: i32,
    pub sounds: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            level: Level::Normal,
            lag: 30,
            sounds: true,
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
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for _ in 0..4 {
        dice.roll();
    }
    let (mut x, mut y) = (WIDE * 0.5, HIGH * 0.5);
    let mut way = dice.roll() * TAU;
    let mut out: Vec<Circle> = vec![];
    let mut number = 0;
    for h in kept {
        let dt = out.last().map_or(1000, |c| h.ms - c.ms);
        number = if dt > 1400 || number == 8 {
            1
        } else {
            number + 1
        };
        if !out.is_empty() {
            let far = (level.speed() * dt as f32 / 1000.).clamp(r * 1.3, 250.);
            // A bend, mostly to one side, so the hand draws curves.
            way += (dice.roll() - 0.35) * 1.6;
            let mut best = (f32::MIN, x, y, way);
            for i in 0..12 {
                let w = way + i as f32 * TAU / 12.;
                let (nx, ny) = (x + far * w.cos(), y + far * w.sin());
                let edge = r + 4.;
                if !(edge..=WIDE - edge).contains(&nx) || !(edge..=HIGH - edge).contains(&ny) {
                    continue;
                }
                // Not over a circle that is still on the field.
                let near = out
                    .iter()
                    .rev()
                    .take_while(|c| c.ms + level.approach() > h.ms)
                    .map(|c| (c.x - nx).hypot(c.y - ny))
                    .fold(f32::MAX, f32::min);
                let turn = (i as f32).min(12. - i as f32);
                let good = -turn
                    - if near < r * 2.1 {
                        (r * 2.1 - near) * 0.3
                    } else {
                        0.
                    };
                if good > best.0 {
                    best = (good, nx, ny, w);
                }
            }
            if best.0 == f32::MIN {
                let to = (HIGH * 0.5 - y).atan2(WIDE * 0.5 - x);
                let far = far.min(120.);
                best = (0., x + far * to.cos(), y + far * to.sin(), to);
            }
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
pub fn stars(circles: &[Circle], level: Level) -> f32 {
    let mut hard: Vec<f32> = circles
        .windows(2)
        .map(|w| {
            let dt = (w[1].ms - w[0].ms).max(40) as f32;
            let far = (w[1].x - w[0].x).hypot(w[1].y - w[0].y) / level.radius();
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
            0..=48 => Grade::Great,
            49..=95 => Grade::Good,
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
    radius: f32,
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
            combo: 0,
            longest: 0,
            score: 0,
            counts: [0; 4],
            offs: vec![],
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
        let got: u32 = Level::ALL
            .iter()
            .enumerate()
            .map(|(i, _)| self.counts[i] * [300, 100, 50, 0][i])
            .sum();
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
pub struct Ear {
    pub flux: Vec<f32>,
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
            let mut all = 0.;
            for &(a, b, w) in &bands {
                let mut rise = 0.;
                for k in a..b {
                    let loud = (1. + 60. * (re[k] * re[k] + im[k] * im[k]).sqrt()).ln();
                    rise += (loud - last[k]).max(0.);
                    last[k] = loud;
                }
                all += w * rise / (b - a) as f32;
            }
            flux.push(all);
        }
        Some(Self { flux })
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
    /// Everything together: strong moments, pulled to the beat when there is one.
    pub fn chart(&self) -> (f32, Vec<Hit>) {
        let hits = self.peaks();
        let Some((bpm, first)) = self.tempo() else {
            return (0., hits);
        };
        let quarter = 60_000. / bpm / 4.;
        let grid = |ms: u32| {
            let n = ((ms as f32 - first) / quarter).round();
            (n as i64, first + n * quarter)
        };
        let near = |h: &Hit| (grid(h.ms).1 - h.ms as f32).abs() < 28.;
        let fits = hits.iter().filter(|h| near(h)).count();
        if fits * 100 < hits.len() * 60 {
            return (0., hits);
        }
        let mut out: Vec<Hit> = vec![];
        for h in hits {
            let (n, ms) = grid(h.ms);
            if !near(&h) && h.force < 45 {
                continue;
            }
            let mut h = h;
            if near(&h) {
                h.ms = ms.max(0.) as u32;
            }
            // On the beat it matters more.
            h.force = h.force.saturating_add(if n % 4 == 0 {
                25
            } else if n % 2 == 0 {
                10
            } else {
                0
            });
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
        let n = taps.len() as f32;
        // A straight line through the taps: its slope is the length of a beat.
        let (mx, my) = (
            (n - 1.) / 2.,
            taps.iter().map(|t| *t as f32).sum::<f32>() / n,
        );
        let (mut up, mut down) = (0., 0.);
        for (i, t) in taps.iter().enumerate() {
            up += (i as f32 - mx) * (*t as f32 - my);
            down += (i as f32 - mx).powi(2);
        }
        let beat = up / down;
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

/// A soft wooden knock for a hit. `grade` 0 is the brightest.
pub fn knock(rate: u32, grade: u8) -> Vec<f32> {
    let tone = [880., 660., 495., 140.][grade.min(3) as usize];
    let n = rate as usize * if grade == 3 { 9 } else { 7 } / 100;
    (0..n)
        .map(|i| {
            let t = i as f32 / rate as f32;
            let rise = (t * 1500.).min(1.);
            let body = (TAU * tone * t).sin() * (-t * 52.).exp();
            let air = (TAU * tone * 2.76 * t).sin() * (-t * 120.).exp() * 0.35;
            let end = 1. - i as f32 / n as f32;
            (body + air) * rise * end * 0.42 * (PI * 0.5).sin()
        })
        .collect()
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
            let c = lay(&hits, level, 7);
            assert_eq!(c, lay(&hits, level, 7));
            assert!(c.windows(2).all(|w| w[1].ms - w[0].ms >= level.gap()));
            for x in &c {
                assert!(
                    (0. ..=WIDE).contains(&x.x) && (0. ..=HIGH).contains(&x.y),
                    "{x:?}"
                );
            }
            let s = stars(&c, level);
            assert!(c.len() > last.0 && s > last.1, "{level:?}: {} {s}", c.len());
            last = (c.len(), s);
        }
        assert!((4. ..8.).contains(&last.1), "{}", last.1);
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
    #[test]
    fn a_knock_is_short_and_not_loud() {
        for g in 0..4 {
            let k = knock(44_100, g);
            assert!(k.len() < 4500 && k.iter().all(|v| v.abs() < 0.6));
            assert!(k.last().unwrap().abs() < 0.01 && k[0] == 0.);
        }
    }
}
