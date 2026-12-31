//! Listening together: talks to the server and keeps the deck in step with the others.
//! Runs on its own threads, so a minimized window changes nothing. The rules are in together.rs.
use super::{
    api,
    discord::{Room as Card, Teller},
    player::{Hand, Press},
};
use ghoulcloud::{
    flow,
    together::{Act, Clock, Follower, Op, Song, View},
    Track,
};
use serde_json::{json, Value};
use std::{
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

/// Who takes part: the sign-in, the name others see, and whether they may see it in the list.
#[derive(Clone)]
pub(super) struct Me {
    pub session: api::Session,
    pub name: String,
    pub visible: bool,
    pub urn: Option<String>,
}
enum Msg {
    Me(Option<Me>),
    Ask(Op),
    Press(Press),
    Answer(Kind, Result<View, String>),
    Found(String, Vec<Track>),
    Quit,
}
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Wait,
    Asked,
}
struct Job(Me, Value);
#[derive(Default)]
struct Shown {
    view: Arc<View>,
    notice: Option<String>,
}
pub(super) struct Party {
    tx: mpsc::Sender<Msg>,
    shown: Arc<Mutex<Shown>>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Party {
    pub(super) fn new(hand: Hand, card: Teller, wake: impl Fn() + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        let shown = Arc::new(Mutex::new(Shown::default()));
        let worker = Worker {
            waiter: desk(tx.clone(), Kind::Wait),
            asker: desk(tx.clone(), Kind::Asked),
            back: tx.clone(),
            rx,
            hand,
            card,
            shown: shown.clone(),
            wake: Box::new(wake),
            me: None,
            view: View::default(),
            clock: Clock::default(),
            began: Instant::now(),
            traced: None,
            follower: Follower::default(),
            waiting: false,
            failures: 0,
            again: None,
            fresh: true,
            heard: vec![],
            short: None,
            sought: None,
            touched: Instant::now(),
            offered: None,
            explained: false,
        };
        let thread = thread::Builder::new()
            .name("party".into())
            .spawn(move || worker.run())
            .ok();
        Self { tx, shown, thread }
    }
    pub(super) fn me(&self, me: Option<Me>) {
        let _ = self.tx.send(Msg::Me(me));
    }
    pub(super) fn ask(&self, op: Op) {
        let _ = self.tx.send(Msg::Ask(op));
    }
    pub(super) fn view(&self) -> Arc<View> {
        self.shown
            .lock()
            .map(|s| s.view.clone())
            .unwrap_or_default()
    }
    /// Something the listener should read, once.
    pub(super) fn notice(&self) -> Option<String> {
        self.shown.lock().ok()?.notice.take()
    }
}
impl Drop for Party {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
/// A thread that asks the server one thing after the other, in the order they came.
fn desk(back: mpsc::Sender<Msg>, kind: Kind) -> mpsc::Sender<Job> {
    let (tx, rx) = mpsc::channel::<Job>();
    let _ = thread::Builder::new().name("ask".into()).spawn(move || {
        for Job(me, body) in rx {
            let answer = me.session.together(&body, kind == Kind::Wait);
            if back.send(Msg::Answer(kind, answer)).is_err() {
                return;
            }
        }
    });
    tx
}
struct Worker {
    rx: mpsc::Receiver<Msg>,
    back: mpsc::Sender<Msg>,
    waiter: mpsc::Sender<Job>,
    asker: mpsc::Sender<Job>,
    hand: Hand,
    card: Teller,
    shown: Arc<Mutex<Shown>>,
    wake: Box<dyn Fn() + Send>,
    me: Option<Me>,
    view: View,
    clock: Clock,
    began: Instant,
    traced: Option<Instant>,
    follower: Follower,
    waiting: bool,
    failures: u32,
    again: Option<Instant>,
    /// The next question brings the name and wants an answer at once.
    fresh: bool,
    /// What this session played, newest last.
    heard: Vec<Track>,
    /// Since when less than two tracks are left, and the turn in which similar ones were asked for.
    short: Option<Instant>,
    sought: Option<u64>,
    /// When this listener last did something in the session.
    touched: Instant,
    /// When the own music was last offered to those who came, and whether a file was explained.
    offered: Option<Instant>,
    explained: bool,
}
impl Worker {
    fn run(mut self) {
        loop {
            self.listen();
            let wait = match (&self.view.room, self.again) {
                (Some(_), _) if self.follower.impatient() => Duration::from_millis(15),
                (Some(_), _) => Duration::from_millis(100),
                (None, Some(t)) => t.saturating_duration_since(Instant::now()),
                (None, None) => Duration::from_secs(3600),
            };
            match self.rx.recv_timeout(wait) {
                Ok(Msg::Quit) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Ok(Msg::Me(me)) => self.become_me(me),
                Ok(Msg::Ask(op)) => {
                    self.touched = Instant::now();
                    self.ask(op);
                }
                Ok(Msg::Press(p)) => {
                    self.touched = Instant::now();
                    self.press(p);
                }
                Ok(Msg::Found(seed, tracks)) => {
                    let tracks = tracks.iter().filter_map(Song::of).take(50).collect();
                    self.ask(Op::More { seed, tracks });
                }
                Ok(Msg::Answer(kind, answer)) => self.answer(kind, answer),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            self.offer();
            self.follow();
            self.look_for_more();
        }
        // Say goodbye, but never keep the window from closing.
        if let (Some(me), Some(_)) = (self.me.take(), &self.view.room) {
            let _ = me.session.together_bye();
        }
    }
    fn body(me: &Me, more: Value) -> Value {
        let mut b = json!({ "name": me.name, "visible": me.visible, "urn": me.urn });
        if let (Some(b), Value::Object(more)) = (b.as_object_mut(), more) {
            b.extend(more);
        }
        b
    }
    /// Keeps one question open at the server while there is something to hear about.
    fn listen(&mut self) {
        let Some(me) = self.me.clone() else { return };
        if self.waiting || !(me.visible || self.view.room.is_some() || self.fresh) {
            return;
        }
        if self.again.is_some_and(|t| t > Instant::now()) {
            return;
        }
        self.again = None;
        self.waiting = true;
        let room = self.view.room.as_ref();
        let ask = json!({
            "op": "wait",
            "fresh": self.fresh,
            "rev": room.map(|r| r.rev),
            "code": room.map(|r| &r.code),
        });
        self.fresh = false;
        let _ = self.waiter.send(Job(me.clone(), Self::body(&me, ask)));
    }
    fn become_me(&mut self, me: Option<Me>) {
        self.fresh = me.is_some();
        self.again = None;
        self.failures = 0;
        if me.is_none() {
            self.settle(View::default());
        } else if let (true, Some(me)) = (self.waiting, &me) {
            // A question is still open with the old answers: tell the new ones beside it.
            let hello = Self::body(me, json!({ "op": "hello" }));
            let _ = self.asker.send(Job(me.clone(), hello));
        }
        self.me = me;
    }
    fn ask(&mut self, op: Op) {
        let Some(me) = self.me.clone() else { return };
        let body = Self::body(&me, serde_json::to_value(op).unwrap_or_default());
        let _ = self.asker.send(Job(me, body));
    }
    /// A key, a headset button or a button of the window. It counts for everybody.
    fn press(&mut self, p: Press) {
        let Some(room) = &self.view.room else { return };
        let turn = room.turn;
        self.ask(match p {
            Press::Play => Op::Playing { on: true },
            Press::Pause => Op::Playing { on: false },
            Press::Next => Op::Next { turn },
            Press::Back => Op::Back { turn },
            Press::Seek(to) => Op::Seek {
                turn,
                ms: to.as_millis() as u64,
            },
        });
    }
    fn answer(&mut self, kind: Kind, answer: Result<View, String>) {
        if kind == Kind::Wait {
            self.waiting = false;
        }
        if self.me.is_none() {
            return;
        }
        match answer {
            Ok(v) => {
                self.failures = 0;
                let mine = self.began.elapsed().as_millis() as u64;
                self.clock.heard(v.now, mine);
                let mut next = self.view.clone();
                next.take(v);
                self.settle(next);
            }
            Err(e) if kind == Kind::Asked => self.say(e),
            Err(_) => {
                // The network or the server is away. The music goes on, ask again later.
                self.failures += 1;
                let wait = (2u64 << self.failures.min(5)).min(60);
                self.again = Some(Instant::now() + Duration::from_secs(wait));
            }
        }
    }
    fn say(&self, notice: String) {
        if let Ok(mut s) = self.shown.lock() {
            s.notice = Some(notice);
        }
        (self.wake)();
    }
    /// What is known now. Takes the deck over for a session and gives it back after one.
    fn settle(&mut self, view: View) {
        // Who waits alone keeps the own music. The session takes the deck with its first track.
        let (was, is) = (self.view.shared(), view.shared());
        if view.room.is_none() {
            (self.offered, self.explained) = (None, false);
        }
        if !was && is {
            self.follower = match &view.room {
                Some(r) if self.plays_already(r) => Follower::going(r),
                _ => Follower::default(),
            };
            self.heard.clear();
            (self.short, self.sought) = (None, None);
            self.touched = Instant::now();
            let back = self.back.clone();
            self.hand.take(Some(Box::new(move |p| {
                let _ = back.send(Msg::Press(p));
            })));
        } else if was && !is {
            self.hand.take(None);
        }
        let card = view.room.as_ref().map(|r| Card {
            code: r.code.clone(),
            members: r.members.len(),
        });
        self.card.room(card);
        self.view = view;
        if let Ok(mut s) = self.shown.lock() {
            if *s.view != self.view {
                s.view = Arc::new(self.view.clone());
                drop(s);
                (self.wake)();
            }
        }
    }
    /// The deck is where the session is: then it was our music, and it is not interrupted.
    fn plays_already(&self, room: &ghoulcloud::together::Room) -> bool {
        let Some(c) = &room.now else { return false };
        let d = self.hand.deck();
        let same = d.track.map(|t| t.id) == c.track.track().map(|t| t.id);
        let server = self.clock.now(self.began.elapsed().as_millis() as u64);
        let run = if c.playing {
            server.saturating_sub(c.since)
        } else {
            0
        };
        let here = self.hand.now().at.as_millis() as u64;
        same && d.playing == c.playing && here.abs_diff(c.at + run) < 3000
    }
    /// Somebody came to the session of this listener: what plays here goes on for all.
    fn offer(&mut self) {
        let Some(room) = &self.view.room else { return };
        if !room.idle() || room.members.len() < 2 || !room.led_by(&self.view.id) {
            return;
        }
        if self
            .offered
            .is_some_and(|t| t.elapsed() < Duration::from_secs(4))
        {
            return;
        }
        let d = self.hand.deck();
        // A stream that is still on its way has no place to tell yet.
        let Some(t) = d.track.as_ref().filter(|_| d.over.is_none() && !d.loading) else {
            return;
        };
        let Some(track) = Song::of(t) else {
            if !std::mem::replace(&mut self.explained, true) {
                self.say("Others cannot hear a file from this PC, the session starts with your next SoundCloud track".into());
            }
            return;
        };
        let op = Op::Host {
            track,
            ms: d.position().as_millis() as u64,
            when: self.clock.now(self.began.elapsed().as_millis() as u64),
            playing: d.playing,
            after: d.next.iter().filter_map(Song::of).collect(),
        };
        self.offered = Some(Instant::now());
        self.ask(op);
    }
    /// The list runs out: the first of the listeners finds similar tracks for everybody, the next
    /// one only when that brought nothing. Who has not touched the session for hours does not.
    fn look_for_more(&mut self) {
        let Some(room) = &self.view.room else { return };
        let Some(now) = room.now.as_ref().and_then(|n| n.track.track()) else {
            return;
        };
        if self.heard.last().is_none_or(|t| t.id != now.id) {
            self.heard.push(now.clone());
            if self.heard.len() > 50 {
                self.heard.remove(0);
            }
        }
        let queue = self.view.queue();
        let left = |i: &ghoulcloud::together::Item| if i.track.is_some() { 1 } else { i.left };
        if queue.iter().map(left).sum::<usize>() > 1 {
            self.short = None;
            return;
        }
        let since = self.short.get_or_insert_with(Instant::now).elapsed();
        let place = room.members.iter().position(|m| m.id == self.view.id);
        if since < Duration::from_secs(8 * place.unwrap_or(0) as u64)
            || self.sought == Some(room.turn)
            || self.touched.elapsed() >= api::rest()
        {
            return;
        }
        self.sought = Some(room.turn);
        let ahead: Vec<Track> = queue
            .iter()
            .filter_map(|i| i.track.as_ref()?.track())
            .collect();
        let seeds = flow::seeds(&now, &ahead, &self.heard);
        let known = self.heard.iter().chain(&ahead).map(|t| t.id.clone());
        let known: Vec<String> = known.collect();
        let Some(seed) = seeds.first().and_then(|s| s.strip_prefix("sc:")) else {
            return;
        };
        let (seed, back) = (seed.to_owned(), self.back.clone());
        let work = move || {
            if let Ok(found) = api::similar(&seeds, &known) {
                let _ = back.send(Msg::Found(seed, found));
            }
        };
        let _ = thread::Builder::new().name("similar".into()).spawn(work);
    }
    /// For the tests with two copies of the app: what was done, and how far apart we are.
    fn trace(&mut self, room: &ghoulcloud::together::Room, server: u64, act: Option<Act>) {
        let place = || api::other_profile().and_then(|_| std::env::var_os("GHOULCLOUD_TEST_SYNC"));
        if act.is_none() && self.traced.is_some_and(|t| t.elapsed().as_millis() < 500) {
            return;
        }
        self.traced = Some(Instant::now());
        let (Some(file), Some(c)) = (place(), &room.now) else {
            return;
        };
        let at = self.hand.now().at.as_millis() as i64;
        let due = c.at as i64
            + if c.playing {
                server as i64 - c.since as i64
            } else {
                0
            };
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(file)
        {
            let _ = writeln!(
                f,
                "{server} turn {} at {at} due {due} apart {} {act:?}",
                room.turn,
                due - at
            );
        }
    }
    fn follow(&mut self) {
        let Some(room) = self.view.room.clone().filter(|r| !r.idle()) else {
            return;
        };
        let now = Instant::now();
        let server = self.clock.now(self.began.elapsed().as_millis() as u64);
        let act = self.follower.step(&room, self.hand.now(), server, now);
        self.trace(&room, server, act);
        let turn = room.turn;
        match act {
            None => {}
            Some(Act::Load { at, play }) => match room.now.as_ref().and_then(|n| n.track.track()) {
                Some(t) => self.hand.load(t, at, play),
                None => self.ask(Op::Failed { turn }),
            },
            Some(Act::Prepare { at }) => match room.now.as_ref().and_then(|n| n.track.track()) {
                Some(t) => self.hand.prepare(t, at),
                None => self.ask(Op::Failed { turn }),
            },
            Some(Act::Play) => self.hand.play(),
            Some(Act::Nudge(n)) => self.hand.nudge(n),
            Some(Act::Ready) => self.ask(Op::Ready { turn }),
            Some(Act::Here { at }) => self.ask(Op::Here {
                turn,
                ms: at.as_millis() as u64,
            }),
            Some(Act::Pause { at }) => {
                let here = self.hand.now().at;
                self.hand.pause();
                // A jump throws away what is loaded: only when the place is another one.
                if at.abs_diff(here) > Duration::from_millis(200) {
                    self.hand.seek(at);
                }
            }
            Some(Act::Seek { at }) => self.hand.seek(at),
            Some(Act::Clear) => self.hand.stop(),
            Some(Act::Ended) => self.ask(Op::Next { turn }),
            Some(Act::Failed) => {
                self.say("This track does not play here, the others hear it".into());
                self.ask(Op::Failed { turn });
            }
        }
    }
}
