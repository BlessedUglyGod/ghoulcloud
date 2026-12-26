//! What a press leaves behind: the paw, letters, or the listener's own picture. No IO here: the
//! choice, and how a flat shape becomes one that can be cut out of glass.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Paw,
    Cloud,
    Letters,
    Picture,
}
/// The hand the letters are written in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hand {
    #[default]
    Round,
    Poster,
    Pen,
    Book,
    Comic,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    pub kind: Kind,
    pub letters: String,
    pub hand: Hand,
    /// Only the edge of the letters.
    pub hollow: bool,
    /// Counts the pictures that were chosen, the file has always the same name.
    pub picture: u32,
}
impl Default for Mark {
    fn default() -> Self {
        Self {
            kind: Kind::Paw,
            letters: "Z".into(),
            hand: Hand::Round,
            hollow: false,
            picture: 0,
        }
    }
}
impl Mark {
    /// More would be too small to read on a print.
    pub const MOST: usize = 3;
    pub fn shown(&self) -> String {
        let shown = self.letters.chars().filter(|c| !c.is_whitespace());
        shown.take(Self::MOST).collect()
    }
}

/// Points along one side of a flat shape, and of the finished one.
pub const FLAT: usize = 256;
pub const SIDE: usize = 128;
/// How much of the plane the shape covers, when the mark itself is 1 wide.
pub const SPAN: f32 = 1.3;
/// For every point the color of the shape there, and how far its edge is: less than zero inside.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub points: Vec<[f32; 4]>,
    /// In its own colors, not in the color of the paws.
    pub colored: bool,
}
/// A plain cloud, as a flat shape.
pub fn cloud() -> Vec<u8> {
    let mut flat = vec![255u8; FLAT * FLAT * 4];
    for (i, p) in flat.chunks_exact_mut(4).enumerate() {
        let at = |v: usize| ((v as f32 + 0.5) / FLAT as f32 - 0.5) * SPAN;
        let (x, y) = (at(i % FLAT), at(i / FLAT));
        let ball = |cx: f32, cy: f32, r: f32| (x - cx).hypot(y - cy) < r;
        let foot = (-0.27..0.27).contains(&x) && (0.08..0.3).contains(&y);
        let there =
            foot || ball(-0.27, 0.1, 0.2) || ball(-0.04, -0.05, 0.28) || ball(0.27, 0.08, 0.22);
        p[3] = if there { 255 } else { 0 };
    }
    flat
}
/// The picture of the program, SIZE by SIZE: the shape in grey glass on a black tile.
pub const ICON: usize = 256;
pub fn icon(shape: &Shape) -> Vec<u8> {
    // Between the points of the shape. `p` is 0 in the middle, the shape reaches from -0.5 to 0.5.
    let edge = |x: f32, y: f32| {
        let at = |v: f32| ((v / SPAN + 0.5) * SIDE as f32).clamp(0., SIDE as f32 - 1.001);
        let (x, y) = (at(x), at(y));
        let (i, j) = (x as usize, y as usize);
        let (u, v) = (x.fract(), y.fract());
        let d = |i: usize, j: usize| shape.points[j * SIDE + i][3];
        (d(i, j) * (1. - u) + d(i + 1, j) * u) * (1. - v)
            + (d(i, j + 1) * (1. - u) + d(i + 1, j + 1) * u) * v
    };
    let mut out = Vec::with_capacity(ICON * ICON * 4);
    for j in 0..ICON {
        for i in 0..ICON {
            let at = |v: usize| (v as f32 + 0.5) / ICON as f32 - 0.5;
            let (x, y) = (at(i), at(j));
            // The tile: how far its round edge is.
            let (half, round) = (0.49, 0.2);
            let (qx, qy) = (x.abs() - half + round, y.abs() - half + round);
            let tile = qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - round;
            let there = (0.5 - tile * ICON as f32).clamp(0., 1.);
            let line = (1. - (tile + 0.008).abs() / 0.008).clamp(0., 1.) * (0.35 - y * 0.5);
            let mut c = 0.045 + 0.05 * (0.5 - y) + line * 0.4;
            let (px, py) = (x / 0.82, y / 0.82);
            let d = edge(px, py);
            let inside = (0.5 - d * 0.82 * ICON as f32).clamp(0., 1.);
            if inside > 0. {
                let e = 0.012;
                let (nx, ny) = (
                    edge(px + e, py) - edge(px - e, py),
                    edge(px, py + e) - edge(px, py - e),
                );
                let long = nx.hypot(ny).max(1e-5);
                let sun = -(nx * 0.6 + ny * 0.8) / long;
                let s = 1. - (-d / 0.09).clamp(0., 1.);
                let rim = s * s * (0.1 + 0.9 * sun.max(0.).powi(2))
                    + s * s * s * 0.5 * (-sun).max(0.).powi(2);
                let grey = 0.7 - 0.24 * py + rim * 0.3;
                c += (grey.min(1.) - c) * inside;
            }
            let v = (c.clamp(0., 1.) * 255.) as u8;
            out.extend([
                v,
                v,
                (c * 1.03 * 255.).min(255.) as u8,
                (there * 255.) as u8,
            ]);
        }
    }
    out
}
/// An .ico file out of finished PNG pictures, each with its side.
pub fn ico(parts: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0, 0, 1, 0, parts.len() as u8, 0];
    let mut at = 6 + 16 * parts.len() as u32;
    for (n, png) in parts {
        // 256 is written as 0.
        out.extend([*n as u8, *n as u8, 0, 0, 1, 0, 32, 0]);
        out.extend((png.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        at += png.len() as u32;
    }
    parts.iter().for_each(|(_, png)| out.extend(png));
    out
}
/// `flat` holds FLAT by FLAT points, red, green, blue and how much is there.
pub fn cut(flat: &[u8], hollow: bool, colored: bool) -> Shape {
    const REACH: i32 = 28;
    let n = FLAT as i32;
    let at = |x: i32, y: i32| {
        let i = ((y * n + x) * 4) as usize;
        if x < 0 || y < 0 || x >= n || y >= n {
            [0; 4]
        } else {
            [flat[i], flat[i + 1], flat[i + 2], flat[i + 3]]
        }
    };
    let unit = SPAN / FLAT as f32;
    let mut points = Vec::with_capacity(SIDE * SIDE);
    for y in 0..SIDE as i32 {
        for x in 0..SIDE as i32 {
            let (cx, cy) = (x * 2, y * 2);
            let here = at(cx, cy);
            let inside = here[3] > 127;
            // The nearest point on the other side of the edge, and the color to go on with.
            let (mut near, mut color) = (REACH * REACH, here);
            for dy in -REACH..=REACH {
                for dx in -REACH..=REACH {
                    let far = dx * dx + dy * dy;
                    if far < near {
                        let other = at(cx + dx, cy + dy);
                        if (other[3] > 127) != inside {
                            near = far;
                            if !inside {
                                color = other;
                            }
                        }
                    }
                }
            }
            let far = ((near as f32).sqrt() - 0.5) * unit;
            let mut d = if inside { -far } else { far };
            if hollow {
                d = (d + 0.04).abs() - 0.04;
            }
            let [r, g, b] = [color[0], color[1], color[2]].map(|v| v as f32 / 255.);
            points.push([r, g, b, d]);
        }
    }
    Shape { points, colored }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_square_knows_its_edge() {
        let mut flat = vec![0u8; FLAT * FLAT * 4];
        for y in 64..192 {
            for x in 64..192 {
                flat[(y * FLAT + x) * 4..][..4].copy_from_slice(&[255, 0, 0, 255]);
            }
        }
        let s = cut(&flat, false, true);
        let at = |x: usize, y: usize| s.points[y * SIDE + x];
        assert!(at(64, 64)[3] < -0.1, "deep inside");
        assert!(at(2, 2)[3] > 0.1, "far outside");
        assert!(at(32, 64)[3].abs() < 0.01, "on the edge");
        assert_eq!(at(30, 64)[0], 1., "the color goes on past the edge");
        let ring = cut(&flat, true, false);
        assert!(ring.points[64 * SIDE + 64][3] > 0., "nothing in the middle");
        assert!(ring.points[64 * SIDE + 36][3] < 0., "the edge stays");
    }
    #[test]
    fn a_cloud_on_a_tile() {
        let s = cut(&cloud(), false, false);
        assert!(s.points[(SIDE / 2) * SIDE + SIDE / 2][3] < 0.);
        let i = icon(&s);
        let at = |x: usize, y: usize| i[(y * ICON + x) * 4];
        assert_eq!(i[3], 0, "round corners");
        assert!(at(128, 128) > 90 && at(128, 30) < 50, "light on dark");
    }
    #[test]
    fn letters_are_few() {
        let m = Mark {
            letters: " Z 1 2 3".into(),
            ..Mark::default()
        };
        assert_eq!(m.shown(), "Z12");
        let old: Mark = serde_json::from_str("{}").unwrap();
        assert_eq!(old, Mark::default());
    }
}
