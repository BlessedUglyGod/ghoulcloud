//! What a press leaves behind: the paw, letters, or the listener's own picture. No IO here: the
//! choice, and how a flat shape becomes one that can be cut out of glass.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Paw,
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
