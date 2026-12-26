//! What plays next. The hand-made queue always goes first, then the list the listener started from.
//! Pure state: the audio thread and the window both follow it, neither one owns the rules.
use crate::{Source, State, Track};

/// The list a track was started from, split into what is behind and what is ahead.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Flow {
    source: Vec<String>,
    ahead: Vec<String>,
    back: Vec<String>,
    now: Option<String>,
}

fn shuffle(ids: &mut [String], seed: u64) {
    let mut x = seed | 1;
    for i in (1..ids.len()).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        ids.swap(i, (x % (i as u64 + 1)) as usize);
    }
}

impl Flow {
    /// Start `ids[at]`. A seed shuffles everything else; without one the list continues in order.
    pub fn start(&mut self, ids: Vec<String>, at: usize, seed: Option<u64>) {
        let Some(id) = ids.get(at).cloned() else {
            return;
        };
        if let Some(old) = self.now.replace(id.clone()) {
            self.push_back(old);
        }
        self.source = ids;
        self.ahead = self.source[at + 1..].to_vec();
        self.set_shuffle(seed);
    }
    fn push_back(&mut self, id: String) {
        self.back.push(id);
        if self.back.len() > 200 {
            self.back.remove(0);
        }
    }
    pub fn set_shuffle(&mut self, seed: Option<u64>) {
        let at = self
            .now
            .as_ref()
            .and_then(|now| self.source.iter().position(|id| id == now));
        match (seed, at) {
            (Some(seed), _) => {
                self.ahead = self
                    .source
                    .iter()
                    .filter(|id| Some(*id) != self.now.as_ref())
                    .cloned()
                    .collect();
                shuffle(&mut self.ahead, seed);
            }
            (None, Some(at)) => self.ahead = self.source[at + 1..].to_vec(),
            (None, None) => {}
        }
    }
    /// Every track this list speaks of.
    pub fn all(&self) -> impl Iterator<Item = &str> {
        let lists = [&self.source, &self.ahead, &self.back]
            .into_iter()
            .flatten();
        lists.chain(&self.now).map(String::as_str)
    }
    pub fn ahead(&self) -> &[String] {
        &self.ahead
    }
    pub fn now(&self) -> Option<&str> {
        self.now.as_deref()
    }
    /// Oldest first.
    pub fn behind(&self) -> &[String] {
        &self.back
    }
    /// The deck moved on to `id`. Queue items are guests and leave the list ahead untouched.
    pub fn step(&mut self, id: &str, from_queue: bool) {
        if let Some(old) = self.now.replace(id.to_owned()) {
            self.push_back(old);
        }
        if !from_queue {
            if let Some(i) = self.ahead.iter().position(|x| x == id) {
                self.ahead.drain(..=i);
            }
        }
    }
    /// Go one track back. The current one returns to the front of what is ahead.
    pub fn step_back(&mut self) -> Option<String> {
        let prev = self.back.pop()?;
        if let Some(now) = self.now.replace(prev.clone()) {
            self.ahead.insert(0, now);
        }
        Some(prev)
    }
    /// Similar tracks that were found for `seed` go to the end. False: the listener has moved on
    /// to something else since.
    pub fn extend(&mut self, seed: &str, ids: &[String]) -> bool {
        let here = self.now.as_deref() == Some(seed) || self.ahead.iter().any(|x| x == seed);
        if here {
            self.source.extend_from_slice(ids);
            self.ahead.extend_from_slice(ids);
        }
        here
    }
    pub fn forget(&mut self, id: &str) {
        self.source.retain(|x| x != id);
        self.ahead.retain(|x| x != id);
        self.back.retain(|x| x != id);
    }
}

/// Whose stations to ask for when the list runs out: the last track to come, then what was heard
/// before it. Empty when the listener's own files play, they have no station.
pub fn seeds(now: &Track, ahead: &[Track], behind: &[Track]) -> Vec<String> {
    let cloud = |t: &&Track| matches!(t.source, Source::SoundCloud(_));
    if !cloud(&ahead.last().unwrap_or(now)) {
        return vec![];
    }
    let near = ahead.iter().rev().chain([now]);
    let mut out: Vec<String> = vec![];
    for t in near.chain(behind.iter().rev()).filter(cloud) {
        if !out.contains(&t.id) {
            out.push(t.id.clone());
        }
    }
    out.truncate(4);
    out
}

