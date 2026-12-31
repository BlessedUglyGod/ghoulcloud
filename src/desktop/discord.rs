//! Discord Rich Presence over Discord's own local pipe. A separate thread: it hears about the deck
//! from the audio thread, not from the window. No token, no account access, no Discord setting changed.
pub(super) use ghoulcloud::presence::Room;
use ghoulcloud::presence::{self as rp, Pace, Playing, Prefs};
use serde_json::Value;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::windows::io::AsRawHandle,
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[link(name = "kernel32")]
extern "system" {
    fn PeekNamedPipe(
        pipe: *mut core::ffi::c_void,
        buffer: *mut u8,
        size: u32,
        read: *mut u32,
        available: *mut u32,
        left: *mut u32,
    ) -> i32;
}
/// What Settings may truthfully say about the connection.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Link {
    Off,
    /// Turned on, nothing is playing.
    Ready,
    /// Discord accepted the card.
    Shown,
    /// No Discord pipe on this PC right now.
    Closed,
    Refused(String),
}
enum Msg {
    Now(Option<Playing>),
    Prefs(Prefs, bool),
    Room(Option<Room>),
    Round(Option<rp::Round>),
    Quit,
}
/// Handed to the audio thread.
#[derive(Clone)]
pub(super) struct Teller(mpsc::Sender<Msg>);
impl Teller {
    pub(super) fn tell(&self, now: Option<Playing>) {
        let _ = self.0.send(Msg::Now(now));
    }
    pub(super) fn room(&self, room: Option<Room>) {
        let _ = self.0.send(Msg::Room(room));
    }
}
pub(super) struct Discord {
    tx: mpsc::Sender<Msg>,
    link: Arc<Mutex<Link>>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Discord {
    /// The rhythm game was opened or left.
    pub(super) fn round(&self, round: Option<rp::Round>) {
        let _ = self.tx.send(Msg::Round(round));
    }
    /// `joined` gets the code when an invitation was accepted in Discord.
    pub(super) fn new(
        prefs: Prefs,
        russian: bool,
        wake: impl Fn() + Send + 'static,
        joined: impl Fn(String) + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let link = Arc::new(Mutex::new(Link::Off));
        let shared = link.clone();
        let thread = thread::Builder::new()
            .name("discord".into())
            .spawn(move || {
                Service {
                    rx,
                    link: shared,
                    prefs,
                    russian,
                    now: None,
                    room: None,
                    round: None,
                    joined: Box::new(joined),
                    pipe: None,
                    shown: None,
                    pace: Pace::default(),
                    failures: 0,
                    retry: None,
                    refused: None,
                    wake: Box::new(wake),
                }
                .run()
            })
            .ok();
        Self { tx, link, thread }
    }
    pub(super) fn teller(&self) -> Teller {
        Teller(self.tx.clone())
    }
    pub(super) fn set(&self, prefs: Prefs, russian: bool) {
        super::invite_link::register(prefs.enabled);
        let _ = self.tx.send(Msg::Prefs(prefs, russian));
    }
    pub(super) fn link(&self) -> Link {
        self.link.lock().map(|l| l.clone()).unwrap_or(Link::Off)
    }
}
impl Drop for Discord {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct Pipe {
    file: File,
    nonce: u64,
    /// Codes of accepted invitations, not handed over yet.
    joins: Vec<String>,
}
enum Trouble {
    Gone,
    Refused(String),
}
/// Tests on a separate profile may talk to a stand-in instead of the real Discord.
fn pipe_name() -> String {
    super::api::other_profile()
        .and_then(|_| std::env::var("GHOULCLOUD_PIPE").ok())
        .unwrap_or_else(|| "discord-ipc".into())
}
/// Whether Discord runs on this PC right now. Nothing is sent.
pub(super) fn here() -> bool {
    if rp::APP_ID.is_empty() {
        return false;
    }
    let name = pipe_name();
    std::fs::read_dir(r"\\.\pipe\").is_ok_and(|all| {
        all.flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with(&name))
    })
}
impl Pipe {
    fn open(app_id: &str) -> Result<Self, Trouble> {
        let name = pipe_name();
        for n in 0..10 {
            let Ok(file) = OpenOptions::new()
                .read(true)
                .write(true)
                .open(format!(r"\\.\pipe\{name}-{n}"))
            else {
                continue;
            };
            let mut p = Self {
                file,
                nonce: 0,
                joins: vec![],
            };
            p.send(rp::HANDSHAKE, &rp::handshake(app_id))?;
            p.answer()?;
            p.send(rp::FRAME, &rp::subscribe())?;
            p.answer()?;
            return Ok(p);
        }
        Err(Trouble::Gone)
    }
    fn send(&mut self, op: u32, v: &Value) -> Result<(), Trouble> {
        self.file
            .write_all(&rp::frame(op, v.to_string().as_bytes()))
            .map_err(|_| Trouble::Gone)
    }
    /// Bytes waiting in the pipe. An error means that Discord closed its side.
    fn waiting(&self) -> Result<u32, Trouble> {
        let mut n = 0u32;
        let ok = unsafe {
            PeekNamedPipe(
                self.file.as_raw_handle().cast(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut n,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            Err(Trouble::Gone)
        } else {
            Ok(n)
        }
    }
    fn exact(&mut self, buf: &mut [u8], end: Instant) -> Result<(), Trouble> {
        let mut at = 0;
        while at < buf.len() {
            let n = self.waiting()? as usize;
            if n == 0 {
                if Instant::now() >= end {
                    return Err(Trouble::Gone);
                }
                thread::sleep(Duration::from_millis(15));
                continue;
            }
            let to = buf.len().min(at + n);
            at += self
                .file
                .read(&mut buf[at..to])
                .map_err(|_| Trouble::Gone)?;
        }
        Ok(())
    }
    /// One real answer. Whatever comes in between is dealt with.
    fn answer(&mut self) -> Result<(), Trouble> {
        while !self.hear()? {}
        Ok(())
    }
    /// Reads one message. True when it is an answer to a question.
    fn hear(&mut self) -> Result<bool, Trouble> {
        let end = Instant::now() + Duration::from_secs(4);
        {
            let mut head = [0u8; 8];
            self.exact(&mut head, end)?;
            let (op, len) = rp::header(head).ok_or(Trouble::Gone)?;
            let mut body = vec![0; len];
            self.exact(&mut body, end)?;
            if op == rp::PING {
                self.file
                    .write_all(&rp::frame(rp::PONG, &body))
                    .map_err(|_| Trouble::Gone)?;
                return Ok(false);
            }
            if let Some(code) = rp::joining(op, &body) {
                self.joins.extend(code);
                return Ok(false);
            }
            if let Some(why) = rp::refusal(op, &body) {
                return Err(Trouble::Refused(why));
            }
            return if op == rp::CLOSE {
                Err(Trouble::Gone)
            } else {
                Ok(true)
            };
        }
    }
    fn show(&mut self, activity: Option<&Value>) -> Result<(), Trouble> {
        self.nonce += 1;
        let v = rp::set_activity(std::process::id(), self.nonce, activity);
        self.send(rp::FRAME, &v)?;
        self.answer()
    }
    /// Read whatever Discord said on its own, notice when it is gone.
    fn listen(&mut self) -> Result<(), Trouble> {
        while self.waiting()? > 0 {
            self.hear()?;
        }
        Ok(())
    }
}

struct Service {
    rx: mpsc::Receiver<Msg>,
    link: Arc<Mutex<Link>>,
    prefs: Prefs,
    russian: bool,
    now: Option<Playing>,
    room: Option<Room>,
    round: Option<rp::Round>,
    joined: Box<dyn Fn(String) + Send>,
    pipe: Option<Pipe>,
    /// The card Discord has accepted.
    shown: Option<Value>,
    pace: Pace,
    failures: u32,
    retry: Option<Instant>,
    /// A refusal holds until the settings change: asking again would not help.
    refused: Option<String>,
    wake: Box<dyn Fn() + Send>,
}
impl Service {
    fn wanted(&self) -> Option<Value> {
        if !self.prefs.enabled || self.refused.is_some() {
            return None;
        }
        let now = self.now.as_ref();
        match &self.room {
            Some(r) => Some(rp::room_activity(now, r, &self.prefs, self.russian)),
            None => match &self.round {
                Some(r) => Some(rp::round_activity(r, &self.prefs, self.russian)),
                None => now.map(|n| rp::activity(n, &self.prefs, self.russian)),
            },
        }
    }
    fn run(mut self) {
        loop {
            if let Some(p) = &mut self.pipe {
                for code in std::mem::take(&mut p.joins) {
                    (self.joined)(code);
                }
            }
            let want = self.wanted();
            let mut wait = None;
            // Connected even without music: an invitation may be accepted at any time.
            let connect = self.pipe.is_none() && self.prefs.enabled && self.refused.is_none();
            if want != self.shown || connect && !rp::APP_ID.is_empty() {
                let now = Instant::now();
                let hold = self.pace.wait(now).max(
                    self.retry
                        .map_or(Duration::ZERO, |t| t.saturating_duration_since(now)),
                );
                if hold.is_zero() {
                    self.update(want);
                    continue;
                }
                wait = Some(hold);
            } else if self.pipe.is_some() {
                // A cheap look: was an invitation accepted, was Discord closed?
                wait = Some(Duration::from_secs(1));
            }
            self.report();
            let msg = match wait {
                None => match self.rx.recv() {
                    Ok(m) => Some(m),
                    Err(_) => break,
                },
                Some(w) => match self.rx.recv_timeout(w) {
                    Ok(m) => Some(m),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(_) => break,
                },
            };
            match msg {
                Some(Msg::Quit) => break,
                Some(Msg::Now(n)) => self.now = n,
                Some(Msg::Room(r)) => self.room = r,
                Some(Msg::Round(r)) => self.round = r,
                Some(Msg::Prefs(p, russian)) => {
                    if p != self.prefs {
                        self.refused = None;
                        self.retry = None;
                        self.failures = 0;
                    }
                    self.prefs = p;
                    self.russian = russian;
                }
                None => {
                    if let Some(p) = &mut self.pipe {
                        if let Err(e) = p.listen() {
                            self.trouble(e);
                        }
                    }
                }
            }
        }
        // Leaving: take the card down instead of waiting for Discord to notice.
        if self.shown.is_some() {
            if let Some(p) = &mut self.pipe {
                let _ = p.show(None);
            }
        }
    }
    fn hang_up(&mut self) {
        self.pipe = None;
        self.shown = None;
    }
    fn trouble(&mut self, e: Trouble) {
        self.hang_up();
        match e {
            Trouble::Gone => {
                self.retry = Some(Instant::now() + rp::retry_after(self.failures));
                self.failures += 1;
            }
            Trouble::Refused(why) => self.refused = Some(why),
        }
    }
    fn update(&mut self, want: Option<Value>) {
        if self.pipe.is_none() {
            match Pipe::open(rp::APP_ID) {
                Ok(p) => self.pipe = Some(p),
                Err(e) => return self.trouble(e),
            }
        }
        let Some(p) = &mut self.pipe else { return };
        if want == self.shown {
            self.failures = 0;
            self.retry = None;
            return;
        }
        self.pace.sent(Instant::now());
        match p.show(want.as_ref()) {
            Ok(()) => {
                self.failures = 0;
                self.retry = None;
                if !self.prefs.enabled {
                    self.pipe = None;
                }
                self.shown = want;
            }
            Err(e) => self.trouble(e),
        }
    }
    fn report(&self) {
        let l = if !self.prefs.enabled {
            Link::Off
        } else if let Some(why) = &self.refused {
            Link::Refused(why.clone())
        } else if self.shown.is_some() {
            Link::Shown
        } else if self.failures > 0 {
            Link::Closed
        } else {
            Link::Ready
        };
        if let Ok(mut now) = self.link.lock() {
            if *now != l {
                *now = l;
                drop(now);
                (self.wake)();
            }
        }
    }
}
