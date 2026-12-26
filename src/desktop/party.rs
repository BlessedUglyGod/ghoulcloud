//! Listening together: talks to the server and keeps the deck in step with the others.
//! Runs on its own threads, so a minimized window changes nothing. The rules are in together.rs.
use super::{
    api,
    discord::{Room as Card, Teller},
    player::{Hand, Press},
};
use ghoulcloud::together::{Act, Follower, Op, View};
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
            clock: (Instant::now(), 0),
            follower: Follower::default(),
            waiting: false,
            failures: 0,
            again: None,
            fresh: true,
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
    /// The server's time at a moment of ours.
    clock: (Instant, u64),
    follower: Follower,
    waiting: bool,
    failures: u32,
    again: Option<Instant>,
    /// The next question brings the name and wants an answer at once.
    fresh: bool,
}
impl Worker {
    fn run(mut self) {
        loop {
            self.listen();
            let wait = match (&self.view.room, self.again) {
                (Some(_), _) => Duration::from_millis(100),
                (None, Some(t)) => t.saturating_duration_since(Instant::now()),
                (None, None) => Duration::from_secs(3600),
            };
            match self.rx.recv_timeout(wait) {
                Ok(Msg::Quit) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Ok(Msg::Me(me)) => self.become_me(me),
                Ok(Msg::Ask(op)) => self.ask(op),
                Ok(Msg::Press(p)) => self.press(p),
                Ok(Msg::Answer(kind, answer)) => self.answer(kind, answer),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            self.follow();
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
                self.clock = (Instant::now(), v.now);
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
        let (was, is) = (self.view.room.is_some(), view.room.is_some());
        if !was && is {
            self.follower = Follower::default();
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
    fn follow(&mut self) {
        let Some(room) = self.view.room.clone() else {
            return;
        };
        let now = Instant::now();
        let server = self.clock.1 + now.duration_since(self.clock.0).as_millis() as u64;
        let act = self.follower.step(&room, self.hand.now(), server, now);
        let turn = room.turn;
        match act {
            None => {}
            Some(Act::Load { at, play }) => match room.now.as_ref().and_then(|n| n.track.track()) {
                Some(t) => self.hand.load(t, at, play),
                None => self.ask(Op::Failed { turn }),
            },
            Some(Act::Pause { at }) => {
                self.hand.pause();
                self.hand.seek(at);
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
