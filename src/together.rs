//! Listening together without IO: what the server says, what is asked of it, and how the deck
//! follows. The server owns the queue and the clock, every listener plays with their own sign-in.
use crate::{catalog, Source, Track};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// A track on the way to the others. Nothing of the listener's library goes with it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Song {
    pub urn: String,
    pub title: String,
    pub artist: String,
    pub seconds: Option<u64>,
    pub link: String,
    pub cover: Option<String>,
}
impl Song {
    /// Files from this PC cannot be shared.
    pub fn of(t: &Track) -> Option<Self> {
        let Source::SoundCloud(link) = &t.source else {
            return None;
        };
        Some(Self {
            urn: t.id.strip_prefix("sc:")?.to_owned(),
            title: t.title.clone(),
            artist: t.artist.clone(),
            seconds: t.seconds,
            link: link.clone(),
            cover: t.cover_url.clone(),
        })
    }
    /// Comes from another person, so it is checked like anything from outside.
    pub fn track(&self) -> Option<Track> {
        let number = self.urn.strip_prefix("soundcloud:tracks:")?;
        if number.is_empty() || !number.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        Some(Track {
            id: format!("sc:{}", self.urn),
            title: self.title.clone(),
            artist: self.artist.clone(),
            seconds: self.seconds,
            cover_url: self
                .cover
                .as_deref()
                .and_then(catalog::official_artwork_url)
                .map(|u| u.to_string()),
            source: Source::SoundCloud(catalog::official_track_url(&self.link)?.to_string()),
            facts: Default::default(),
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Person {
    pub id: String,
    pub name: String,
    /// Already listens with somebody.
    #[serde(default)]
    pub busy: bool,
    /// Their SoundCloud profile, when they agreed to be seen.
    #[serde(default)]
    pub urn: Option<String>,
}
/// Somebody asks to listen with them.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub code: String,
}
/// One place in the queue: a track, or a whole playlist as one block.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Item {
    pub key: u64,
    pub track: Option<Song>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub left: usize,
    #[serde(default)]
    pub cover: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Now {
    pub track: Song,
    pub playing: bool,
    /// Milliseconds in the track at the server's time `since`.
    pub at: u64,
    pub since: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Room {
    pub code: String,
    pub rev: u64,
    pub turn: u64,
    pub jump: u64,
    pub members: Vec<Person>,
    pub now: Option<Now>,
    /// Left out when it is the one already known.
    pub queue: Option<Vec<Item>>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct View {
    pub now: u64,
    pub id: String,
    pub people: Vec<Person>,
    pub calls: Vec<Call>,
    pub room: Option<Room>,
}
impl View {
    /// Takes an answer. One that is older than what is known already is thrown away.
    pub fn take(&mut self, mut new: View) {
        if let (Some(old), Some(room)) = (&self.room, &mut new.room) {
            if old.code == room.code {
                if room.rev < old.rev {
                    return;
                }
                if room.queue.is_none() {
                    room.queue = old.queue.clone();
                }
            }
        }
        if new.now >= self.now || new.room.is_some() {
            *self = new;
        }
    }
    pub fn queue(&self) -> &[Item] {
        self.room
            .as_ref()
            .and_then(|r| r.queue.as_deref())
            .unwrap_or_default()
    }
}
/// The code as people send it to each other.
pub fn spaced(code: &str) -> String {
    match code.split_at_checked(4) {
        Some((a, b)) if !b.is_empty() => format!("{a}-{b}"),
        _ => code.into(),
    }
}
/// For anybody, in any chat: the page starts the app, or shows where to get it.
pub fn link(code: &str) -> String {
    let page = crate::presence::PAGE.split('#').next().unwrap_or_default();
    format!("{page}_discord/join/?secret={code}")
}
/// The address that the page opens: ghoulcloud://join/CODE. It comes from outside.
pub fn joined(address: &str) -> Option<String> {
    let code = address.strip_prefix("ghoulcloud://join/")?;
    let code = code.trim_end_matches('/').to_ascii_uppercase();
    (code.len() == 8 && code.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(code)
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Add {
    One { track: Song },
    List { title: String, tracks: Vec<Song> },
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Op {
    Open,
    Join {
        code: String,
    },
    Leave,
    Call {
        id: String,
    },
    Decline {
        id: String,
    },
    Add {
        items: Vec<Add>,
        play: bool,
        /// The rest of the list it was started from. It goes on by itself.
        #[serde(skip_serializing_if = "Option::is_none")]
        after: Option<Vec<Song>>,
    },
    /// Similar tracks for `seed`, when little is left.
    More {
        seed: String,
        tracks: Vec<Song>,
    },
    Remove {
        key: u64,
    },
    Move {
        key: u64,
        to: usize,
    },
    Jump {
        key: u64,
    },
    Playing {
        on: bool,
    },
    Seek {
        turn: u64,
        ms: u64,
    },
    Next {
        turn: u64,
    },
    Back {
        turn: u64,
    },
    Failed {
        turn: u64,
    },
}

/// What the deck does at this moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeckNow {
    pub loaded: bool,
    pub playing: bool,
    pub loading: bool,
    pub at: Duration,
    /// Some(true): came to the end. Some(false): this track cannot be played here.
    pub over: Option<bool>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Load {
        at: Duration,
        play: bool,
    },
    Pause {
        at: Duration,
    },
    Seek {
        at: Duration,
    },
    Clear,
    /// Tell the server that this turn is over here.
    Ended,
    Failed,
}
/// Keeps one listener in step. A stream needs a moment to load, so it aims a little ahead, and it
/// forgives small differences: every correction is audible.
pub struct Follower {
    turn: Option<u64>,
    jump: u64,
    told: bool,
    /// When the last start or jump was ordered, and how long such a one takes.
    ordered: Option<Instant>,
    waits: bool,
    lag: Duration,
    fixes: u32,
}
const APART: u64 = 400;
impl Default for Follower {
    fn default() -> Self {
        Self {
            turn: None,
            jump: 0,
            told: false,
            ordered: None,
            waits: false,
            // What a stream usually takes, until the first one tells.
            lag: Duration::from_millis(1200),
            fixes: 0,
        }
    }
}
impl Follower {
    fn order(&mut self, now: Instant) {
        self.ordered = Some(now);
        self.waits = true;
    }
    fn since(&self, now: Instant) -> Duration {
        self.ordered
            .map_or(Duration::MAX, |t| now.saturating_duration_since(t))
    }
    /// `server` is the server's time at the moment `now`, in milliseconds.
    pub fn step(&mut self, room: &Room, d: DeckNow, server: u64, now: Instant) -> Option<Act> {
        let Some(c) = &room.now else {
            let first = self.turn.replace(room.turn) != Some(room.turn);
            return (first && d.loaded).then_some(Act::Clear);
        };
        let place = |ahead: Duration| {
            let run = if c.playing {
                (server + ahead.as_millis() as u64).saturating_sub(c.since)
            } else {
                0
            };
            Duration::from_millis(c.at + run)
        };
        if self.waits && d.playing && !d.loading {
            // Learned from the last start: mostly the new one, never more than four seconds.
            let took = self.since(now).min(Duration::from_secs(4));
            self.lag = (self.lag + took * 3) / 4;
            self.waits = false;
        }
        if self.turn != Some(room.turn) {
            // Loads fast here: wait, so that nobody is ahead of the others.
            if c.playing && server + (self.lag.as_millis() as u64) < c.since {
                return None;
            }
            self.turn = Some(room.turn);
            self.jump = room.jump;
            self.told = false;
            self.fixes = 0;
            self.order(now);
            return Some(Act::Load {
                at: place(self.lag),
                play: c.playing,
            });
        }
        if let Some(good) = d.over {
            if std::mem::replace(&mut self.told, true) {
                return None;
            }
            return Some(if good { Act::Ended } else { Act::Failed });
        }
        let jumped = std::mem::replace(&mut self.jump, room.jump) != room.jump;
        if jumped {
            self.fixes = 0;
        }
        if !c.playing {
            let far = d.at.as_millis().abs_diff(c.at as u128) > APART as u128;
            return (d.playing || d.loading || jumped && far).then_some(Act::Pause {
                at: Duration::from_millis(c.at),
            });
        }
        if !d.playing && !d.loading {
            // Paused before, or the network went away. Not more often than every three seconds.
            if self.since(now) < Duration::from_secs(3) && !self.waits_for_play(now) {
                return None;
            }
            self.order(now);
            return Some(Act::Load {
                at: place(self.lag),
                play: true,
            });
        }
        if d.loading {
            return None;
        }
        let apart = d.at.as_millis().abs_diff(place(Duration::ZERO).as_millis());
        let calm = Duration::from_secs(if self.fixes < 3 { 2 } else { 30 });
        // Before `since` everybody waits for the common start: being a little early is fine.
        if apart > APART as u128 && server > c.since && (jumped || self.since(now) > calm) {
            self.fixes += 1;
            self.order(now);
            return Some(Act::Seek {
                at: place(self.lag),
            });
        }
        None
    }
    fn waits_for_play(&self, _: Instant) -> bool {
        // The last order was heard, so this silence is a pause that has just been ended.
        !self.waits
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(n: u32) -> Song {
        Song {
            urn: format!("soundcloud:tracks:{n}"),
            title: format!("Song {n}"),
            artist: "Fixture".into(),
            seconds: Some(60),
            link: format!("https://soundcloud.com/fixture/{n}"),
            cover: None,
        }
    }
    fn room(turn: u64, playing: bool, at: u64, since: u64) -> Room {
        Room {
            code: "ABCDEFGH".into(),
            rev: turn,
            turn,
            jump: 0,
            members: vec![],
            now: Some(Now {
                track: song(1),
                playing,
                at,
                since,
            }),
            queue: None,
        }
    }
    fn deck(playing: bool, ms: u64) -> DeckNow {
        DeckNow {
            loaded: true,
            playing,
            at: Duration::from_millis(ms),
            ..DeckNow::default()
        }
    }
    const fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }
    #[test]
    fn late_comer_starts_where_the_others_are() {
        let t = Instant::now();
        let mut f = Follower::default();
        let r = room(1, true, 0, 1000);
        let load = f.step(&r, DeckNow::default(), 31_000, t);
        assert_eq!(
            load,
            Some(Act::Load {
                at: ms(31_200),
                play: true
            })
        );
        // Two seconds of loading: once behind, one jump that already counts them in.
        let loading = DeckNow {
            loading: true,
            loaded: true,
            ..DeckNow::default()
        };
        assert_eq!(f.step(&r, loading, 32_000, t + ms(1000)), None);
        let a = f.step(&r, deck(true, 30_000), 33_000, t + ms(2100));
        assert_eq!(a, Some(Act::Seek { at: ms(33_875) }));
        assert_eq!(
            f.step(&r, deck(true, 33_875), 34_100, t + ms(3200)),
            None,
            "not again at once"
        );
    }
    #[test]
    fn nobody_starts_ahead() {
        let t = Instant::now();
        let mut f = Follower::default();
        let r = room(1, true, 0, 3000);
        assert_eq!(f.step(&r, DeckNow::default(), 1000, t), None);
        let a = f.step(&r, DeckNow::default(), 1900, t + ms(900));
        assert_eq!(
            a,
            Some(Act::Load {
                at: ms(100),
                play: true
            })
        );
    }
    #[test]
    fn corrections_do_not_chase_forever() {
        let t = Instant::now();
        let mut f = Follower::default();
        let r = room(1, true, 0, 1000);
        f.step(&r, DeckNow::default(), 1000, t);
        let mut seeks = 0;
        for s in 1..60 {
            // A deck that always stays five seconds behind.
            let d = deck(true, (s * 1000_u64).saturating_sub(5000));
            if let Some(Act::Seek { .. }) = f.step(&r, d, 1000 + s * 1000, t + ms(s * 1000)) {
                seeks += 1;
            }
        }
        assert!((3..=5).contains(&seeks), "{seeks}");
    }
    #[test]
    fn pause_play_and_jump_reach_everybody() {
        let t = Instant::now();
        let mut f = Follower::default();
        f.step(&room(1, true, 0, 1000), DeckNow::default(), 1000, t);
        f.step(&room(1, true, 0, 1000), deck(true, 0), 1100, t + ms(100));
        let p = room(1, false, 5000, 6000);
        let a = f.step(&p, deck(true, 5000), 6100, t + ms(5100));
        assert_eq!(a, Some(Act::Pause { at: ms(5000) }));
        assert_eq!(f.step(&p, deck(false, 5000), 9000, t + ms(8000)), None);
        // Play goes on at once, whatever the last correction was.
        let r = room(1, true, 5000, 9000);
        let a = f.step(&r, deck(false, 5000), 9100, t + ms(8100));
        assert!(matches!(a, Some(Act::Load { play: true, .. })));
        assert_eq!(f.step(&r, deck(false, 5000), 9200, t + ms(8200)), None);
        f.step(&r, deck(true, 5100), 9300, t + ms(8300));
        let mut j = room(1, true, 40_000, 10_000);
        j.jump = 1;
        let a = f.step(&j, deck(true, 6000), 10_100, t + ms(9100));
        assert!(matches!(a, Some(Act::Seek { at }) if at >= ms(40_100) && at < ms(41_500)));
    }
    #[test]
    fn the_end_is_told_once() {
        let t = Instant::now();
        for (good, act) in [(true, Act::Ended), (false, Act::Failed)] {
            let mut f = Follower::default();
            let r = room(7, true, 0, 0);
            f.step(&r, DeckNow::default(), 0, t);
            let over = DeckNow {
                over: Some(good),
                loaded: true,
                ..DeckNow::default()
            };
            assert_eq!(f.step(&r, over, 60_000, t + ms(60_000)), Some(act));
            assert_eq!(f.step(&r, over, 61_000, t + ms(61_000)), None);
            let next = f.step(&room(8, true, 0, 61_000), over, 61_100, t + ms(61_100));
            assert!(matches!(next, Some(Act::Load { .. })));
            let none = Room {
                now: None,
                ..room(9, true, 0, 0)
            };
            let a = f.step(&none, deck(true, 0), 62_000, t + ms(62_000));
            assert_eq!(a, Some(Act::Clear));
        }
    }
    #[test]
    fn answers_out_of_order_and_unchanged_queues() {
        let mut v = View::default();
        let answer = |rev: u64, queue: Option<Vec<Item>>| View {
            now: rev,
            room: Some(Room {
                rev,
                queue,
                ..room(1, true, 0, 0)
            }),
            ..View::default()
        };
        let one: Vec<Item> =
            serde_json::from_str(r#"[{"key":1,"title":"List","left":3,"cover":null}]"#).unwrap();
        v.take(answer(5, Some(one.clone())));
        v.take(answer(4, Some(vec![])));
        assert_eq!(v.queue(), one, "older is ignored");
        v.take(answer(6, None));
        assert_eq!((v.queue(), v.room.as_ref().unwrap().rev), (&one[..], 6));
        v.take(View {
            now: 7,
            ..View::default()
        });
        assert!(v.room.is_none());
    }
    #[test]
    fn songs_from_others_are_checked() {
        let t = song(5).track().unwrap();
        assert_eq!(t.id, "sc:soundcloud:tracks:5");
        assert_eq!(Song::of(&t).unwrap(), song(5));
        for (urn, link) in [
            ("soundcloud:tracks:", "https://soundcloud.com/a/b"),
            ("soundcloud:tracks:1/../2", "https://soundcloud.com/a/b"),
            ("soundcloud:users:1", "https://soundcloud.com/a/b"),
            (
                "soundcloud:tracks:1",
                "https://soundcloud.com.evil.example/a",
            ),
            ("soundcloud:tracks:1", "javascript:1"),
        ] {
            let mut s = song(1);
            (s.urn, s.link) = (urn.into(), link.into());
            assert!(s.track().is_none(), "{urn} {link}");
        }
        let mut s = song(1);
        s.cover = Some("https://evil.example/x.jpg".into());
        assert!(s.track().unwrap().cover_url.is_none());
        assert!(Song::of(&Track::local("a.mp3".into())).is_none());
    }
    #[test]
    fn links_lead_to_one_session() {
        assert_eq!(
            link("ABCDEFGH"),
            "https://blesseduglygod.github.io/ghoul-bus-wiki/_discord/join/?secret=ABCDEFGH"
        );
        for good in ["ghoulcloud://join/ABCDEFGH", "ghoulcloud://join/abcdefgh/"] {
            assert_eq!(joined(good).as_deref(), Some("ABCDEFGH"));
        }
        for bad in [
            "ghoulcloud://join/",
            "ghoulcloud://join/ABC",
            "ghoulcloud://join/ABCDEFG\"",
            "ghoulcloud://open/ABCDEFGH",
            "--resume",
        ] {
            assert!(joined(bad).is_none(), "{bad}");
        }
    }
    #[test]
    fn questions_in_the_servers_words() {
        let j = |o: Op| serde_json::to_string(&o).unwrap();
        assert_eq!(j(Op::Open), r#"{"op":"open"}"#);
        assert_eq!(j(Op::Playing { on: true }), r#"{"op":"playing","on":true}"#);
        let list = Op::Add {
            items: vec![Add::List {
                title: "L".into(),
                tracks: vec![],
            }],
            play: false,
            after: None,
        };
        assert_eq!(
            j(list),
            r#"{"op":"add","items":[{"title":"L","tracks":[]}],"play":false}"#
        );
        assert_eq!(spaced("ABCDEFGH"), "ABCD-EFGH");
    }
}
