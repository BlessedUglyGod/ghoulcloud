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
    /// Not everybody has loaded it. `since` is then only the latest moment.
    #[serde(default)]
    pub hold: bool,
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
    /// Conversations with something new in them.
    #[serde(default)]
    pub mail: u32,
}
impl Room {
    /// Nothing common was played yet: everybody still hears their own music.
    pub fn idle(&self) -> bool {
        self.turn == 0
    }
    /// The one who opened it, or who is there the longest.
    pub fn led_by(&self, id: &str) -> bool {
        self.members.first().is_some_and(|m| m.id == id)
    }
}
impl View {
    /// The deck belongs to the session.
    pub fn shared(&self) -> bool {
        self.room.as_ref().is_some_and(|r| !r.idle())
    }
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
    /// Somebody came to the one who waited: what plays there, and the few tracks after it.
    Host {
        track: Song,
        ms: u64,
        /// The server's time at which it was there.
        when: u64,
        playing: bool,
        after: Vec<Song>,
    },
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
    /// Loaded here, the turn may start.
    Ready {
        turn: u64,
    },
    /// Alone in the session: where the music is.
    Here {
        turn: u64,
        ms: u64,
    },
}
/// The server's clock on this PC. An answer is always late by its way here, so the one that came
/// quickest tells the time best.
#[derive(Default)]
pub struct Clock {
    seen: std::collections::VecDeque<i64>,
}
impl Clock {
    /// \`mine\` is any steady clock in milliseconds.
    pub fn heard(&mut self, server: u64, mine: u64) {
        self.seen.push_back(server as i64 - mine as i64);
        if self.seen.len() > 24 {
            self.seen.pop_front();
        }
    }
    pub fn now(&self, mine: u64) -> u64 {
        let ahead = self.seen.iter().max().copied().unwrap_or_default();
        (mine as i64 + ahead).max(0) as u64
    }
}

