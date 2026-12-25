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
}
impl Default for Paint {
    fn default() -> Self {
        Self {
            on: false,
            a: [168, 85, 247],
            b: [34, 211, 238],
            two: true,
            motion: Motion::Still,
            speed: 2,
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
/// bg, sidebar, card, deep, rim, text, soft, accent, hot, on, glow
pub type Glass = [Rgb; 11];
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
];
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
    pub fn glass(&self, seconds: f64, calm: bool) -> Glass {
        let (a, b) = self.colors(seconds, calm);
        let (mut out, other) = (glass(a), glass(b));
        out[8] = other[8];
        out[10] = other[10];
        // Words on a button must be readable at both ends of its gradient. While colors flow the
        // words stay dark: jumping between dark and light would blink.
        let dark = to_rgb([to_hsv(a)[0], 0.9, 0.16]);
        let pale = [255, 252, 253];
        let worst = |c: Rgb| contrast(c, out[7]).min(contrast(c, out[8]));
        let on = if self.moves() || worst(dark) >= worst(pale) {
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
        out
    }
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
    fn flowing_colors_are_smooth_and_come_around() {
        for motion in [Motion::Shimmer, Motion::Rainbow] {
            for two in [true, false] {
                let p = Paint {
                    on: true,
                    motion,
                    two,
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