/// Pause pressed twice in a row means the next track, as on most headsets with one button.
#[derive(Default)]
pub struct DoublePress(Option<std::time::Instant>);
impl DoublePress {
    pub const WITHIN: std::time::Duration = std::time::Duration::from_millis(450);
    /// True for the second press of a pair. A third press starts a new pair.
    pub fn press(&mut self, now: std::time::Instant) -> bool {
        let double = self
            .0
            .is_some_and(|t| now.saturating_duration_since(t) <= Self::WITHIN);
        self.0 = (!double).then_some(now);
        double
    }
}

impl State {
    /// Where Back leads without asking the window, oldest first.
    pub fn passed(&self, flow: &Flow, limit: usize) -> Vec<Track> {
        let from = flow.behind().len().saturating_sub(limit);
        flow.behind()[from..]
            .iter()
            .filter_map(|id| self.playable(id).cloned())
            .collect()
    }
    pub fn playable(&self, id: &str) -> Option<&Track> {
        self.find(id).filter(|t| !matches!(t.source, Source::Demo))
    }
    /// Everything the deck may play without asking the window: the queue, then the list.
    pub fn planned(&self, flow: &Flow, limit: usize) -> Vec<Track> {
        self.queue
            .iter()
            .chain(flow.ahead())
            .filter_map(|id| self.playable(id).cloned())
            .take(limit)
            .collect()
    }
    /// The listener pressed Next.
    pub fn advance(&mut self, flow: &mut Flow) -> Option<Track> {
        let next = self.planned(flow, 1).pop()?;
        self.moved_to(flow, &next.id);
        Some(next)
    }
    /// The deck reports what it is playing now, after a track ended or a broken file was skipped.
    pub fn moved_to(&mut self, flow: &mut Flow, id: &str) {
        let queued = self.queue.iter().position(|x| x == id);
        if let Some(i) = queued {
            self.queue.remove(i);
        }
        flow.step(id, queued.is_some());
    }
    /// The deck could not play it: the queue lets it go, the library keeps it.
    pub fn skipped(&mut self, id: &str) {
        if let Some(i) = self.queue.iter().position(|x| x == id) {
            self.queue.remove(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn desk(names: &[&str]) -> (State, Vec<String>) {
        let mut s = State::default();
        for n in names {
            s.add_local(format!("{n}.wav").into());
        }
        let ids = s.tracks.iter().map(|t| t.id.clone()).collect();
        (s, ids)
    }
    #[test]
    fn list_continues_after_the_clicked_track() {
        let (mut s, ids) = desk(&["a", "b", "c", "d"]);
        let mut f = Flow::default();
        f.start(ids.clone(), 1, None);
        assert_eq!(f.ahead(), &ids[2..]);
        assert_eq!(s.advance(&mut f).unwrap().id, ids[2]);
        assert_eq!(s.advance(&mut f).unwrap().id, ids[3]);
        assert!(s.advance(&mut f).is_none(), "the list ends, nothing loops");
        assert_eq!(f.now(), Some(ids[3].as_str()));
    }
    #[test]
    fn queue_goes_first_and_the_list_resumes() {
        let (mut s, ids) = desk(&["a", "b", "c", "guest"]);
        let mut f = Flow::default();
        f.start(ids[..3].to_vec(), 0, None);
        s.enqueue(&ids[3]);
        let plan: Vec<_> = s.planned(&f, 9).into_iter().map(|t| t.id).collect();
        assert_eq!(plan, [&ids[3], &ids[1], &ids[2]].map(Clone::clone));
        assert_eq!(s.advance(&mut f).unwrap().id, ids[3]);
        assert!(s.queue.is_empty());
        assert_eq!(s.advance(&mut f).unwrap().id, ids[1]);
    }
    #[test]
    fn previous_and_next_are_symmetric() {
        let (mut s, ids) = desk(&["a", "b", "c"]);
        let mut f = Flow::default();
        assert!(f.step_back().is_none());
        f.start(ids.clone(), 0, None);
        s.advance(&mut f);
        assert_eq!(f.step_back(), Some(ids[0].clone()));
        assert_eq!(s.advance(&mut f).unwrap().id, ids[1]);
        assert_eq!(s.advance(&mut f).unwrap().id, ids[2]);
    }
    #[test]
    fn shuffle_keeps_every_track_and_turns_off_cleanly() {
        let (_, ids) = desk(&["a", "b", "c", "d", "e", "f", "g", "h"]);
        let mut f = Flow::default();
        f.start(ids.clone(), 2, Some(77));
        let mut got = f.ahead().to_vec();
        assert_ne!(got, ids[3..].to_vec());
        got.push(ids[2].clone());
        got.sort();
        let mut all = ids.clone();
        all.sort();
        assert_eq!(got, all);
        f.set_shuffle(None);
        assert_eq!(f.ahead(), &ids[3..]);
    }
    #[test]
    fn deck_skips_a_broken_file_and_the_plan_follows() {
        let (mut s, ids) = desk(&["a", "broken", "c", "d"]);
        let mut f = Flow::default();
        f.start(ids.clone(), 0, None);
        s.moved_to(&mut f, &ids[2]);
        assert_eq!(f.ahead(), &ids[3..]);
        s.enqueue(&ids[1]);
        s.enqueue(&ids[0]);
        s.skipped(&ids[1]);
        s.moved_to(&mut f, &ids[0]);
        assert!(s.queue.is_empty());
        assert_eq!(f.ahead(), &ids[3..]);
    }
    #[test]
    fn files_and_catalog_tracks_share_one_plan() {
        let (mut s, ids) = desk(&["a", "b"]);
        let link = Track {
            id: "sc:1".into(),
            title: "link".into(),
            artist: "x".into(),
            seconds: None,
            cover_url: None,
            facts: Default::default(),
            source: Source::SoundCloud("https://soundcloud.com/a/b".into()),
        };
        let mut f = Flow::default();
        f.start(vec![ids[0].clone(), "sc:1".into(), ids[1].clone()], 0, None);
        assert_eq!(s.planned(&f, 9).len(), 1, "unknown ids are passed over");
        s.meet(&[link]);
        assert_eq!(s.advance(&mut f).unwrap().id, "sc:1");
        s.drop_cloud();
        assert_eq!(s.advance(&mut f).unwrap().id, ids[1]);
    }
    #[test]
    fn two_quick_presses_are_one_command() {
        use std::time::{Duration, Instant};
        let mut d = DoublePress::default();
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        assert!(!d.press(at(0)));
        assert!(d.press(at(300)));
        assert!(!d.press(at(500)), "the third press is a first one again");
        assert!(d.press(at(900)));
        assert!(!d.press(at(3000)));
        assert!(!d.press(at(3500)), "too slow");
    }
    #[test]
    fn what_is_behind_is_known_in_order() {
        let (mut s, ids) = desk(&["a", "b", "c"]);
        let mut f = Flow::default();
        f.start(ids.clone(), 0, None);
        s.advance(&mut f);
        s.advance(&mut f);
        let names: Vec<_> = s.passed(&f, 9).into_iter().map(|t| t.id).collect();
        assert_eq!(names, ids[..2]);
        assert_eq!(s.passed(&f, 1)[0].id, ids[1]);
    }
    #[test]
    fn the_list_goes_on_with_similar_tracks() {
        let (mut s, ids) = desk(&["a", "b", "c", "d"]);
        let mut f = Flow::default();
        f.start(ids[..2].to_vec(), 0, None);
        assert!(f.extend(&ids[1], &ids[2..]));
        assert_eq!(f.ahead(), &ids[1..]);
        f.set_shuffle(Some(5));
        f.set_shuffle(None);
        assert_eq!(f.ahead(), &ids[1..], "shuffle knows the new ones too");
        s.advance(&mut f);
        assert!(!f.extend(&ids[0], &ids[..1]), "an answer for an old list");
    }
    #[test]
    fn stations_are_asked_for_catalog_tracks_only() {
        let cloud = |n: &str| Track {
            id: n.into(),
            source: Source::SoundCloud(String::new()),
            ..Track::local("x".into())
        };
        let (a, b, c) = (cloud("a"), cloud("b"), cloud("c"));
        let file = Track::local("f.wav".into());
        assert_eq!(
            seeds(&b, &[c.clone()], &[a.clone(), b.clone()]),
            ["c", "b", "a"]
        );
        assert_eq!(seeds(&b, &[], &[a.clone()]), ["b", "a"]);
        assert!(seeds(&file, &[], &[a.clone()]).is_empty());
        assert!(seeds(&a, &[file], &[]).is_empty());
    }
    #[test]
    fn removed_track_leaves_the_plan() {
        let (mut s, ids) = desk(&["a", "b", "c"]);
        let mut f = Flow::default();
        f.start(ids.clone(), 0, None);
        s.remove(&ids[1]);
        f.forget(&ids[1]);
        assert_eq!(s.advance(&mut f).unwrap().id, ids[2]);
        assert_eq!(f.step_back(), Some(ids[0].clone()));
    }
}
