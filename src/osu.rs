//! Maps of OSU that lie on the listener's PC: reading them, making a small rhythm of one, and
//! telling which map belongs to which track. Only the text of a map is used, no sound, no picture.
use crate::rhythm::{Chart, Ear, Hit, Maker, HIGH, WIDE};
use serde::{Deserialize, Serialize};

/// What a list needs to know of a map.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Head {
    pub title: String,
    /// In its own letters, when they are not Latin.
    pub title_own: String,
    pub artist: String,
    pub artist_own: String,
    pub creator: String,
    pub version: String,
    pub set: u32,
    pub map: u32,
}
/// Where a rhythm came from and how its author has laid it out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Osu {
    pub set: u32,
    pub map: u32,
    pub creator: String,
    pub version: String,
    pub radius: f32,
    pub approach: u32,
    /// Later (or earlier) by so many milliseconds than in OSU: another file may begin elsewhere.
    pub shift: i32,
    /// Place of every hit and its number within the phrase.
    #[serde(with = "crate::rhythm::tight")]
    pub places: Vec<[i32; 3]>,
}
/// Levels of one map: the number of the set and its author. Maps that were never sent have no number.
pub fn same_set(a: (u32, &str), b: (u32, &str)) -> bool {
    a.0 == b.0 && (a.0 > 0 || a.1 == b.1)
}
#[derive(Clone, Debug, PartialEq)]
pub struct Beat {
    pub head: Head,
    pub chart: Chart,
    /// The last hit.
    pub end: u32,
}
fn short(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(120).collect()
}
impl Head {
    /// None for the other games of OSU: drums, fruits and piano.
    pub fn read(text: &str) -> Option<Self> {
        let mut h = Self::default();
        if !text
            .trim_start_matches('\u{feff}')
            .starts_with("osu file format")
        {
            return None;
        }
        for line in text.lines() {
            if line.starts_with("[HitObjects]") || line.starts_with("[Events]") {
                break;
            }
            let Some((key, v)) = line.split_once(':') else {
                continue;
            };
            let v = v.trim();
            match key.trim() {
                "Mode" if v != "0" => return None,
                "Title" => h.title = short(v),
                "TitleUnicode" => h.title_own = short(v),
                "Artist" => h.artist = short(v),
                "ArtistUnicode" => h.artist_own = short(v),
                "Creator" => h.creator = short(v),
                "Version" => h.version = short(v),
                "BeatmapID" => h.map = v.parse().unwrap_or(0),
                "BeatmapSetID" => h.set = v.parse().unwrap_or(0),
                _ => {}
            }
        }
        (!h.title.is_empty()).then_some(h)
    }
    /// Does this track carry the song of the map?
    pub fn fits(&self, title: &str, artist: &str) -> bool {
        let there = words(&format!("{title} {artist}"));
        let has = |name: &str, all: bool| {
            let name = words(&bare(name));
            let mut hits = name.iter().map(|w| there.contains(w));
            !name.is_empty()
                && if all {
                    hits.all(|x| x)
                } else {
                    hits.any(|x| x)
                }
        };
        (has(&self.title, true) || has(&self.title_own, true))
            && (has(&self.artist, false) || has(&self.artist_own, false))
    }
    /// For a search field: every word somewhere in the names.
    pub fn has(&self, query: &[String]) -> bool {
        let all = [
            &self.title,
            &self.title_own,
            &self.artist,
            &self.artist_own,
            &self.creator,
            &self.version,
        ];
        let all = all.map(|s| s.to_lowercase()).join(" ");
        query.iter().all(|w| all.contains(w.as_str()))
    }
    pub fn shown(&self) -> (&str, &str) {
        let own = |a: &'_ str| !a.is_empty();
        (
            if own(&self.title_own) {
                &self.title_own
            } else {
                &self.title
            },
            if own(&self.artist_own) {
                &self.artist_own
            } else {
                &self.artist
            },
        )
    }
}
pub fn words(s: &str) -> Vec<String> {
    let low = s.to_lowercase();
    let all = low.split(|c: char| !c.is_alphanumeric());
    all.filter(|w| !w.is_empty()).map(str::to_owned).collect()
}
/// "Song (TV Size) [Remix] feat. Somebody" is "Song".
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
    let low = out.to_lowercase();
    let cut = [" feat", " ft.", " ft "]
        .iter()
        .filter_map(|w| low.find(w))
        .min();
    // Small letters of some scripts have another length: cut only where both agree.
    match cut.filter(|c| low.len() == out.len() && out.is_char_boundary(*c)) {
        Some(c) if c > 0 => out[..c].to_owned(),
        _ if out.trim().is_empty() => s.to_owned(),
        _ => out,
    }
}
impl Beat {
    pub fn read(text: &str) -> Option<Self> {
        let head = Head::read(text)?;
        let (mut size, mut open, mut hard, mut speed) = (5f32, None, 5f32, 1.4f32);
        // Length of a beat from a moment on, and how fast sliders are.
        let mut times: Vec<(f32, f32, f32)> = vec![];
        let mut hits: Vec<Hit> = vec![];
        let mut places: Vec<[i32; 3]> = vec![];
        let mut part = "";
        let mut number = 0;
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                part = line;
                continue;
            }
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
            let row: Vec<&str> = line.split(',').collect();
            let n = |i: usize| row.get(i).and_then(|v| v.trim().parse::<f32>().ok());
            match part {
                "[Difficulty]" => {
                    let Some((key, v)) = line.split_once(':') else {
                        continue;
                    };
                    let Some(v) = v.trim().parse::<f32>().ok().filter(|v| v.is_finite()) else {
                        continue;
                    };
                    match key.trim() {
                        "CircleSize" => size = v.clamp(0., 10.),
                        "OverallDifficulty" => hard = v.clamp(0., 10.),
                        "ApproachRate" => open = Some(v.clamp(0., 10.)),
                        "SliderMultiplier" => speed = v.clamp(0.4, 3.6),
                        _ => {}
                    }
                }
                "[TimingPoints]" => {
                    let (Some(at), Some(v)) = (n(0), n(1)) else {
                        continue;
                    };
                    let last = times.last().copied().unwrap_or((0., 500., 1.));
                    if v > 0. {
                        times.push((at, v.clamp(6., 60_000.), 1.));
                    } else if v < 0. {
                        times.push((at, last.1, (-100. / v).clamp(0.1, 10.)));
                    }
                }
                "[HitObjects]" => {
                    let (Some(x), Some(y), Some(at), Some(kind)) = (n(0), n(1), n(2), n(3)) else {
                        continue;
                    };
                    let kind = kind as i32;
                    // Spinners have no place to aim at.
                    if at < 0. || at > 7_200_000. || kind & 3 == 0 || hits.len() >= 6000 {
                        continue;
                    }
                    number = if kind & 4 != 0 || number >= 99 {
                        1
                    } else {
                        number + 1
                    };
                    let edge = |v: f32, most: f32| v.clamp(0., most) as i32;
                    let mut put = |ms: f32, x: f32, y: f32, number: i32, force: u8| {
                        let ms = ms as u32;
                        if hits.last().is_none_or(|h| ms > h.ms) {
                            hits.push(Hit { ms, force, keys: 1 });
                            places.push([edge(x, WIDE), edge(y, HIGH), number]);
                        }
                    };
                    put(at, x, y, number, 70);
                    if kind & 2 != 0 {
                        // The start of a slider is a circle. A long one gets another where it ends.
                        let now = times.iter().rev().find(|t| t.0 <= at + 1.);
                        let (_, beat, fast) = *now.or(times.first()).unwrap_or(&(0., 500., 1.));
                        let turns = n(6).unwrap_or(1.).clamp(1., 99.);
                        let long = n(7).unwrap_or(0.).clamp(0., 20_000.);
                        let lasts = long / (speed * 100. * fast) * beat * turns;
                        if lasts >= beat * 0.9 {
                            let last = row.get(5).and_then(|c| c.rsplit('|').next());
                            let last = last.and_then(|p| p.split_once(':'));
                            let last =
                                last.and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
                            let (ex, ey) = last.filter(|_| turns as i32 % 2 == 1).unwrap_or((x, y));
                            number += 1;
                            put(at + lasts, ex, ey, number, 50);
                        }
                    }
                }
                _ => {}
            }
        }
        if hits.len() < 4 {
            return None;
        }
        let open = open.unwrap_or(hard);
        let approach = if open < 5. {
            1200. + 120. * (5. - open)
        } else {
            1200. - 150. * (open - 5.)
        };
        let beat = times.first().map_or(0., |t| t.1);
        let (title, artist) = head.shown();
        let chart = Chart {
            // The same map is the same rhythm for everybody, so that ghosts fit.
            id: 0x4F53_0000_0000 + head.map as u64,
            title: title.into(),
            artist: artist.into(),
            maker: Maker::Own,
            bpm: if beat > 0. { 60_000. / beat } else { 0. },
            osu: Some(Box::new(Osu {
                set: head.set,
                map: head.map,
                creator: head.creator.clone(),
                version: head.version.clone(),
                radius: 54.4 - 4.48 * size,
                approach: approach as u32,
                shift: 0,
                places,
            })),
            hits,
            ..Chart::default()
        };
        Some(Self {
            end: chart.hits.last()?.ms,
            head,
            chart,
        })
    }
    /// Plainly another speed: a slowed or a quick version of the song.
    pub fn other_speed(&self, bpm: Option<u32>) -> bool {
        let (Some(b), mine) = (bpm.filter(|b| *b > 0), self.chart.bpm) else {
            return false;
        };
        let near = |k: f32| (mine * k / b as f32 - 1.).abs() < 0.035;
        mine > 0. && ![1., 2., 0.5, 4., 0.25, 1.5, 0.75].iter().any(|k| near(*k))
    }
}
impl Ear {
    /// How much later the hits have to come to fall on the sound of this track. 0 unless it is clear.
    pub fn align(&self, hits: &[Hit]) -> i32 {
        let mean = self.flux.iter().sum::<f32>() / self.flux.len().max(1) as f32;
        let sum = |shift: i32| -> f32 {
            let at = |h: &Hit| (h.ms as i32 + shift + 12) / 10;
            let all = hits
                .iter()
                .map(at)
                .filter_map(|i| self.flux.get(usize::try_from(i).ok()?));
            all.sum::<f32>() / hits.len().max(1) as f32
        };
        let mut best = (sum(0), 0);
        let still = best.0;
        for shift in (-4000..=4000).step_by(10) {
            let v = sum(shift);
            // A little apart the same beat fits again: nearer is likelier.
            if v * (1. - shift.abs() as f32 / 40_000.) > best.0 {
                best = (v, shift);
            }
        }
        if best.0 > still * 1.25 && best.0 > mean * 1.6 {
            best.1
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MAP: &str = "osu file format v14\n\n[General]\nAudioFilename: a.mp3\nMode: 0\n[Metadata]\nTitle:Nochnoy avtobus (feat. Nobody)\nTitleUnicode:Ночной автобус (feat. Nobody)\nArtist:Fixture\nArtistUnicode:Фикстура\nCreator:Mapper\nVersion:Hard\nBeatmapID:77\nBeatmapSetID:7\n[Difficulty]\nCircleSize:4\nOverallDifficulty:6\nApproachRate:9\nSliderMultiplier:2\n[Events]\n0,0,\"bg.jpg\",0,0\n[TimingPoints]\n1000,500,4,1,0,100,1,0\n5000,-50,4,1,0,100,0,0\n[HitObjects]\n100,200,1000,5,0,0:0:0:0:\n200,200,1500,1,0\n300,100,2000,2,0,L|400:100,1,100\n10,20,3000,6,0,B|50:60|70:80,1,200\n256,192,4000,12,0,4500\n9,9,5000,2,0,L|99:99,2,400\n600,-5,8000,1,0\n1,1,8000,1,0\n";
    #[test]
    fn reads_a_map() {
        let b = Beat::read(MAP).unwrap();
        let o = b.chart.osu.as_ref().unwrap();
        assert_eq!(
            (o.set, o.map, o.creator.as_str(), o.approach),
            (7, 77, "Mapper", 600)
        );
        assert!((o.radius - 36.48).abs() < 0.01 && b.chart.bpm == 120.);
        let ms: Vec<u32> = b.chart.hits.iter().map(|h| h.ms).collect();
        // A short slider is one circle, a long one two, a spinner none, two at once one.
        assert_eq!(ms, [1000, 1500, 2000, 3000, 3500, 5000, 6000, 8000]);
        assert_eq!(o.places[4], [70, 80, 2]);
        assert_eq!(o.places[6], [9, 9, 4], "it came back");
        assert_eq!(o.places[7], [512, 0, 5]);
        let text = serde_json::to_string(&b.chart).unwrap();
        assert_eq!(serde_json::from_str::<Chart>(&text).unwrap(), b.chart);
        assert!(Beat::read(&MAP.replace("Mode: 0", "Mode: 3")).is_none());
        for cut in (0..MAP.len()).filter(|i| MAP.is_char_boundary(*i)) {
            let _ = Beat::read(&MAP[..cut]);
        }
    }
    #[test]
    fn finds_the_track_of_a_map() {
        let h = Head::read(MAP).unwrap();
        for (title, artist) in [
            ("Ночной автобус", "Фикстура"),
            ("Фикстура - Ночной Автобус (slowed)", "someone"),
            ("nochnoy avtobus", "FIXTURE official"),
        ] {
            assert!(h.fits(title, artist), "{title}");
        }
        assert!(!h.fits("Ночной автобус", "Другой"));
        assert!(!h.fits("Автобус", "Фикстура"));
        assert!(h.has(&words("автобус mapper")) && !h.has(&words("трамвай")));
        let b = Beat::read(MAP).unwrap();
        assert!(!b.other_speed(Some(121)) && !b.other_speed(Some(60)) && !b.other_speed(None));
        assert!(b.other_speed(Some(100)));
    }
    #[test]
    fn finds_where_the_track_begins() {
        let hit = |ms| Hit {
            ms,
            force: 50,
            keys: 1,
        };
        // Uneven, so that only one place fits.
        let hits: Vec<Hit> = (0..150)
            .map(|i| hit(2000 + i * 400 + i * i % 7 * 50))
            .collect();
        for want in [0, 730, -1490] {
            let mut flux = vec![0.1; 7000];
            for h in &hits {
                let at = (h.ms as i32 + want + 12) / 10;
                flux[at as usize] = 5.;
            }
            let ear = Ear {
                flux,
                ..Ear::default()
            };
            assert!((ear.align(&hits) - want).abs() <= 10, "{want}");
        }
        assert_eq!(
            Ear {
                flux: vec![1.; 7000],
                ..Ear::default()
            }
            .align(&hits),
            0
        );
    }
}
