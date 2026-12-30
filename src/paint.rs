//! The listener's own glass: any color, two colors, or colors that flow. Pure arithmetic.
use serde::{Deserialize, Serialize};

pub type Rgb = [u8; 3];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Motion {
    #[default]
    Still,
    /// Back and forth between the two own colors.
    Shimmer,
    /// The whole circle, like RGB lighting.
    Rainbow,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Paint {
    pub on: bool,
    pub a: Rgb,
    pub b: Rgb,
    pub two: bool,
    pub motion: Motion,
    /// 1 slow to 5 fast.
    pub speed: u8,
    /// Set by hand. None: they follow from the rest, and stay readable.
    pub ground: Option<Rgb>,
    pub panel: Option<Rgb>,
    pub words: Option<Rgb>,
    pub faint: Option<Rgb>,
    pub paws: Option<Rgb>,
}
impl Default for Paint {
    fn default() -> Self {
        Self {
            on: false,
            a: [0xB4, 0xB6, 0xBD],
            b: [0x6E, 0x70, 0x78],
            two: false,
            motion: Motion::Still,
            speed: 2,
            ground: None,
            panel: None,
            words: None,
            faint: None,
            paws: None,
        }
    }
}
fn to_hsv(c: Rgb) -> [f32; 3] {
    let [r, g, b] = c.map(|v| v as f32 / 255.);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let h = if d == 0. {
        0.
    } else if max == r {
        ((g - b) / d).rem_euclid(6.) / 6.
    } else if max == g {
        ((b - r) / d + 2.) / 6.
    } else {
        ((r - g) / d + 4.) / 6.
    };
    [h, if max == 0. { 0. } else { d / max }, max]
}
fn to_rgb([h, s, v]: [f32; 3]) -> Rgb {
    let f = |n: f32| {
        let k = (n + h.rem_euclid(1.) * 6.).rem_euclid(6.);
        ((v - v * s * k.min(4. - k).clamp(0., 1.)) * 255.).round() as u8
    };
    [f(5.), f(3.), f(1.)]
}
/// The short way around the color circle.
fn between(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let (mut x, mut y) = (to_hsv(a), to_hsv(b));
    // Grey has no hue of its own: take the other one's.
    if x[1] < 0.02 {
        x[0] = y[0];
    }
    if y[1] < 0.02 {
        y[0] = x[0];
    }
    let turn = (y[0] - x[0] + 0.5).rem_euclid(1.) - 0.5;
    to_rgb([
        x[0] + turn * t,
        x[1] + (y[1] - x[1]) * t,
        x[2] + (y[2] - x[2]) * t,
    ])
}
fn light(c: Rgb) -> f32 {
    let l = c.map(|v| {
        let v = v as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]
}
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
/// bg, sidebar, card, deep, rim, text, soft, accent, hot, on, glow, paws
pub type Glass = [Rgb; 12];
const PINK: Glass = [
    [0x09, 0x05, 0x0D],
    [0x16, 0x0D, 0x18],
    [0x24, 0x19, 0x25],
    [0x49, 0x15, 0x30],
    [0x98, 0x49, 0x69],
    [0xFF, 0xF1, 0xF8],
    [0xD9, 0xAF, 0xC9],
    [0xFF, 0xA8, 0xD0],
    [0xF8, 0x5A, 0x9D],
    [0x31, 0x05, 0x1D],
    [0xF6, 0x3D, 0x86],
    [0xFF, 0xF1, 0xF8],
];
/// Black glass with grey on it: what a color without a hue leads to.
const BLACK: Glass = [
    [0x07, 0x07, 0x08],
    [0x10, 0x10, 0x12],
    [0x19, 0x19, 0x1C],
    [0x22, 0x22, 0x26],
    [0x5A, 0x5B, 0x62],
    [0xD6, 0xD6, 0xDB],
    [0x9C, 0x9D, 0xA5],
    [0xB4, 0xB6, 0xBD],
    [0x8E, 0x90, 0x98],
    [0x0B, 0x0B, 0x0D],
    [0x6E, 0x70, 0x78],
    [0x8E, 0x90, 0x98],
];
fn blend(a: Rgb, b: Rgb, k: f32) -> Rgb {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * k).round() as u8)
}
/// The end of the scale that reads better on this color.
fn away(from: Rgb) -> Rgb {
    if contrast([255; 3], from) >= contrast([0; 3], from) {
        [255; 3]
    } else {
        [0; 3]
    }
}
/// The color itself, or as little lighter or darker as it takes to be seen on both.
fn readable(c: Rgb, on: [Rgb; 2], need: f32) -> Rgb {
    let (to, mut k, mut out) = (away(on[1]), 0., c);
    while on.iter().any(|x| contrast(out, *x) < need) && k < 1. {
        k += 0.02;
        out = blend(c, to, k);
    }
    out
}
fn glass(c: Rgb) -> Glass {
    let [h, s, v] = to_hsv(c);
    let base = to_hsv(PINK[8]);
    let rich = (s / base[1]).clamp(0., 1.55);
    let bright = (0.62 + 0.38 * v / base[2]).min(1.);
    let mut out = PINK;
    for (i, o) in out.iter_mut().enumerate() {
        let [bh, bs, bv] = to_hsv(PINK[i]);
        // Buttons follow the brightness. The glass stays dark and the words stay light.
        let lit = if matches!(i, 7 | 8 | 10) { bright } else { 1. };
        *o = to_rgb([h + bh - base[0], (bs * rich).min(1.), bv * lit]);
    }
    let mut black = BLACK;
    black[7] = c;
    black[8] = blend(c, [0; 3], 0.22);
    black[10] = blend(c, [0; 3], 0.4);
    let hue = ((s - 0.06) / 0.3).clamp(0., 1.);
    for (o, b) in out.iter_mut().zip(black) {
        *o = blend(b, *o, hue);
    }
    out
}
impl Paint {
    pub fn moves(&self) -> bool {
        self.on && self.motion != Motion::Still
    }
    /// The two main colors at this moment. `calm` is for people who asked for less motion.
    pub fn colors(&self, seconds: f64, calm: bool) -> (Rgb, Rgb) {
        let period = [40., 24., 14., 8., 5.][self.speed.clamp(1, 5) as usize - 1];
        let turn = (seconds / if calm { period * 4. } else { period }).fract() as f32;
        let b = if self.two { self.b } else { self.a };
        match self.motion {
            Motion::Still => (self.a, b),
            Motion::Shimmer => {
                let b = if self.two {
                    self.b
                } else {
                    let [h, s, v] = to_hsv(self.a);
                    to_rgb([h + 0.12, s, v])
                };
                let k = 0.5 - 0.5 * (turn * std::f32::consts::TAU).cos();
                (between(self.a, b, k), between(b, self.a, k))
            }
            Motion::Rainbow => (to_rgb([turn, 0.62, 1.]), to_rgb([turn + 0.17, 0.62, 1.])),
        }
    }
    fn by_hand(&self, out: &mut Glass) {
        if self.ground.is_some() || self.panel.is_some() {
            let bg = self.ground.unwrap_or(out[0]);
            let mut panel = self.panel.unwrap_or(blend(bg, away(bg), 0.07));
            // The same words lie on both, so both are dark or both are light.
            for _ in 0..12 {
                if away(panel) != away(bg) {
                    panel = blend(panel, bg, 0.1);
                }
            }
            // Rounding may stop a little short of it.
            if away(panel) != away(bg) {
                panel = bg;
            }
            let to = away(panel);
            out[0] = bg;
            out[1] = blend(bg, panel, 0.5);
            out[2] = panel;
            out[3] = blend(panel, to, 0.05);
            out[4] = blend(panel, to, 0.32);
            out[5] = readable(blend(panel, to, 0.84), [bg, panel], 4.5);
            out[6] = readable(blend(panel, to, 0.58), [bg, panel], 4.5);
            out[11] = blend(panel, to, 0.5);
        }
        let on = [out[0], out[2]];
        if let Some(c) = self.words {
            out[5] = readable(c, on, 3.);
            out[6] = readable(blend(out[5], out[2], 0.32), on, 3.);
        }
        if let Some(c) = self.faint {
            out[6] = readable(c, on, 3.);
        }
        if let Some(c) = self.paws {
            out[11] = c;
        }
        for i in [7, 8] {
            out[i] = readable(out[i], on, 2.4);
        }
    }
    pub fn glass(&self, seconds: f64, calm: bool) -> Glass {
        let (a, b) = self.colors(seconds, calm);
        let (mut out, other) = (glass(a), glass(b));
        out[8] = other[8];
        out[10] = other[10];
        self.by_hand(&mut out);
        buttons(&mut out, a, self.moves());
        out
    }
}
/// Words on a button must be readable at both ends of its gradient. While colors flow the words
/// stay dark: jumping between dark and light would blink.
fn buttons(out: &mut Glass, a: Rgb, flows: bool) {
    let [hue, rich, _] = to_hsv(a);
    let dark = to_rgb([hue, (rich * 2.).min(0.9), 0.16]);
    let pale = [255, 252, 253];
    let worst = |c: Rgb| contrast(c, out[7]).min(contrast(c, out[8]));
    let on = if flows || worst(dark) >= worst(pale) {
        dark
    } else {
        pale
    };
    let away = if on == dark { 255. } else { 0. };
    for (i, need) in [(7, 4.6), (8, 3.6)] {
        let from = out[i];
        let mut k = 0.;
        while contrast(on, out[i]) < need && k < 1. {
            k += 0.02;
            out[i] = from.map(|v| (v as f32 + (away - v as f32) * k).round() as u8);
        }
    }
    out[9] = on;
}
/// Colors from the cover of what plays. Everything that is false keeps the listener's own color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Adapt {
    pub on: bool,
    /// The second color of the cover as well, on bright buttons.
    pub gradient: bool,
    pub accent: bool,
    pub ground: bool,
    pub panel: bool,
    pub words: bool,
    pub faint: bool,
    pub paws: bool,
    /// The parts of the window that follow the cover.
    pub left: bool,
    pub middle: bool,
    pub right: bool,
    pub player: bool,
}
impl Default for Adapt {
    fn default() -> Self {
        Self {
            on: false,
            gradient: false,
            accent: true,
            ground: true,
            panel: true,
            words: true,
            faint: true,
            paws: true,
            left: true,
            middle: true,
            right: true,
            player: true,
        }
    }
}
/// The color a cover is remembered by, and another one that goes with it. A cover with many colors
/// has one of them win: the desk would turn into a fair otherwise.
pub fn tints(points: impl Iterator<Item = Rgb>) -> [Rgb; 2] {
    const BINS: usize = 24;
    let mut bins = [[0f32; 5]; BINS];
    let (mut all, mut grey) = (0f32, 0f32);
    for c in points {
        let [h, s, v] = to_hsv(c);
        all += 1.;
        grey += v;
        if s < 0.18 || v < 0.16 {
            continue;
        }
        // Vivid counts more than large, but not by far.
        let w = s * s * v;
        let b = &mut bins[((h * BINS as f32) as usize).min(BINS - 1)];
        for (o, x) in b.iter_mut().zip(c) {
            *o += x as f32 * w;
        }
        b[3] += w;
        b[4] += 1.;
    }
    let near = |i: usize| {
        let mut out = [0f32; 5];
        for (d, k) in [(BINS - 1, 0.6), (0, 1.), (1, 0.6)] {
            for (o, x) in out.iter_mut().zip(bins[(i + d) % BINS]) {
                *o += x * k;
            }
        }
        out
    };
    let color = |b: [f32; 5]| -> Rgb { std::array::from_fn(|i| (b[i] / b[3]).round() as u8) };
    let best = |ok: &dyn Fn(usize) -> bool| {
        let all = (0..BINS).filter(|i| ok(*i)).map(|i| (i, near(i)));
        all.max_by(|a, b| a.1[3].total_cmp(&b.1[3]))
    };
    let some = best(&|_| true).filter(|(_, b)| b[3] > 0. && b[4] > all * 0.02);
    let Some((i, main)) = some else {
        // Black and white: grey as light as the cover is.
        let v = (90. + 120. * grey / all.max(1.)) as u8;
        let dim = v / 2 + 20;
        return [[v; 3], [dim; 3]];
    };
    let far = |j: usize| (3..=BINS - 3).contains(&((j + BINS - i) % BINS));
    let first = color(main);
    let second = match best(&far) {
        Some((_, b)) if b[3] > main[3] * 0.12 => color(b),
        _ => {
            let [h, s, v] = to_hsv(first);
            to_rgb([h + 0.07, s, v * 0.85])
        }
    };
    [first, second]
}
impl Adapt {
    /// `own` gives the colors of everything that does not follow the cover.
    pub fn glass(&self, [main, second]: [Rgb; 2], own: &Paint, seconds: f64, calm: bool) -> Glass {
        let base = own.glass(seconds, calm);
        let mut out = glass(main);
        // More of the cover in the dark places than a color picked by hand gets.
        let [h, s, _] = to_hsv(main);
        if s > 0.1 {
            for (i, rich, v) in [(0, 0.75, 0.055), (1, 0.70, 0.105), (2, 0.62, 0.165)] {
                out[i] = to_rgb([h, s.min(0.9) * rich, v]);
            }
        }
        // The name of the track that plays is written in it, on light glass.
        out[7] = readable(out[7], [out[0], out[2]], 5.2);
        out[11] = blend(out[5], out[7], 0.5);
        if self.gradient {
            let other = glass(second);
            (out[8], out[10]) = (other[8], other[10]);
        }
        if !self.accent {
            out[7..=10].copy_from_slice(&base[7..=10]);
        }
        let pick = |follows: bool, i: usize| Some(if follows { out[i] } else { base[i] });
        let hand = Paint {
            ground: pick(self.ground, 0),
            panel: pick(self.panel, 2),
            words: pick(self.words, 5),
            faint: pick(self.faint, 6),
            paws: pick(self.paws, 11),
            ..Paint::default()
        };
        let rim = out[4];
        hand.by_hand(&mut out);
        if self.panel {
            // By hand the edges are grey. Here they shine in the color of the cover.
            out[4] = rim;
        }
        // Words chosen for another ground may be too dim on this one.
        for (i, need) in [(5, 7.), (6, 4.5)] {
            out[i] = readable(out[i], [out[0], out[2]], need);
        }
        buttons(
            &mut out,
            if self.accent { main } else { own.a },
            own.moves() && !self.accent,
        );
        out
    }
}
/// From one set of colors to the next, a part of the way.
pub fn toward(from: &Glass, to: &Glass, part: f32) -> Glass {
    std::array::from_fn(|i| blend(from[i], to[i], part))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_original_pink_comes_back() {
        let g = glass(PINK[8]);
        for (a, b) in g.iter().zip(&PINK) {
            for i in 0..3 {
                assert!((a[i] as i32 - b[i] as i32).abs() <= 2, "{a:?} {b:?}");
            }
        }
    }
    #[test]
    fn every_color_stays_readable() {
        for r in (0..=255).step_by(51) {
            for g in (0..=255).step_by(51) {
                for b in (0..=255).step_by(51) {
                    for motion in [Motion::Still, Motion::Shimmer] {
                        let p = Paint {
                            on: true,
                            motion,
                            a: [r as u8, g as u8, b as u8],
                            b: [b as u8, r as u8, g as u8],
                            ..Paint::default()
                        };
                        let v = p.glass(0., false);
                        assert!(contrast(v[5], v[2]) > 10., "words on glass {p:?}");
                        assert!(contrast(v[6], v[2]) > 4.5, "small words on glass {p:?}");
                        assert!(contrast(v[9], v[7]) > 4.5, "button, light end {p:?}");
                        assert!(contrast(v[9], v[8]) > 3., "button, dark end {p:?}");
                    }
                }
            }
        }
    }
    #[test]
    fn a_cover_gives_one_color() {
        let red = [226, 38, 20];
        let cover = |parts: &[(Rgb, usize)]| {
            let all: Vec<Rgb> = parts.iter().flat_map(|(c, n)| vec![*c; *n]).collect();
            tints(all.into_iter())
        };
        let hue = |c: Rgb| to_hsv(c)[0];
        let [c, _] = cover(&[(red, 700), ([240, 200, 170], 200), ([10, 8, 8], 100)]);
        assert!((0..3).all(|i| c[i].abs_diff(red[i]) < 6), "{c:?}");
        // Many colors: the winner is one of them and not their mud.
        let [a, b] = cover(&[
            ([30, 60, 220], 300),
            ([240, 220, 30], 250),
            ([20, 200, 60], 200),
            ([128; 3], 250),
        ]);
        assert!(
            (hue(a) - hue([30, 60, 220])).abs() < 0.05
                || (hue(a) - hue([240, 220, 30])).abs() < 0.05
        );
        assert!((hue(a) - hue(b)).abs() > 0.1);
        // Black and white, with a speck of red that nobody sees.
        let [g, _] = cover(&[([12; 3], 600), ([230; 3], 395), (red, 5)]);
        assert!(g[0] == g[1] && g[1] == g[2] && g[0] > 90, "{g:?}");
        assert_eq!(cover(&[])[0][0], 90);
    }
    #[test]
    fn colors_of_a_cover_stay_readable() {
        for r in (0..=255).step_by(51) {
            for g in (0..=255).step_by(51) {
                for b in (0..=255).step_by(51) {
                    let main = [r as u8, g as u8, b as u8];
                    for bits in [0u8, 0b111111, 0b010101, 0b101010, 0b000010, 0b111101] {
                        let is = |n: u8| bits >> n & 1 == 1;
                        let a = Adapt {
                            on: true,
                            gradient: is(0),
                            accent: is(0),
                            ground: is(1),
                            panel: is(2),
                            words: is(3),
                            faint: is(4),
                            paws: is(5),
                            ..Adapt::default()
                        };
                        let own = Paint {
                            a: [b as u8, r as u8, g as u8],
                            ground: Some([255 - main[0], main[1], main[2]]),
                            ..Paint::default()
                        };
                        let v = a.glass([main, [main[2], main[0], main[1]]], &own, 0., false);
                        for on in [0, 2] {
                            assert!(contrast(v[5], v[on]) >= 4.4, "{a:?} {main:?}");
                            assert!(contrast(v[6], v[on]) >= 3.9, "{a:?} {main:?}");
                        }
                        assert!(contrast(v[9], v[7]) > 4.5 && contrast(v[9], v[8]) > 3.);
                        if !a.paws {
                            assert_eq!(v[11], own.glass(0., false)[11]);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn grey_makes_a_black_desk_with_grey_on_it() {
        let v = Paint::default().glass(0., false);
        for c in v {
            let (max, min) = (c.iter().max().unwrap(), c.iter().min().unwrap());
            assert!(
                max - min < 12 && *max < 230,
                "neither neon nor white: {c:?}"
            );
        }
        assert!(v[0].iter().all(|x| *x < 12));
    }
    #[test]
    fn colors_set_by_hand_stay_readable() {
        let some = [
            [0, 0, 0],
            [255, 255, 255],
            [128, 128, 128],
            [250, 230, 40],
            [20, 20, 90],
        ];
        for ground in some {
            for other in some {
                let p = Paint {
                    on: true,
                    ground: Some(ground),
                    ..Paint::default()
                };
                let v = p.glass(0., false);
                assert_eq!(v[0], ground);
                assert!(
                    contrast(v[5], v[0]).min(contrast(v[5], v[2])) >= 4.4,
                    "{p:?}"
                );
                let p = Paint {
                    panel: Some(other),
                    words: Some(other),
                    faint: Some(ground),
                    paws: Some(other),
                    ..p
                };
                let v = p.glass(0., false);
                for i in [5, 6] {
                    assert!(
                        contrast(v[i], v[0]).min(contrast(v[i], v[2])) >= 2.9,
                        "{p:?}"
                    );
                }
                assert!(
                    contrast(v[9], v[7]) > 4.5 && contrast(v[9], v[8]) > 3.,
                    "{p:?}"
                );
                assert_eq!(v[11], other);
            }
        }
    }
    #[test]
    fn flowing_colors_are_smooth_and_come_around() {
        for motion in [Motion::Shimmer, Motion::Rainbow] {
            for two in [true, false] {
                let p = Paint {
                    on: true,
                    motion,
                    two,
                    a: [168, 85, 247],
                    b: [34, 211, 238],
                    speed: 5,
                    ..Paint::default()
                };
                assert!(p.moves());
                assert_eq!(p.colors(0., false), p.colors(5., false));
                assert_ne!(p.colors(0., false), p.colors(2., false));
                for i in 0..150 {
                    let t = i as f64 / 15.;
                    let (x, y) = (p.colors(t, false).0, p.colors(t + 1. / 15., false).0);
                    for c in 0..3 {
                        assert!((x[c] as i32 - y[c] as i32).abs() < 24, "{motion:?} at {t}");
                    }
                }
            }
        }
        assert!(!Paint::default().moves());
    }
    #[test]
    fn colors_convert_both_ways() {
        for c in [[0, 0, 0], [255, 255, 255], [12, 200, 99], [250, 3, 77]] {
            assert_eq!(to_rgb(to_hsv(c)), c);
        }
    }
}
