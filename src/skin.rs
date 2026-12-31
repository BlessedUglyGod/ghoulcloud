//! Skins of OSU: which of their files the rhythm game needs, what skin.ini says, and the archive
//! they come in. Skins are other people's files, so nothing in them is trusted.
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek, SeekFrom};

/// No picture or sound of a skin needs more than this when it is unpacked.
const MOST: u64 = 20 << 20;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ini {
    pub name: String,
    pub author: String,
    /// The circles of one phrase have one color, the next phrase takes the next.
    pub combo: Vec<[u8; 3]>,
    /// How far the digits of a number lie over each other.
    pub overlap: f32,
    /// The rim of the circle covers the number.
    pub above: bool,
    pub prefix: String,
}
impl Default for Ini {
    fn default() -> Self {
        Self {
            name: String::new(),
            author: String::new(),
            combo: vec![],
            overlap: -2.,
            above: true,
            prefix: "default".into(),
        }
    }
}
impl Ini {
    pub fn read(text: &str) -> Self {
        let mut out = Self::default();
        let mut colors: Vec<(u8, [u8; 3])> = vec![];
        for line in text.trim_start_matches('\u{feff}').lines() {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.split("//").next().unwrap_or_default().trim();
            let short = || value.chars().filter(|c| !c.is_control()).take(80).collect();
            match key.trim().to_ascii_lowercase().as_str() {
                "name" if out.name.is_empty() => out.name = short(),
                "author" if out.author.is_empty() => out.author = short(),
                "hitcircleprefix" => out.prefix = value.replace('\\', "/").to_lowercase(),
                "hitcircleoverlap" => {
                    let n = value.parse::<f32>().ok().filter(|n| n.is_finite());
                    out.overlap = n.unwrap_or(-2.).clamp(-500., 500.);
                }
                // Both spellings are in use.
                "hitcircleoverlayabovenumber" | "hitcircleoverlayabovenumer" => {
                    out.above = value != "0";
                }
                k => {
                    let n = k.strip_prefix("combo").and_then(|n| n.parse::<u8>().ok());
                    let rgb: Vec<u8> = value
                        .split(',')
                        .map_while(|v| v.trim().parse().ok())
                        .collect();
                    if let (Some(n @ 1..=8), [r, g, b, ..]) = (n, &rgb[..]) {
                        colors.push((n, [*r, *g, *b]));
                    }
                }
            }
        }
        colors.sort_by_key(|c| c.0);
        out.combo = colors.into_iter().map(|c| c.1).collect();
        out
    }
}
const PICTURES: [&str; 9] = [
    "hitcircle",
    "hitcircleoverlay",
    "approachcircle",
    "cursor",
    "cursormiddle",
    "hit0",
    "hit50",
    "hit100",
    "hit300",
];
/// Our name for a file of a skin and how good a choice it is, 0 is the best.
fn part(name: &str, prefix: &str) -> Option<(String, u8)> {
    let (stem, ext) = name.rsplit_once('.')?;
    if matches!(ext, "wav" | "mp3" | "ogg") {
        let (ours, rank) = match stem {
            "normal-hitnormal" => ("hit", 0),
            "soft-hitnormal" => ("hit", 1),
            "drum-hitnormal" => ("hit", 2),
            "combobreak" => ("miss", 0),
            _ => return None,
        };
        return Some((ours.into(), rank));
    }
    if ext != "png" {
        return None;
    }
    let (stem, plain) = match stem.strip_suffix("@2x") {
        Some(s) => (s, 0),
        None => (stem, 1),
    };
    if let Some(n) = stem.strip_prefix(prefix).and_then(|s| s.strip_prefix('-')) {
        if n.len() == 1 && n.as_bytes()[0].is_ascii_digit() {
            return Some((format!("num-{n}"), plain));
        }
    }
    if PICTURES.contains(&stem) {
        return Some((stem.into(), plain));
    }
    // The first picture of a moving one stands for all of it.
    let first = stem.strip_suffix("-0").filter(|s| s.starts_with("hit"))?;
    PICTURES.contains(&first).then(|| (first.into(), plain + 2))
}
/// Of all files of a skin those the game needs: their number in the list and the name to keep
/// them under, with "@2x" for the fine ones.
pub fn pick(names: &[String], prefix: &str) -> Vec<(usize, String)> {
    let mut best: Vec<(String, u8, usize)> = vec![];
    for (i, name) in names.iter().enumerate() {
        let Some((ours, rank)) = part(name, prefix) else {
            continue;
        };
        match best.iter_mut().find(|b| b.0 == ours) {
            Some(b) if rank < b.1 => (b.1, b.2) = (rank, i),
            Some(_) => {}
            None => best.push((ours, rank, i)),
        }
    }
    let whole = |(ours, _, i): (String, u8, usize)| {
        let ext = names[i].rsplit_once('.').map_or("", |n| n.1);
        let fine = if names[i].contains("@2x.") { "@2x" } else { "" };
        (i, format!("{ours}{fine}.{ext}"))
    };
    best.into_iter().map(whole).collect()
}
/// Names as the rest compares them: small letters, "/", without the folder everything lies in.
pub fn tidy(names: Vec<String>) -> Vec<String> {
    let mut all: Vec<String> = names
        .iter()
        .map(|n| n.replace('\\', "/").to_lowercase())
        .collect();
    let top = all.iter().find_map(|n| n.strip_suffix("skin.ini"));
    let top = top.unwrap_or_default().to_owned();
    for n in &mut all {
        *n = n.strip_prefix(&top).unwrap_or_default().to_owned();
    }
    all
}
struct Entry {
    packed: bool,
    size: u64,
    at: u64,
}
/// Just enough of a zip archive to take single files out of it.
pub struct Zip<R> {
    from: R,
    pub names: Vec<String>,
    entries: Vec<Entry>,
}
fn num(b: &[u8], at: usize, n: usize) -> Option<u64> {
    let bytes = b.get(at..at.checked_add(n)?)?;
    Some(bytes.iter().rev().fold(0, |v, b| v << 8 | *b as u64))
}
impl<R: Read + Seek> Zip<R> {
    pub fn open(mut from: R) -> Option<Self> {
        let whole = from.seek(SeekFrom::End(0)).ok()?;
        let tail = whole.min(66_000);
        let end = Self::bytes(&mut from, whole - tail, tail)?;
        let at = end.windows(4).rposition(|w| w == b"PK\x05\x06")?;
        let (size, start) = (num(&end, at + 12, 4)?, num(&end, at + 16, 4)?);
        if size > 16 << 20 || start.checked_add(size)? > whole {
            return None;
        }
        let list = Self::bytes(&mut from, start, size)?;
        let (mut names, mut entries, mut at) = (vec![], vec![], 0);
        while list.get(at..at + 4) == Some(b"PK\x01\x02") && names.len() < 20_000 {
            let [flags, method] = [num(&list, at + 8, 2)?, num(&list, at + 10, 2)?];
            let long = num(&list, at + 28, 2)? as usize;
            let more = num(&list, at + 30, 2)? + num(&list, at + 32, 2)?;
            let name = list.get(at + 46..at + 46 + long)?;
            // Locked ones and rare ways of packing are left out.
            if flags & 1 == 0 && matches!(method, 0 | 8) {
                names.push(String::from_utf8_lossy(name).into_owned());
                entries.push(Entry {
                    packed: method == 8,
                    size: num(&list, at + 20, 4)?,
                    at: num(&list, at + 42, 4)?,
                });
            }
            at += 46 + long + more as usize;
        }
        Some(Self {
            from,
            names,
            entries,
        })
    }
    fn bytes(from: &mut R, at: u64, n: u64) -> Option<Vec<u8>> {
        from.seek(SeekFrom::Start(at)).ok()?;
        let mut out = vec![];
        from.take(n).read_to_end(&mut out).ok()?;
        (out.len() as u64 == n).then_some(out)
    }
    pub fn read(&mut self, i: usize) -> Option<Vec<u8>> {
        let e = self.entries.get(i).filter(|e| e.size <= MOST)?;
        let head = Self::bytes(&mut self.from, e.at, 30)?;
        if !head.starts_with(b"PK\x03\x04") {
            return None;
        }
        let from = e.at + 30 + num(&head, 26, 2)? + num(&head, 28, 2)?;
        let raw = Self::bytes(&mut self.from, from, e.size)?;
        if !e.packed {
            return Some(raw);
        }
        // A small file may unpack to anything: stop when it is too much.
        let mut out = vec![];
        let unpacked = flate2::read::DeflateDecoder::new(&raw[..]);
        unpacked.take(MOST + 1).read_to_end(&mut out).ok()?;
        (out.len() as u64 <= MOST).then_some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut out, mut list) = (vec![], vec![]);
        for (name, data) in files {
            let mut z = flate2::write::DeflateEncoder::new(vec![], Default::default());
            z.write_all(data).unwrap();
            let z = z.finish().unwrap();
            let at = out.len() as u32;
            let mut both = vec![20, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            both.extend((z.len() as u32).to_le_bytes());
            both.extend((data.len() as u32).to_le_bytes());
            both.extend([(name.len() as u16).to_le_bytes(), [0, 0]].concat());
            out.extend([b"PK\x03\x04", &both[..], name.as_bytes(), &z].concat());
            list.extend([b"PK\x01\x02\x14\0", &both[..], &[0; 10], &at.to_le_bytes()].concat());
            list.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend(&list);
        out.extend(b"PK\x05\x06\0\0\0\0\0\0\0\0");
        out.extend((list.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend([0, 0]);
        out
    }
    #[test]
    fn takes_what_the_game_needs_out_of_an_archive() {
        let bomb = vec![0u8; MOST as usize + 9];
        let file = zip(&[
            ("My Skin/skin.ini", b"[General]\nName: Night // mine\nAuthor: Fixture\n[Colours]\nCombo2: 1,2,3\nCombo1 : 255, 0,9\nCombo3: x\n[Fonts]\nHitCirclePrefix: fonts\\Dot\nHitCircleOverlap: 160"),
            ("My Skin/HitCircle.png", b"small"),
            ("My Skin/hitcircle@2x.png", b"fine"),
            ("My Skin/fonts/dot-1.png", b"one"),
            ("My Skin/default-1.png", b"not this"),
            ("My Skin/hit300-0.png", b"moves"),
            ("My Skin/soft-hitnormal.ogg", b"soft"),
            ("My Skin/normal-hitnormal.wav", b"click"),
            ("My Skin/cursor.png", &bomb),
            ("../../evil.png", b"out"),
        ]);
        let mut z = Zip::open(Cursor::new(&file)).unwrap();
        let names = tidy(z.names.clone());
        let ini = names.iter().position(|n| n == "skin.ini").unwrap();
        let ini = Ini::read(std::str::from_utf8(&z.read(ini).unwrap()).unwrap());
        assert_eq!(
            (ini.name.as_str(), ini.author.as_str(), ini.overlap),
            ("Night", "Fixture", 160.)
        );
        assert_eq!(ini.combo, [[255, 0, 9], [1, 2, 3]]);
        let mut got: Vec<(String, Option<Vec<u8>>)> = pick(&names, &ini.prefix)
            .into_iter()
            .map(|(i, n)| (n, z.read(i)))
            .collect();
        got.sort();
        let want: [(&str, Option<&[u8]>); 5] = [
            ("cursor.png", None),
            ("hit.wav", Some(b"click")),
            ("hit300.png", Some(b"moves")),
            ("hitcircle@2x.png", Some(b"fine")),
            ("num-1.png", Some(b"one")),
        ];
        let want = want.map(|(n, b)| (n.to_owned(), b.map(<[u8]>::to_vec)));
        assert_eq!(got, want);
    }
    #[test]
    fn broken_archives_do_no_harm() {
        let whole = zip(&[("hitcircle.png", b"abc"), ("skin.ini", b"Name: x")]);
        for cut in 0..whole.len() {
            for file in [whole[..cut].to_vec(), {
                let mut f = whole.clone();
                f[cut] ^= 0xFF;
                f
            }] {
                if let Some(mut z) = Zip::open(Cursor::new(file)) {
                    (0..z.names.len()).for_each(|i| drop(z.read(i)));
                }
            }
        }
    }
}
