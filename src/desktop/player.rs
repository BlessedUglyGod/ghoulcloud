//! The deck: one audio thread that plays, pauses, seeks and moves on by itself.
//! Windows stops drawing a minimized window, so the end of a track must not depend on it.
use super::{
    api::{self, NoSound},
    live::{self, Live, Pulse},
    tape::Tape,
    Source, Track,
};
use ghoulcloud::hls::Playlist;
use rodio::{OutputStream, OutputStreamHandle, Sink};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

/// After this long on pause the Windows audio stream is closed. Play opens it at the same place.
const PARK: Duration = Duration::from_secs(20);

pub(super) const KNOCK: u32 = 44_100;
/// A short sound that is played over the music.
pub(super) struct Sound {
    pub channels: u16,
    pub rate: u32,
    pub data: Vec<f32>,
}

/// What is on the deck right now. Cheap to copy out, safe to read from any thread.
#[derive(Clone, Debug, Default)]
pub(super) struct Deck {
    pub track: Option<Track>,
    pub playing: bool,
    /// On its way: the track was started, its first sound has not come yet.
    pub loading: bool,
    pub length: Option<Duration>,
    /// Nothing follows. True: it came to its end. False: it could not be played.
    pub over: Option<bool>,
    /// The sound is here and waits for Play.
    pub ready: bool,
    /// The first tracks of the list behind it that others could hear as well.
    pub next: Vec<Track>,
    base: Duration,
    since: Option<Instant>,
}
impl Deck {
    pub fn position(&self) -> Duration {
        let p = self.base + self.since.map_or(Duration::ZERO, |t| t.elapsed());
        self.length.map_or(p, |n| p.min(n))
    }
}
#[derive(Clone, Debug)]
pub(super) enum Note {
    /// The deck moved on by itself.
    Next(Track),
    /// Back was pressed on a headset or the keyboard.
    Back(Track),
    /// This file did not play. The deck has already moved on or stopped.
    Skipped(Track, String),
    /// The list ran out: these follow, found for the track with this id.
    More(String, Vec<Track>),
    /// Nobody touched the app for hours: the next track waits on pause.
    Resting,
    /// Nothing is ahead any more.
    Ended,
    Sound(String),
}
/// A button meant for the deck, from the window, the keyboard or a headset.
#[derive(Clone, Copy, Debug)]
pub(super) enum Press {
    Play,
    Pause,
    Next,
    Back,
    Seek(Duration),
}
/// While several people listen together the buttons go to the session instead.
type Taker = Arc<Mutex<Option<Box<dyn Fn(Press) + Send>>>>;
fn taken(t: &Taker, p: Press) -> bool {
    match t.lock().as_deref() {
        Ok(Some(to)) => {
            to(p);
            true
        }
        _ => false,
    }
}
enum Cmd {
    Load(Track),
    /// From a place in the track, playing or not.
    LoadAt(Track, Duration, bool),
    /// Loaded for this place, but silent until Play.
    Prepare(Track, Duration),
    /// Millionths faster or slower, streams only.
    Nudge(i32),
    /// The sound of a hit in the rhythm game, and how loud.
    Knock(Arc<Sound>, f32),
    Play,
    Pause,
    Seek(Duration),
    Volume(f32),
    /// What comes, what was, whether the current one repeats, and whether similar tracks follow.
    Ahead(Vec<Track>, Vec<Track>, bool, bool),
    /// Similar tracks for this one.
    Similar(String, Result<Vec<Track>, String>),
    Next,
    Back,
    /// Somebody is at the window.
    Touch,
    Stop,
    Quit,
    /// From a loader thread: the stream it opened for this turn, and the list for the next jump.
    Ready(u64, Result<(Live, Arc<Playlist>), NoSound>),
}
pub(super) struct Engine {
    tx: mpsc::Sender<Cmd>,
    taker: Taker,
    notes: mpsc::Receiver<Note>,
    deck: Arc<Mutex<Deck>>,
    thread: Option<thread::JoinHandle<()>>,
}
/// For the media keys: works from any thread and without the window.
#[derive(Clone)]
pub(super) struct Remote(mpsc::Sender<Cmd>, Taker);
impl Remote {
    fn send(&self, p: Press, c: Cmd) {
        if !taken(&self.1, p) {
            let _ = self.0.send(c);
        }
    }
    pub(super) fn play(&self) {
        self.send(Press::Play, Cmd::Play)
    }
    pub(super) fn pause(&self) {
        self.send(Press::Pause, Cmd::Pause)
    }
    pub(super) fn next(&self) {
        self.send(Press::Next, Cmd::Next)
    }
    pub(super) fn back(&self) {
        self.send(Press::Back, Cmd::Back)
    }
}
/// The deck itself, for the session that leads it.
pub(super) struct Hand {
    tx: mpsc::Sender<Cmd>,
    deck: Arc<Mutex<Deck>>,
    taker: Taker,
}
impl Hand {
    fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
    pub(super) fn take(&self, to: Option<Box<dyn Fn(Press) + Send>>) {
        if to.is_some() {
            self.send(Cmd::Ahead(vec![], vec![], false, false));
        }
        if let Ok(mut t) = self.taker.lock() {
            *t = to;
        }
    }
    pub(super) fn deck(&self) -> Deck {
        self.deck.lock().map(|d| d.clone()).unwrap_or_default()
    }
    pub(super) fn now(&self) -> ghoulcloud::together::DeckNow {
        let d = self.deck();
        ghoulcloud::together::DeckNow {
            loaded: d.track.is_some(),
            playing: d.playing,
            loading: d.loading,
            ready: d.ready,
            at: d.position(),
            over: d.over,
        }
    }
    pub(super) fn load(&self, t: Track, at: Duration, play: bool) {
        self.send(Cmd::LoadAt(t, at, play))
    }
    pub(super) fn prepare(&self, t: Track, at: Duration) {
        self.send(Cmd::Prepare(t, at))
    }
    pub(super) fn play(&self) {
        self.send(Cmd::Play)
    }
    pub(super) fn nudge(&self, millionths: i32) {
        self.send(Cmd::Nudge(millionths))
    }
    pub(super) fn pause(&self) {
        self.send(Cmd::Pause)
    }
    pub(super) fn seek(&self, to: Duration) {
        self.send(Cmd::Seek(to))
    }
    pub(super) fn stop(&self) {
        self.send(Cmd::Stop)
    }
}
impl Engine {
    pub(super) fn remote(&self) -> Remote {
        Remote(self.tx.clone(), self.taker.clone())
    }
    pub(super) fn hand(&self) -> Hand {
        Hand {
            tx: self.tx.clone(),
            deck: self.deck.clone(),
            taker: self.taker.clone(),
        }
    }
    fn press(&self, p: Press, c: Cmd) {
        if !taken(&self.taker, p) {
            self.send(c);
        }
    }
    /// `wake` runs after a note, `told` after every real change of what is audible.
    pub(super) fn new(
        volume: f32,
        wake: impl Fn() + Send + 'static,
        told: impl Fn(&Deck) + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let (note_tx, notes) = mpsc::channel();
        let deck = Arc::new(Mutex::new(Deck::default()));
        let shared = deck.clone();
        let back = tx.clone();
        let thread = thread::Builder::new()
            .name("deck".into())
            .spawn(move || {
                Worker {
                    rx,
                    back,
                    turn: 0,
                    newest: Arc::default(),
                    fetched: None,
                    touched: Instant::now(),
                    found: HashSet::new(),
                    pulse: None,
                    list: None,
                    late: Duration::ZERO,
                    hold: false,
                    offset: Duration::ZERO,
                    notes: note_tx,
                    shared,
                    deck: Deck::default(),
                    ahead: vec![],
                    behind: vec![],
                    repeat: false,
                    endless: false,
                    asked: None,
                    bad: false,
                    volume,
                    out: None,
                    sink: None,
                    paused_at: None,
                    wake: Box::new(wake),
                    told: Box::new(told),
                }
                .run()
            })
            .ok();
        Self {
            tx,
            taker: Taker::default(),
            notes,
            deck,
            thread,
        }
    }
    pub(super) fn deck(&self) -> Deck {
        self.deck.lock().map(|d| d.clone()).unwrap_or_default()
    }
    pub(super) fn note(&self) -> Option<Note> {
        self.notes.try_recv().ok()
    }
    fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
    pub(super) fn load(&self, t: Track) {
        self.send(Cmd::Load(t))
    }
    pub(super) fn play(&self) {
        self.press(Press::Play, Cmd::Play)
    }
    pub(super) fn pause(&self) {
        self.press(Press::Pause, Cmd::Pause)
    }
    pub(super) fn seek(&self, to: Duration) {
        self.press(Press::Seek(to), Cmd::Seek(to))
    }
    pub(super) fn volume(&self, v: f32) {
        self.send(Cmd::Volume(v))
    }
    pub(super) fn ahead(&self, tracks: Vec<Track>, behind: Vec<Track>, repeat: bool) {
        // A session decides what comes next, not the own list.
        if self.taker.lock().is_ok_and(|t| t.is_none()) {
            self.send(Cmd::Ahead(tracks, behind, repeat, true))
        }
    }
    /// On the deck from its start, on pause.
    pub(super) fn show(&self, t: Track) {
        self.send(Cmd::LoadAt(t, Duration::ZERO, false))
    }
    /// Nothing follows the track on the deck, until the next plan comes.
    pub(super) fn alone(&self) {
        self.send(Cmd::Ahead(vec![], vec![], false, false))
    }
    /// Fetched and ready to start at a moment, silent until Play.
    pub(super) fn prepare(&self, t: Track) {
        self.send(Cmd::Prepare(t, Duration::ZERO))
    }
    pub(super) fn knock(&self, grade: u8, kit: ghoulcloud::rhythm::Kit, key: u16, loud: u8) {
        let sound = Sound {
            channels: 1,
            rate: KNOCK,
            data: ghoulcloud::rhythm::knock(KNOCK, grade, kit, key),
        };
        self.sound(Arc::new(sound), loud)
    }
    pub(super) fn sound(&self, sound: Arc<Sound>, loud: u8) {
        self.send(Cmd::Knock(sound, loud as f32 / 100.))
    }
    pub(super) fn stop(&self) {
        self.send(Cmd::Stop)
    }
    pub(super) fn touch(&self) {
        self.send(Cmd::Touch)
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        self.send(Cmd::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct Worker {
    rx: mpsc::Receiver<Cmd>,
    back: mpsc::Sender<Cmd>,
    /// Counts starts and jumps. An answer for an older turn is thrown away.
    turn: u64,
    /// The same number for the loaders, and when the last one began.
    newest: Arc<AtomicU64>,
    fetched: Option<Instant>,
    touched: Instant,
    /// Tracks nobody asked for: they came as similar ones.
    found: HashSet<String>,
    /// Only for streams: how the current one is doing, and its list of pieces.
    pulse: Option<Pulse>,
    list: Option<(String, Arc<Playlist>)>,
    late: Duration,
    /// The stream that comes is not to start by itself.
    hold: bool,
    /// Where in the track the current sink began. Files are sought inside the sink instead.
    offset: Duration,
    notes: mpsc::Sender<Note>,
    shared: Arc<Mutex<Deck>>,
    deck: Deck,
    ahead: Vec<Track>,
    behind: Vec<Track>,
    repeat: bool,
    /// Similar tracks follow when the list runs out.
    endless: bool,
    /// The last track such were looked for, and when.
    asked: Option<(String, Instant)>,
    /// The last thing that happened was a track that does not play.
    bad: bool,
    volume: f32,
    out: Option<(OutputStream, OutputStreamHandle)>,
    sink: Option<Sink>,
    paused_at: Option<Instant>,
    wake: Box<dyn Fn() + Send>,
    told: Box<dyn Fn(&Deck) + Send>,
}
/// Loudness is heard roughly as the square of the amplitude, so half the slider sounds like half.
fn gain(v: f32) -> f32 {
    v.clamp(0., 1.).powi(2)
}
enum Bad {
    File(String),
    Device(String),
}
impl Worker {
    fn run(mut self) {
        loop {
            // Asleep until the next command, or until something is due.
            let wait = if self.deck.playing {
                let left = self
                    .deck
                    .length
                    .map(|n| n.saturating_sub(self.deck.position()));
                Some(left.unwrap_or(Duration::from_millis(200)).clamp(
                    Duration::from_millis(15),
                    Duration::from_millis(if self.pulse.is_some() { 250 } else { 1000 }),
                ))
            } else {
                self.paused_at
                    .map(|t| (t + PARK).saturating_duration_since(Instant::now()))
            };
            let cmd = match wait {
                Some(w) => match self.rx.recv_timeout(w) {
                    Ok(c) => Some(c),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(_) => return,
                },
                None => match self.rx.recv() {
                    Ok(c) => Some(c),
                    Err(_) => return,
                },
            };
            match cmd {
                Some(Cmd::Quit) => {
                    self.halt();
                    self.deck.playing = false;
                    self.tell();
                    return;
                }
                Some(c) => self.obey(c),
                None => {}
            }
            if self.deck.playing {
                if self.sink.as_ref().is_none_or(|s| s.empty()) {
                    self.finished();
                } else {
                    // Correct the clock from the samples that were really played.
                    self.clock();
                    self.watch();
                    if self.ahead.len() < 2 && !self.repeat && !self.bad {
                        self.look_for_more();
                    }
                }
            } else if self.paused_at.is_some_and(|t| t.elapsed() >= PARK) {
                self.halt();
                self.paused_at = None;
            }
        }
    }
    fn obey(&mut self, c: Cmd) {
        use Cmd::{Back, Load, Next, Pause, Play, Seek, Touch, Volume};
        if matches!(
            c,
            Load(_) | Play | Pause | Seek(_) | Volume(_) | Next | Back | Touch
        ) {
            self.touched = Instant::now();
        }
        match c {
            Cmd::Touch => {}
            Cmd::Load(t) => {
                if let Err(e) = self.begin(t.clone(), Duration::ZERO, true) {
                    self.failed(t, e);
                }
            }
            Cmd::LoadAt(t, at, true) => {
                self.bad = false;
                if let Err(e) = self.begin(t.clone(), at, true) {
                    self.failed(t, e);
                }
            }
            Cmd::LoadAt(t, at, false) => {
                // Shown on pause. The sound is fetched when it plays on.
                self.quiet();
                self.deck = Deck {
                    length: t.seconds.map(Duration::from_secs),
                    track: Some(t),
                    base: at,
                    ..Deck::default()
                };
                self.tell();
            }
            Cmd::Prepare(t, at) => {
                self.bad = false;
                self.fetch(t, at);
                self.hold = true;
            }
            Cmd::Knock(sound, loud) => {
                if self.volume <= 0. {
                    return;
                }
                if self.out.is_none() {
                    // Tried out in the settings: the device is given back like after a pause.
                    if self.open_sink().is_err() {
                        return;
                    }
                    self.paused_at = Some(Instant::now());
                }
                if let Some((_, out)) = &self.out {
                    let data: Vec<f32> = sound.data.iter().map(|x| x * gain(loud)).collect();
                    let sound = rodio::buffer::SamplesBuffer::new(sound.channels, sound.rate, data);
                    let _ = out.play_raw(sound);
                }
            }
            Cmd::Nudge(n) => {
                if let Some(p) = &self.pulse {
                    p.nudge(n);
                }
            }
            Cmd::Play => {
                // One that was held back starts now, or as soon as it is here.
                if std::mem::take(&mut self.hold) && self.sink.is_some() {
                    self.deck.loading = false;
                }
                if self.deck.playing || self.deck.loading {
                    return;
                }
                if let Some(s) = &self.sink {
                    s.play();
                    self.deck.playing = true;
                    self.deck.over = None;
                    self.paused_at = None;
                    self.clock();
                    self.tell();
                } else if let Some(t) = self.deck.track.clone() {
                    let at = self.deck.base;
                    if let Err(e) = self.begin(t.clone(), at, true) {
                        self.failed(t, e);
                    }
                }
            }
            Cmd::Pause => {
                if self.deck.loading && self.sink.is_none() {
                    // Changed their mind before the first sound.
                    self.next_turn();
                    self.deck.loading = false;
                    self.tell();
                }
                if !self.deck.playing {
                    return;
                }
                if let Some(s) = &self.sink {
                    s.pause();
                }
                self.deck.base = self.deck.position();
                self.deck.since = None;
                self.deck.playing = false;
                self.deck.loading = false;
                self.paused_at = Some(Instant::now());
                self.tell();
            }
            Cmd::Seek(to) => {
                let Some(t) = self.deck.track.clone() else {
                    return;
                };
                if matches!(t.source, Source::SoundCloud(_)) {
                    if self.deck.playing || self.deck.loading {
                        self.fetch(t, to);
                    } else {
                        // Paused: the pieces for the new place are fetched when it plays on.
                        self.quiet();
                        self.deck.base = self.deck.length.map_or(to, |n| to.min(n));
                        self.tell();
                    }
                    return;
                }
                if let Some(s) = &self.sink {
                    if s.try_seek(to).is_err() {
                        self.note(Note::Sound("This file cannot be rewound.".into()));
                        return;
                    }
                }
                self.deck.base = self.deck.length.map_or(to, |n| to.min(n));
                self.deck.since = self.deck.playing.then(Instant::now);
                self.tell();
            }
            Cmd::Volume(v) => {
                self.volume = v;
                if let Some(s) = &self.sink {
                    s.set_volume(gain(v));
                }
            }
            Cmd::Next if self.ahead.is_empty() => {
                // Nothing to go to: the first press of the pair only paused, so play on.
                self.obey(Cmd::Play);
            }
            Cmd::Next => self.go_on(),
            Cmd::Back => {
                if self.deck.position() >= Duration::from_secs(4) || self.behind.is_empty() {
                    return self.obey(Cmd::Seek(Duration::ZERO));
                }
                let (Some(t), was) = (self.behind.pop(), self.deck.track.clone()) else {
                    return;
                };
                match self.begin(t.clone(), Duration::ZERO, true) {
                    Ok(()) => {
                        if let Some(was) = was {
                            self.ahead.insert(0, was);
                        }
                        self.note(Note::Back(t));
                    }
                    Err(e) => self.failed(t, e),
                }
            }
            Cmd::Ahead(tracks, behind, repeat, endless) => {
                self.ahead = tracks;
                self.behind = behind;
                self.repeat = repeat;
                self.endless = endless;
                self.publish();
            }
            Cmd::Similar(seed, found) => {
                let now = self.deck.track.as_ref().is_some_and(|t| t.id == seed);
                let here = now || self.ahead.iter().any(|t| t.id == seed);
                let Ok(found) = found else { return };
                if !here || !self.endless || self.ahead.len() > 1 {
                    return;
                }
                self.found.extend(found.iter().map(|t| t.id.clone()));
                self.ahead.extend(found.iter().cloned());
                self.note(Note::More(seed, found));
                // The last track came to its end while these were on their way.
                if self.deck.over == Some(true) {
                    self.go_on();
                }
            }
            Cmd::Stop => {
                self.halt();
                self.deck = Deck::default();
                self.paused_at = None;
                self.tell();
            }
            Cmd::Quit => {}
            Cmd::Ready(turn, _) if turn != self.turn => {}
            Cmd::Ready(_, answer) => {
                let Some(t) = self.deck.track.clone() else {
                    return;
                };
                let done = match answer {
                    Ok((live, list)) => {
                        self.list = Some((t.id.clone(), list));
                        self.put_on(live)
                    }
                    Err(NoSound::Track(e)) => Err(Bad::File(e)),
                    Err(NoSound::Now(e)) => Err(Bad::Device(e)),
                };
                if let Err(e) = done {
                    self.failed(t, e);
                }
            }
        }
    }
    /// One or no track is left: ask SoundCloud for similar ones, off this thread. Works without the
    /// window. The same track is asked about again only after a minute.
    fn look_for_more(&mut self) {
        let on = self.endless && self.touched.elapsed() < api::rest();
        let Some(now) = self.deck.track.as_ref().filter(|_| on) else {
            return;
        };
        let seeds = ghoulcloud::flow::seeds(now, &self.ahead, &self.behind);
        let Some(seed) = seeds.first().cloned() else {
            return;
        };
        let again = |(id, at): &(String, Instant)| *id != seed || at.elapsed().as_secs() >= 60;
        if !self.asked.as_ref().is_none_or(again) {
            return;
        }
        self.asked = Some((seed.clone(), Instant::now()));
        let recent = &self.behind[self.behind.len().saturating_sub(50)..];
        let known = recent.iter().chain([now]).chain(&self.ahead);
        let known: Vec<String> = known.map(|t| t.id.clone()).collect();
        let back = self.back.clone();
        let work = move || {
            let _ = back.send(Cmd::Similar(seed, api::similar(&seeds, &known)));
        };
        let _ = thread::Builder::new().name("similar".into()).spawn(work);
    }
    /// Let go of what sounds now, but keep the device open.
    fn next_turn(&mut self) {
        self.turn += 1;
        self.newest.store(self.turn, Ordering::Release);
    }
    fn quiet(&mut self) {
        self.next_turn();
        self.pulse = None;
        self.late = Duration::ZERO;
        self.hold = false;
        self.deck.ready = false;
        self.paused_at = None;
        if let Some(s) = self.sink.take() {
            s.stop();
        }
    }
    /// Open a catalog track on its own thread. The deck stays free for the next command.
    fn fetch(&mut self, t: Track, at: Duration) {
        self.quiet();
        self.deck = Deck {
            length: t.seconds.map(Duration::from_secs),
            track: Some(t.clone()),
            loading: true,
            base: at,
            ..Deck::default()
        };
        self.tell();
        let (turn, back) = (self.turn, self.back.clone());
        let known = self
            .list
            .take()
            .filter(|(id, _)| *id == t.id)
            .map(|(_, l)| l);
        let newest = self.newest.clone();
        // Next pressed many times in a row: only the track they stop at is asked for.
        let last = self.fetched.replace(Instant::now());
        let hurry = known.is_none() && last.is_some_and(|t| t.elapsed().as_millis() < 900);
        let work = move || {
            if hurry {
                thread::sleep(Duration::from_millis(350));
                if newest.load(Ordering::Acquire) != turn {
                    return;
                }
            }
            let from = at.as_secs_f32();
            // Addresses of the pieces run out after a while: then ask for new ones, once.
            if let Some(l) = known {
                if let Ok(live) = Live::open(l.clone(), from) {
                    let _ = back.send(Cmd::Ready(turn, Ok((live, l))));
                    return;
                }
            }
            let answer = api::stream(&t).map(Arc::new).and_then(|l| {
                Live::open(l.clone(), from)
                    .map(|live| (live, l))
                    .map_err(NoSound::Now)
            });
            let _ = back.send(Cmd::Ready(turn, answer));
        };
        let _ = thread::Builder::new().name("loader".into()).spawn(work);
    }
    /// The first sound is here.
    fn put_on(&mut self, live: Live) -> Result<(), Bad> {
        let pulse = live.pulse();
        let sink = self.open_sink()?;
        sink.append(live);
        self.bad = false;
        self.pulse = Some(pulse);
        self.offset = self.deck.base;
        self.deck.ready = true;
        if self.hold {
            self.sink = Some(sink);
            self.tell();
            return Ok(());
        }
        sink.play();
        self.sink = Some(sink);
        self.deck.playing = true;
        self.deck.loading = false;
        self.deck.since = Some(Instant::now());
        self.tell();
        Ok(())
    }
    /// Show when a stream waits for the network.
    fn watch(&mut self) {
        if let Some(p) = &self.pulse {
            let late = p.waited();
            self.deck.loading = late > self.late;
            self.late = late;
        }
        self.publish();
    }
    fn open_sink(&mut self) -> Result<Sink, Bad> {
        let bad = |e: String| Bad::Device(format!("Audio output unavailable: {e}"));
        if self.out.is_none() {
            self.out = Some(OutputStream::try_default().map_err(|e| bad(e.to_string()))?);
        }
        let handle = &self.out.as_ref().expect("just opened").1;
        let sink = Sink::try_new(handle).map_err(|e| bad(e.to_string()))?;
        sink.set_volume(gain(self.volume));
        sink.pause();
        Ok(sink)
    }
    fn begin(&mut self, t: Track, at: Duration, play: bool) -> Result<(), Bad> {
        if matches!(t.source, Source::SoundCloud(_)) {
            self.fetch(t, at);
            return Ok(());
        }
        let Source::Local(path) = &t.source else {
            return Err(Bad::File("Not a local file".into()));
        };
        let tape = open(path).map_err(Bad::File)?;
        let length = tape.length().or(t.seconds.map(Duration::from_secs));
        let sink = self.open_sink()?;
        sink.append(tape);
        let at = if at.is_zero() || sink.try_seek(at).is_ok() {
            at
        } else {
            Duration::ZERO
        };
        self.quiet();
        self.offset = Duration::ZERO;
        if play {
            sink.play();
        }
        self.sink = Some(sink);
        self.paused_at = None;
        self.deck = Deck {
            track: Some(t),
            playing: play,
            loading: false,
            length,
            base: at,
            since: play.then(Instant::now),
            over: None,
            next: vec![],
            ready: true,
        };
        self.tell();
        Ok(())
    }
    fn failed(&mut self, t: Track, e: Bad) {
        match e {
            Bad::Device(e) => {
                // No device: nothing would play, so do not run through the whole list.
                self.halt();
                self.deck.playing = false;
                self.deck.loading = false;
                self.deck.since = None;
                self.tell();
                self.note(Note::Sound(e));
            }
            Bad::File(e) => {
                self.note(Note::Skipped(t, e));
                self.bad = true;
                self.go_on();
            }
        }
    }
    fn finished(&mut self) {
        if self.pulse.as_ref().is_some_and(Pulse::broken) {
            // The network went away in the middle. Stay at this place, Play tries again.
            let t = self.deck.track.clone();
            self.deck.base = self.deck.position();
            self.list = None;
            if let Some(t) = t {
                self.failed(t, Bad::Device("Could not reach SoundCloud".into()));
            }
            return;
        }
        if self.repeat {
            if let Some(t) = self.deck.track.clone() {
                if self.begin(t, Duration::ZERO, true).is_ok() {
                    return;
                }
            }
        }
        self.bad = false;
        let similar = |t: &Track| self.found.contains(&t.id);
        if self.ahead.first().is_some_and(similar) && self.touched.elapsed() >= api::rest() {
            let next = self.ahead.remove(0);
            self.behind.extend(self.deck.track.take());
            self.obey(Cmd::LoadAt(next.clone(), Duration::ZERO, false));
            self.note(Note::Next(next));
            self.note(Note::Resting);
            return;
        }
        self.go_on();
    }
    fn go_on(&mut self) {
        while !self.ahead.is_empty() {
            let t = self.ahead.remove(0);
            let was = self.deck.track.clone();
            match self.begin(t.clone(), Duration::ZERO, true) {
                Ok(()) => {
                    self.behind.extend(was);
                    self.note(Note::Next(t));
                    return;
                }
                Err(Bad::File(e)) => self.note(Note::Skipped(t, e)),
                Err(e) => {
                    self.failed(t, e);
                    return;
                }
            }
        }
        // The last track stays on the deck at zero: Play starts it again.
        self.halt();
        self.deck.playing = false;
        self.deck.loading = false;
        self.deck.base = Duration::ZERO;
        self.deck.since = None;
        self.deck.over = Some(!self.bad);
        self.tell();
        if !self.bad {
            self.look_for_more();
        }
        self.note(Note::Ended);
    }
    fn halt(&mut self) {
        self.quiet();
        self.out = None;
    }
    fn clock(&mut self) {
        if let Some(s) = &self.sink {
            let late = self.pulse.as_ref().map_or(Duration::ZERO, Pulse::waited);
            let heard = s.get_pos().saturating_sub(late).as_secs_f64();
            let gained = self.pulse.as_ref().map_or(0., Pulse::gained);
            self.deck.base = self.offset + Duration::from_secs_f64((heard + gained).max(0.));
            self.deck.since = self.deck.playing.then(Instant::now);
        }
    }
    fn publish(&self) {
        if let Ok(mut d) = self.shared.lock() {
            *d = self.deck.clone();
            let cloud = |t: &&Track| matches!(t.source, Source::SoundCloud(_));
            d.next = self.ahead.iter().filter(cloud).take(3).cloned().collect();
        }
    }
    fn tell(&self) {
        self.publish();
        (self.told)(&self.deck);
        (self.wake)();
    }
    fn note(&self, n: Note) {
        let _ = self.notes.send(n);
        (self.wake)();
    }
}
fn open(path: &Path) -> Result<Tape, String> {
    if !path.is_file() {
        return Err("The file was moved or deleted".into());
    }
    Tape::open(path)
}
/// A file is worth importing if the deck can really start it.
pub(super) fn plays(path: &Path) -> Result<Option<Duration>, String> {
    open(path).map(|t| t.length())
}

fn silent_wav(path: &Path, millis: u32) -> Result<(), String> {
    let rate = 44_100u32;
    let data = (rate as u64 * millis as u64 / 1000) as u32 * 2;
    let mut w = Vec::with_capacity(44 + data as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data.to_le_bytes());
    w.resize(44 + data as usize, 0);
    std::fs::write(path, w).map_err(|e| e.to_string())
}
/// The shipping deck on the real Windows audio device, with silent files made on the spot.
/// Extra paths are opened, sought and measured without any sound.
pub fn self_test(report: &Path, extra: &[PathBuf]) -> Result<(), String> {
    let mut log = vec![];
    let dir = std::env::temp_dir().join(format!("ghoulcloud-selftest-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), String> {
        let track = |name: &str, ms: u32| -> Result<Track, String> {
            let p = dir.join(name);
            silent_wav(&p, ms)?;
            Ok(Track::local(p))
        };
        let (a, b, c) = (
            track("a.wav", 30_000)?,
            track("b.wav", 700)?,
            track("c.wav", 700)?,
        );
        let broken = Track::local(dir.join("broken.mp3"));
        std::fs::write(dir.join("broken.mp3"), b"this is not music").map_err(|e| e.to_string())?;
        let missing = Track::local(dir.join("missing.flac"));
        let (told_tx, told) = mpsc::channel();
        let e = Engine::new(
            0.,
            || {},
            move |d: &Deck| {
                let _ = told_tx.send(d.playing);
            },
        );
        let until = |what: &str, ok: &dyn Fn(&Deck) -> bool| -> Result<Deck, String> {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(5) {
                let d = e.deck();
                if ok(&d) {
                    return Ok(d);
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(format!("{what}: {:?}", e.deck()))
        };
        let is = |d: &Deck, t: &Track| d.track.as_ref().is_some_and(|x| x.id == t.id);
        e.ahead(
            vec![broken.clone(), b.clone(), missing.clone(), c.clone()],
            vec![],
            false,
        );
        e.load(a.clone());
        let d = until("starts", &|d| {
            is(d, &a) && d.playing && d.position().as_millis() > 200
        })?;
        if d.length.map(|n| n.as_secs()) != Some(30) {
            return Err(format!("length {:?}", d.length));
        }
        log.push("PASS start: position advances on the real output device");
        e.pause();
        let p1 = until("pauses", &|d| !d.playing)?.position();
        thread::sleep(Duration::from_millis(300));
        if e.deck().position() != p1 {
            return Err("position moved on pause".into());
        }
        log.push("PASS pause: position stands still");
        e.seek(Duration::from_secs(20));
        until("seeks on pause", &|d| {
            d.position().as_secs() == 20 && !d.playing
        })?;
        e.play();
        until("resumes at the new place", &|d| {
            d.playing && d.position() > Duration::from_millis(20_100)
        })?;
        e.seek(Duration::from_secs(5));
        until("seeks back", &|d| (5..7).contains(&d.position().as_secs()))?;
        log.push("PASS seek: forward on pause, resume, backward while playing");
        e.volume(0.5);
        e.volume(0.);
        e.seek(Duration::from_millis(29_600));
        until("moves on past a broken file", &|d| is(d, &b) && d.playing)?;
        until("moves on past a missing file", &|d| is(d, &c) && d.playing)?;
        until("stops at the end", &|d| {
            is(d, &c) && !d.playing && d.position().is_zero()
        })?;
        log.push("PASS completion: next track starts without a window, broken and missing files are skipped, the end stops");
        let mut notes = vec![];
        thread::sleep(Duration::from_millis(50));
        while let Some(n) = e.note() {
            notes.push(match n {
                Note::Next(t) => format!("next {}", t.title),
                Note::Skipped(t, _) => format!("skip {}", t.title),
                Note::Ended => "end".into(),
                Note::More(..) => "more".into(),
                Note::Resting => "rest".into(),
                Note::Back(t) => t.title,
                Note::Sound(s) => s,
            });
        }
        if notes != ["skip broken", "next b", "skip missing", "next c", "end"] {
            return Err(format!("notes {notes:?}"));
        }
        e.play();
        until("plays again after the end", &|d| is(d, &c) && d.playing)?;
        e.ahead(vec![], vec![], true);
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(1700) {
            thread::sleep(Duration::from_millis(20));
        }
        until("repeats", &|d| is(d, &c) && d.playing)?;
        log.push("PASS replay and repeat");
        // Keys and headsets, without any window: next, back, and back to the start.
        let keys = e.remote();
        while e.note().is_some() {}
        e.ahead(vec![a.clone(), b.clone()], vec![], false);
        keys.pause();
        keys.next();
        until("next key plays, also from a pause", &|d| {
            is(d, &a) && d.playing
        })?;
        keys.back();
        until("back key", &|d| is(d, &c) && d.playing)?;
        keys.next();
        until("next again", &|d| is(d, &a) && d.playing)?;
        e.seek(Duration::from_secs(10));
        until("inside", &|d| d.position().as_secs() == 10)?;
        keys.back();
        until("back key late in a track", &|d| {
            is(d, &a) && d.position().as_secs() < 2
        })?;
        e.ahead(vec![], vec![], false);
        keys.pause();
        keys.next();
        until("nothing ahead: plays on", &|d| is(d, &a) && d.playing)?;
        log.push("PASS media keys: next, back, back to the start, nothing ahead");
        e.stop();
        until("stops", &|d| d.track.is_none())?;
        drop(e);
        if told.try_iter().last() != Some(false) {
            return Err("closing did not report silence".into());
        }
        log.push("PASS stop and exit report silence");
        super::api::protection_test()?;
        log.push("PASS Windows protection of a made-up sign-in");
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result.map_err(|e| format!("{}\nFAIL {e}", log.join("\n")))?;
    let mut lines: Vec<String> = log.into_iter().map(String::from).collect();
    for path in extra {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let t = probe(path).map_err(|e| format!("{}\nFAIL {name}: {e}", lines.join("\n")))?;
        lines.push(format!("PASS {name}: {t}"));
    }
    std::fs::write(report, lines.join("\n") + "\n").map_err(|e| e.to_string())
}
/// Real tracks of whoever is signed in: loaded, decoded and counted, never played aloud or stored.
pub fn stream_test(report: &Path) -> Result<(), String> {
    let mut s = api::server()
        .as_ref()
        .and_then(api::Session::restore_on_server)
        .ok_or("Sign in first")?;
    let data = s.account_data()?;
    api::set_voice(Some(s));
    let mut out = vec![];
    for (i, t) in data.likes.iter().take(5).enumerate() {
        let r = match api::stream(t) {
            Ok(l) => live::measure(Arc::new(l)),
            Err(NoSound::Track(e) | NoSound::Now(e)) => Err(e),
        };
        out.push(match r {
            Ok(r) => format!("PASS like {}: {r}, stated {:?} s", i + 1, t.seconds),
            Err(e) => format!("FAIL like {}: {e}", i + 1),
        });
    }
    // The shipping deck on the real device, silent.
    let e = Engine::new(0., || {}, |_| {});
    let until = |ok: &dyn Fn(&Deck) -> bool| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(15) {
            if ok(&e.deck()) {
                return true;
            }
            thread::sleep(Duration::from_millis(20));
        }
        false
    };
    let mut check = |what: &str, ok: bool| {
        out.push(format!(
            "{} {what}: {:.1} s",
            if ok { "PASS" } else { "FAIL" },
            e.deck().position().as_secs_f32()
        ));
    };
    let [a, b] = [&data.likes[0], &data.likes[1]];
    let is = |d: &Deck, t: &Track| d.track.as_ref().is_some_and(|x| x.id == t.id);
    e.ahead(vec![b.clone()], vec![], false);
    let begun = Instant::now();
    e.load(a.clone());
    let ok = until(&|d| is(d, a) && d.playing && d.position().as_millis() > 100);
    check(
        &format!("deck starts after {} ms", begun.elapsed().as_millis()),
        ok,
    );
    e.pause();
    let p = until(&|d| !d.playing);
    e.play();
    check("pause and play", p && until(&|d| d.playing));
    let end = e.deck().length.unwrap_or_default();
    e.seek(end.mul_f32(0.5));
    check(
        "jump to the middle",
        until(&|d| d.playing && d.position() > end.mul_f32(0.5)),
    );
    e.pause();
    e.seek(end.saturating_sub(Duration::from_secs(3)));
    let p = until(&|d| !d.playing && d.position() > end.mul_f32(0.9));
    e.play();
    check("jump on pause, then play", p && until(&|d| d.playing));
    check(
        "next track by itself",
        until(&|d| is(d, b) && d.playing && d.position().as_millis() > 100),
    );
    e.stop();
    drop(e);
    std::fs::write(report, out.join("\n") + "\n").map_err(|e| e.to_string())
}
/// Decode, seek forward and back, and count what is left after each jump.
fn probe(path: &Path) -> Result<String, String> {
    use rodio::Source as _;
    let whole = Tape::open(path)?;
    let (ch, rate) = (whole.channels() as f64, whole.sample_rate() as f64);
    let told = whole.length();
    let real = whole.count() as f64 / ch / rate;
    let mut t = Tape::open(path)?;
    let mut left = vec![];
    for at in [0.75, 0.25] {
        t.try_seek(Duration::from_secs_f64(real * at))
            .map_err(|e| format!("seek: {e}"))?;
        let rest = t.by_ref().count() as f64 / ch / rate;
        if (rest - real * (1. - at)).abs() > 0.15 {
            return Err(format!(
                "after a jump to {at} of {real:.2} s, {rest:.2} s are left"
            ));
        }
        left.push(format!("{rest:.2}"));
    }
    Ok(format!(
        "{ch} ch, {rate} Hz, decoded {real:.2} s, stated {:.2} s, left after jumps to 75% and 25%: {} s",
        told.map_or(0., |d| d.as_secs_f64()),
        left.join(" and ")
    ))
}