/// What the deck does at this moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeckNow {
    pub loaded: bool,
    pub playing: bool,
    pub loading: bool,
    /// The sound is here, Play starts it without a wait.
    pub ready: bool,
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
    /// Load for this place and stay silent until Play.
    Prepare {
        at: Duration,
    },
    Play,
    Pause {
        at: Duration,
    },
    Seek {
        at: Duration,
    },
    /// Millionths faster or slower until everybody is at the same place.
    Nudge(i32),
    Clear,
    /// Tell the server: this turn can start here.
    Ready,
    /// Nobody else listens: tell the server where the music really is.
    Here {
        at: Duration,
    },
    /// Tell the server that this turn is over here.
    Ended,
    Failed,
}
/// Keeps one listener in step. Everybody loads first and then starts at the same moment. Small
/// differences are met by a speed nobody hears, a jump is only for large ones. Who listens alone
/// is never corrected, the server's clock follows them instead.
pub struct Follower {
    turn: Option<u64>,
    jump: u64,
    told: bool,
    /// Loaded silently for this place in the track, waiting for its moment. True: the server knows.
    waits: Option<(u64, bool)>,
    /// When the last start or jump was ordered, and how long such a one takes.
    ordered: Option<Instant>,
    learns: bool,
    lag: Duration,
    jumps: u32,
    nudge: i32,
    reported: Option<Instant>,
}
/// Milliseconds. Nearer than CLOSE is left alone, farther than FAR takes a jump.
const CLOSE: i64 = 120;
const MET: i64 = 25;
const FAR: i64 = 3000;
impl Default for Follower {
    fn default() -> Self {
        Self {
            turn: None,
            jump: 0,
            told: false,
            waits: None,
            ordered: None,
            learns: false,
            // What a stream usually takes, until the first one tells.
            lag: Duration::from_millis(1200),
            jumps: 0,
            nudge: 0,
            reported: None,
        }
    }
}
impl Follower {
    /// For the one whose music it was: this turn plays here already, nothing is loaded anew.
    pub fn going(room: &Room) -> Self {
        Self {
            turn: Some(room.turn),
            jump: room.jump,
            ..Self::default()
        }
    }
    fn order(&mut self, now: Instant) {
        self.ordered = Some(now);
        self.learns = true;
        // A new stream begins at its natural speed.
        self.nudge = 0;
    }
    fn since(&self, now: Instant) -> Duration {
        self.ordered
            .map_or(Duration::MAX, |t| now.saturating_duration_since(t))
    }
    /// The common start is near: look often.
    pub fn impatient(&self) -> bool {
        self.waits.is_some()
    }
    /// `server` is the server's time at the moment `now`, in milliseconds.
    pub fn step(&mut self, room: &Room, d: DeckNow, server: u64, now: Instant) -> Option<Act> {
        let Some(c) = &room.now else {
            let first = self.turn.replace(room.turn) != Some(room.turn);
            return (first && d.loaded).then_some(Act::Clear);
        };
        let alone = room.members.len() < 2;
        let place = |ahead: Duration| {
            let run = if c.playing {
                (server + ahead.as_millis() as u64).saturating_sub(c.since)
            } else {
                0
            };
            Duration::from_millis(c.at + run)
        };
        let due = place(Duration::ZERO).as_millis() as u64;
        if self.learns && d.playing && !d.loading {
            // Learned from the last start: mostly the new one, never more than four seconds.
            let took = self.since(now).min(Duration::from_secs(4));
            self.lag = (self.lag + took * 3) / 4;
            self.learns = false;
        }
        if self.turn != Some(room.turn) {
            self.turn = Some(room.turn);
            self.jump = room.jump;
            self.told = false;
            self.jumps = 0;
            self.waits = None;
            self.order(now);
            // Just begun: from the first second, even if it is late by a moment.
            let fresh = c.playing && c.at == 0 && server < c.since + FAR as u64;
            if !alone && c.playing {
                let at = if fresh || c.hold {
                    c.at
                } else {
                    due + self.lag.as_millis() as u64 + 400
                };
                return self.prepare(at, now);
            }
            return Some(Act::Load {
                at: if fresh {
                    Duration::ZERO
                } else {
                    place(self.lag)
                },
                play: c.playing,
            });
        }
        // What the deck says right after an order may still be about the one before.
        let old = self.since(now) < Duration::from_millis(150);
        if let Some(good) = d.over.filter(|_| !old) {
            if std::mem::replace(&mut self.told, true) {
                return None;
            }
            return Some(if good { Act::Ended } else { Act::Failed });
        }
        if let Some((at, told)) = self.waits {
            if room.jump != self.jump || !c.playing {
                // Somebody pressed something in the meantime: the usual ways take over.
                self.waits = None;
            } else if !d.ready || d.playing || (d.at.as_millis() as u64).abs_diff(at) > 60 {
                return None;
            } else if !told {
                self.waits = Some((at, true));
                let took = self.since(now).min(Duration::from_secs(4));
                self.lag = (self.lag + took * 3) / 4;
                return c.hold.then_some(Act::Ready);
            } else if alone || server >= c.since && due >= at {
                self.waits = None;
                self.ordered = Some(now);
                return Some(Act::Play);
            } else {
                return None;
            }
        }
        let jumped = std::mem::replace(&mut self.jump, room.jump) != room.jump;
        if jumped {
            self.jumps = 0;
        }
        let apart = due as i64 - d.at.as_millis() as i64;
        if !c.playing {
            // The place is kept when it is nearly the same: what is loaded can go on at once.
            let far = apart.abs() > FAR || jumped && apart.abs() > CLOSE;
            return (d.playing || d.loading || far && self.since(now) > Duration::from_secs(1))
                .then(|| {
                    self.ordered = Some(now);
                    self.learns = false;
                    self.nudge = 0;
                    Act::Pause {
                        at: if far {
                            Duration::from_millis(c.at)
                        } else {
                            d.at
                        },
                    }
                });
        }
        if !d.playing && !d.loading {
            if d.ready && !jumped && apart.abs() <= FAR {
                self.ordered = Some(now);
                self.learns = false;
                return Some(Act::Play);
            }
            // The network went away. Not more often than every three seconds.
            if self.since(now) < Duration::from_secs(3) {
                return None;
            }
            if !alone {
                return self.prepare(
                    if c.hold {
                        c.at
                    } else {
                        due + self.lag.as_millis() as u64 + 400
                    },
                    now,
                );
            }
            self.order(now);
            return Some(Act::Load {
                at: place(self.lag),
                play: true,
            });
        }
        if jumped {
            if !alone {
                return self.prepare(
                    if c.hold {
                        c.at
                    } else {
                        due + self.lag.as_millis() as u64 + 400
                    },
                    now,
                );
            }
            self.order(now);
            return Some(Act::Seek {
                at: Duration::from_millis(c.at),
            });
        }
        // Before `since` everybody waits for the common start.
        if d.loading || server <= c.since || self.since(now) < Duration::from_millis(1500) {
            return None;
        }
        if alone {
            let rested = |t: Instant| now.saturating_duration_since(t) > Duration::from_secs(5);
            if apart.abs() > CLOSE && self.reported.is_none_or(rested) {
                self.reported = Some(now);
                return Some(Act::Here { at: d.at });
            }
            return self.speed(0);
        }
        if apart.abs() > FAR {
            let calm = Duration::from_secs(if self.jumps < 3 { 4 } else { 30 });
            if self.since(now) < calm {
                return None;
            }
            self.jumps += 1;
            return self.prepare(due + self.lag.as_millis() as u64 + 400, now);
        }
        let enough = if self.nudge == 0 {
            apart.abs() <= CLOSE
        } else {
            apart.abs() <= MET || apart.signum() != self.nudge.signum() as i64
        };
        let much = if apart.abs() > 1000 { 20_000 } else { 10_000 };
        self.speed(if enough {
            0
        } else {
            much * apart.signum() as i32
        })
    }
    fn prepare(&mut self, at: u64, now: Instant) -> Option<Act> {
        self.order(now);
        self.learns = false;
        self.waits = Some((at, false));
        Some(Act::Prepare {
            at: Duration::from_millis(at),
        })
    }
    fn speed(&mut self, to: i32) -> Option<Act> {
        (std::mem::replace(&mut self.nudge, to) != to).then_some(Act::Nudge(to))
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
                hold: false,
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
    fn two(mut r: Room) -> Room {
        r.members = ["a", "b"]
            .map(|n| Person {
                id: n.into(),
                name: n.into(),
                busy: false,
                urn: None,
            })
            .into();
        r
    }
    #[test]
    fn the_music_of_the_one_who_waited_is_not_loaded_again() {
        let r = two(room(1, true, 42_000, 10_000));
        assert!(!r.idle() && room(0, true, 0, 0).idle());
        assert!(r.led_by("a") && !r.led_by("b"));
        let now = Instant::now();
        let mut f = Follower::going(&r);
        for s in 0..20 {
            // A quarter of a second ahead: met by speed, never by a jump.
            let act = f.step(
                &r,
                deck(true, 42_250 + s * 100),
                10_000 + s * 100,
                now + ms(s * 100),
            );
            assert!(matches!(act, None | Some(Act::Nudge(_))), "{act:?}");
        }
        // Anybody else loads it.
        let act = Follower::default().step(&r, DeckNow::default(), 10_000, now);
        assert!(matches!(act, Some(Act::Prepare { .. })), "{act:?}");
    }
    fn held(ready: bool) -> DeckNow {
        held_at(ready, 0)
    }
    fn held_at(ready: bool, at: u64) -> DeckNow {
        DeckNow {
            at: ms(at),
            loaded: true,
            loading: true,
            ready,
            ..DeckNow::default()
        }
    }
    #[test]
    fn everybody_loads_and_then_starts_at_once() {
        let t = Instant::now();
        let mut f = Follower::default();
        let mut r = two(room(1, true, 0, 6000));
        r.now.as_mut().unwrap().hold = true;
        assert_eq!(
            f.step(&r, DeckNow::default(), 1000, t),
            Some(Act::Prepare { at: ms(0) })
        );
        assert_eq!(f.step(&r, held(false), 1500, t + ms(500)), None);
        assert_eq!(f.step(&r, held(true), 2000, t + ms(1000)), Some(Act::Ready));
        assert_eq!(f.step(&r, held(true), 2100, t + ms(1100)), None);
        r = two(room(1, true, 0, 2600));
        assert_eq!(f.step(&r, held(true), 2590, t + ms(1590)), None);
        assert_eq!(f.step(&r, held(true), 2605, t + ms(1605)), Some(Act::Play));
        for s in 1..60 {
            let a = f.step(
                &r,
                deck(true, s * 500),
                2620 + s * 500,
                t + ms(1605 + s * 500),
            );
            assert_eq!(a, None, "nothing disturbs them");
        }
    }
    #[test]
    fn who_loads_too_long_is_not_waited_for() {
        let t = Instant::now();
        let mut f = Follower::default();
        let mut r = two(room(1, true, 0, 6000));
        r.now.as_mut().unwrap().hold = true;
        f.step(&r, DeckNow::default(), 1000, t);
        f.step(&r, held(true), 2000, t + ms(1000));
        assert_eq!(f.step(&r, held(true), 6060, t + ms(5060)), Some(Act::Play));
    }
    #[test]
    fn late_comer_starts_where_the_others_are() {
        let t = Instant::now();
        let mut f = Follower::default();
        let r = two(room(1, true, 0, 1000));
        // Loaded for a place the others have not reached yet, and started when they do.
        let load = f.step(&r, DeckNow::default(), 31_000, t);
        assert_eq!(load, Some(Act::Prepare { at: ms(31_600) }));
        assert_eq!(
            f.step(&r, held_at(true, 31_600), 31_900, t + ms(900)),
            None,
            "nobody has to be told"
        );
        assert_eq!(
            f.step(&r, held_at(true, 31_600), 32_590, t + ms(1590)),
            None
        );
        assert_eq!(
            f.step(&r, held_at(true, 31_600), 32_605, t + ms(1605)),
            Some(Act::Play)
        );
        // Small differences: a little faster until they meet, no jump.
        assert_eq!(
            f.step(&r, deck(true, 34_000), 35_500, t + ms(4500)),
            Some(Act::Nudge(10_000))
        );
        assert_eq!(f.step(&r, deck(true, 44_100), 45_500, t + ms(14_500)), None);
        assert_eq!(
            f.step(&r, deck(true, 84_490), 85_500, t + ms(54_500)),
            Some(Act::Nudge(0))
        );
    }
    #[test]
    fn alone_nothing_is_corrected() {
        let t = Instant::now();
        let mut f = Follower::default();
        let r = room(1, true, 0, 2500);
        let load = f.step(&r, DeckNow::default(), 1000, t);
        assert_eq!(
            load,
            Some(Act::Load {
                at: ms(0),
                play: true
            })
        );
        let mut said = 0;
        for s in 0..40 {
            match f.step(
                &r,
                deck(true, s * 1000),
                3500 + s * 1000 + 700,
                t + ms(1700 + s * 1000),
            ) {
                None => {}
                Some(Act::Here { .. }) => said += 1,
                a => panic!("{a:?}"),
            }
        }
        assert!((1..=8).contains(&said), "{said}");
    }
    #[test]
    fn jumps_do_not_chase_forever() {
        let t = Instant::now();
        let mut f = Follower::default();
        let r = two(room(1, true, 0, 1000));
        f.step(&r, DeckNow::default(), 9000, t);
        let mut seeks = 0;
        for s in 1..60 {
            // A deck that always stays five seconds behind.
            let d = deck(true, 3000 + s * 1000);
            f.waits = None;
            if let Some(Act::Prepare { .. }) = f.step(&r, d, 9000 + s * 1000, t + ms(s * 1000)) {
                seeks += 1;
            }
        }
        assert!((3..=5).contains(&seeks), "{seeks}");
    }
    #[test]
    fn pause_play_and_jump_reach_everybody() {
        let t = Instant::now();
        let mut f = Follower::default();
        let on = two(room(1, true, 0, 1000));
        f.step(&on, DeckNow::default(), 9000, t);
        f.step(&on, deck(true, 8000), 9100, t + ms(100));
        let p = two(room(1, false, 13_000, 14_000));
        let paused = DeckNow {
            ready: true,
            ..deck(false, 13_100)
        };
        let a = f.step(&p, deck(true, 13_100), 14_100, t + ms(5100));
        assert_eq!(
            a,
            Some(Act::Pause { at: ms(13_100) }),
            "what is loaded stays"
        );
        assert_eq!(f.step(&p, paused, 17_000, t + ms(8000)), None);
        // Play goes on at once, without loading anything.
        let r = two(room(1, true, 13_000, 18_000));
        assert_eq!(f.step(&r, paused, 18_100, t + ms(9100)), Some(Act::Play));
        assert_eq!(f.step(&r, deck(true, 13_200), 18_200, t + ms(9200)), None);
        let mut j = two(room(1, true, 40_000, 19_000));
        j.jump = 1;
        j.now.as_mut().unwrap().hold = true;
        let a = f.step(&j, deck(true, 14_000), 19_100, t + ms(10_100));
        assert_eq!(a, Some(Act::Prepare { at: ms(40_000) }));
    }
    #[test]
    fn the_quickest_answer_tells_the_time() {
        let mut c = Clock::default();
        for (server, late) in [(10_000, 400), (20_000, 60), (30_000, 900)] {
            c.heard(server, server - 5000 + late);
        }
        assert_eq!(c.now(35_000), 39_940);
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
            assert_eq!(
                f.step(&r, over, 50, t + ms(50)),
                None,
                "about the track before"
            );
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
