//! What a press means for the deck. Local files play here, catalog links open on SoundCloud.
use super::*;
use ghoulcloud::together::Song;
/// How far ahead the audio thread may go without the window.
const PLAN: usize = 300;
/// How much of a list goes to a session with the track it was started from.
const SHARED: usize = 100;
fn seed() -> u64 {
    unix_ms().wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1
}
impl App {
    pub(super) fn current(&self) -> Option<&Track> {
        self.deck.track.as_ref()
    }
    pub(super) fn is_current(&self, id: &str) -> bool {
        self.current().is_some_and(|t| t.id == id)
    }
    /// The audio thread gets the queue and the rest of the list after every change of either.
    pub(super) fn send_plan(&mut self) {
        let plan = self.state.planned(&self.flow, PLAN);
        let passed = self.state.passed(&self.flow, 50);
        self.engine.ahead(plan, passed, self.state.repeat);
        self.trace_lists();
    }
    /// The one meaning of a click on a track, wherever it is shown.
    pub(super) fn start(&mut self, rows: &[Track], at: usize) {
        let Some(t) = rows.get(at) else { return };
        if self.in_room() && !self.is_current(&t.id) {
            // The list goes on for everybody, in the order it would have here.
            let mut f = Flow::default();
            let ids = rows.iter().map(|r| r.id.clone()).collect();
            f.start(ids, at, self.state.shuffle.then(seed));
            let row = |id: &String| rows.iter().find(|r| r.id == *id);
            let songs = f.ahead().iter().filter_map(row).filter_map(Song::of);
            let after = songs.take(SHARED).collect();
            self.share(t, Some(after));
            return;
        }
        match &t.source {
            Source::Demo => {}
            _ => {
                if self.is_current(&t.id) {
                    self.toggle_transport();
                    return;
                }
                if matches!(&t.source, Source::Local(path) if !path.is_file()) {
                    self.say(
                        "This file was moved or deleted. Import it again from its new place.",
                        "Файл переместили или удалили. Добавь его заново с нового места.",
                    );
                    return;
                }
                self.state.meet(rows);
                let ids: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
                self.flow.start(ids, at, self.state.shuffle.then(seed));
                self.send_plan();
                self.load(t.clone());
            }
        }
    }
    /// Jumps to a moment of this track, and starts it for that if it does not play.
    pub(super) fn play_from(&mut self, t: &Track, at: Duration) {
        if self.is_current(&t.id) {
            self.engine.seek(at);
            self.engine.play();
        } else {
            self.start(std::slice::from_ref(t), 0);
            if self.is_current(&t.id) || !self.in_room() {
                self.engine.seek(at);
            }
        }
    }
    /// The track that plays goes on, and these come after it.
    pub(super) fn follow_with(&mut self, rows: &[Track]) {
        self.state.meet(rows);
        let ids = rows.iter().map(|r| r.id.clone()).collect();
        self.flow.start(ids, 0, self.state.shuffle.then(seed));
        self.send_plan();
    }
    fn load(&mut self, t: Track) {
        self.state.remember(&t.id);
        self.save();
        self.engine.load(t);
    }
    pub(super) fn open_official(&mut self, url: &str) {
        let Some(url) = ghoulcloud::catalog::official_track_url(url) else {
            self.say("Invalid SoundCloud link.", "Неверная ссылка SoundCloud.");
            return;
        };
        // Two players at once is never what the listener wants.
        if self.deck.playing {
            self.engine.pause();
        }
        if api::open_page(url.as_str()).is_err() {
            self.say("Could not open the browser.", "Не удалось открыть браузер.");
        } else {
            self.say(
                "Opened in the official SoundCloud player.",
                "Открыто в официальном плеере SoundCloud.",
            );
        }
    }
    pub(super) fn toggle_transport(&mut self) {
        if self.deck.track.is_some() {
            if self.deck.playing || self.deck.loading {
                self.engine.pause()
            } else {
                self.engine.play()
            }
            return;
        }
        if self.in_room() {
            self.jump(Page::Together);
            return;
        }
        if !self.state.queue.is_empty() {
            self.next();
            return;
        }
        // Nothing on the deck yet: continue with the last heard track, or the newest file.
        let rows: Vec<Track> = self
            .state
            .tracks
            .iter()
            .rev()
            .filter(|t| matches!(t.source, Source::Local(_)))
            .cloned()
            .collect();
        let last = self
            .state
            .recent
            .iter()
            .find_map(|id| rows.iter().position(|t| t.id == *id));
        self.start(&rows, last.unwrap_or(0));
    }
    pub(super) fn has_next(&self) -> bool {
        if self.in_room() {
            return !self.together.queue().is_empty();
        }
        !self.state.planned(&self.flow, 1).is_empty()
    }
    fn turn(&self) -> Option<u64> {
        let room = self.together.room.as_ref();
        room.filter(|r| !r.idle()).map(|r| r.turn)
    }
    pub(super) fn next(&mut self) {
        if let Some(turn) = self.turn() {
            self.party.ask(ghoulcloud::together::Op::Next { turn });
            return;
        }
        if let Some(t) = self.state.advance(&mut self.flow) {
            self.send_plan();
            self.load(t);
        }
    }
    /// Play one of the coming tracks now. The others keep their places.
    pub(super) fn play_ahead(&mut self, t: Track) {
        self.state.moved_to(&mut self.flow, &t.id);
        self.send_plan();
        self.load(t);
    }
    pub(super) fn previous(&mut self) {
        if let Some(turn) = self.turn() {
            self.party.ask(ghoulcloud::together::Op::Back { turn });
            return;
        }
        if self.deck.position().as_secs() < 4 {
            while let Some(id) = self.flow.step_back() {
                if let Some(t) = self.state.playable(&id).cloned() {
                    self.send_plan();
                    self.load(t);
                    return;
                }
            }
        }
        self.engine.seek(Duration::ZERO);
    }
    pub(super) fn seek_to(&mut self, part: f32) {
        if let Some(n) = self.deck.length {
            self.engine.seek(n.mul_f32(part.clamp(0., 1.)));
        }
    }
    pub(super) fn set_volume(&mut self, v: f32) {
        self.state.volume = v.clamp(0., 1.);
        self.muted = None;
        self.engine.volume(self.state.volume);
        self.dirty = true;
    }
    pub(super) fn toggle_mute(&mut self) {
        match self.muted.take() {
            Some(v) => self.set_volume(v),
            None => {
                let v = self.state.volume;
                self.set_volume(0.);
                self.muted = Some(if v > 0. { v } else { 0.65 });
            }
        }
    }
    pub(super) fn toggle_shuffle(&mut self) {
        self.state.shuffle = !self.state.shuffle;
        self.flow.set_shuffle(self.state.shuffle.then(seed));
        self.save();
        self.send_plan();
    }
    pub(super) fn toggle_repeat(&mut self) {
        self.state.repeat = !self.state.repeat;
        self.save();
        self.send_plan();
    }
    pub(super) fn queue_add(&mut self, t: &Track) {
        if self.in_room() {
            self.share(t, None);
            return;
        }
        self.state.meet(std::slice::from_ref(t));
        self.state.enqueue(&t.id);
        self.save();
        self.send_plan();
        self.say("Added to the queue.", "Добавлено в очередь.");
    }
    /// Take a track out of the library. Its file on disk is not touched.
    pub(super) fn remove_track(&mut self, id: &str) {
        self.state.remove(id);
        self.flow.forget(id);
        self.save();
        self.send_plan();
    }
    /// The audio thread went on by itself, perhaps while the window was minimized.
    pub(super) fn follow_deck(&mut self) {
        let mut moved = false;
        while let Some(n) = self.engine.note() {
            match n {
                Note::Next(t) => {
                    self.state.moved_to(&mut self.flow, &t.id);
                    self.state.remember(&t.id);
                    moved = true;
                }
                Note::Back(t) => {
                    while self.flow.step_back().is_some_and(|id| id != t.id) {}
                    self.state.remember(&t.id);
                    moved = true;
                }
                // The session says it in its own words.
                Note::Skipped(..) if self.in_room() => {}
                Note::Skipped(t, why) => {
                    self.state.skipped(&t.id);
                    self.status = format!(
                        "{} «{}»: {}",
                        tr(self.state.lang, "Skipped", "Пропущен"),
                        t.title,
                        words(self.state.lang, &why)
                    );
                    moved = true;
                }
                Note::More(seed, tracks) => {
                    self.state.meet(&tracks);
                    let ids: Vec<String> = tracks.into_iter().map(|t| t.id).collect();
                    let queued = self.state.queue.contains(&seed);
                    let seed = if queued {
                        self.flow.now().unwrap_or(&seed).to_owned()
                    } else {
                        seed
                    };
                    self.flow.extend(&seed, &ids);
                    moved = true;
                }
                Note::Resting => {
                    let text = tr(
                        self.state.lang,
                        "Nobody touched the app for three hours, so the music paused. Press Play to go on.",
                        "Три часа никто не трогал приложение, и музыка встала на паузу. Нажми «Играть», чтобы продолжить.",
                    );
                    self.toast = (text.into(), LASTS);
                }
                Note::Ended => {}
                Note::Sound(why) => self.status = words(self.state.lang, &why),
            }
        }
        if moved {
            self.save();
            self.send_plan();
        }
        self.deck = self.engine.deck();
    }
}
