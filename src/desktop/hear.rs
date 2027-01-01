//! What the rhythm game needs from the disk: the sound of a music file, its words, the charts.
use super::*;
use ghoulcloud::rhythm::{Chart, Ear, Maker, HEARD};
use rodio::Source as _;

/// Longer ones are sets and shows. One channel at half the rate is all that is needed to hear beats.
const MOST: Duration = Duration::from_secs(16 * 60);

fn sound(path: &std::path::Path, go: &dyn Fn() -> bool) -> Result<(Vec<f32>, u32), String> {
    let mut tape = tape::Tape::open(path)?;
    if tape.length().is_some_and(|n| n > MOST) {
        return Err("This file is too long for a round".into());
    }
    let (n, rate) = (tape.channels().max(1) as usize, tape.sample_rate());
    let by = (rate as f32 / 22_050.).round().max(1.) as usize;
    let mut out = vec![];
    let (mut sum, mut k) = (0., 0);
    while let Some(v) = tape.next() {
        sum += v;
        k += 1;
        if k == n * by {
            out.push(sum / k as f32);
            (sum, k) = (0., 0);
            if out.len() % 500_000 == 0 && !go() {
                return Err("Cancelled".into());
            }
        }
    }
    Ok((out, rate / by as u32))
}
impl App {
    fn charts_file(&self) -> PathBuf {
        self.path.with_file_name("rhythms.json")
    }
    pub(super) fn load_charts(&mut self) {
        if std::mem::replace(&mut self.rhythm.loaded, true) {
            return;
        }
        self.load_ghosts();
        let file = self.charts_file();
        let Ok(text) = std::fs::read_to_string(&file) else {
            return;
        };
        match serde_json::from_str(&text) {
            Ok(all) => {
                self.rhythm.charts = all;
                // 0.22 and 0.23 took rhythms from files under half a name: they stood beside their track.
                for c in &mut self.rhythm.charts {
                    if let Some(t) =
                        c.of.as_deref_mut()
                            .filter(|t| t.id.starts_with("soundcloud:"))
                    {
                        t.id = format!("sc:{}", t.id);
                        c.track = t.id.clone();
                    }
                }
            }
            // Never written over: somebody's evening may be in it.
            Err(_) => {
                let aside = format!("rhythms-damaged-{}.json", unix_ms() / 1000);
                let _ = std::fs::rename(&file, file.with_file_name(aside));
            }
        }
    }
    pub(super) fn save_charts(&mut self) {
        let file = self.charts_file();
        let temp = file.with_extension("tmp");
        // What was read off SoundCloud's picture is kept for this run only, the records stay.
        let mut charts = self.rhythm.charts.clone();
        for c in charts.iter_mut().filter(|c| c.of.is_some()) {
            if c.maker == Maker::Auto {
                c.hits.clear();
            }
        }
        let done = serde_json::to_vec(&charts)
            .map_err(|e| e.to_string())
            .and_then(|b| std::fs::write(&temp, b).map_err(|e| e.to_string()))
            .and_then(|_| std::fs::rename(&temp, &file).map_err(|e| e.to_string()));
        if let Err(e) = done {
            let text = tr(
                self.state.lang,
                "The rhythms were not saved",
                "Ритмы не сохранились",
            );
            self.status = format!("{text}: {e}");
        }
    }
    /// Listens through the file once, and makes the automatic chart if there is none yet.
    pub(super) fn listen_to(&mut self, t: &Track) {
        let Source::Local(path) = &t.source else {
            return self.look_at(t);
        };
        if self.rhythm.ears.iter().any(|(id, _)| *id == t.id) {
            return;
        }
        self.rhythm.busy = Some(t.id.clone());
        let (path, t, tx) = (path.clone(), t.clone(), self.sender.clone());
        thread::spawn(move || {
            let made = sound(&path, &|| true).and_then(|(v, rate)| {
                let ear = Ear::listen(&v, rate, &|| true).ok_or("Cancelled")?;
                let chart = ear.chart();
                Ok((ear, chart))
            });
            let _ = tx.send(Event::Then(Box::new(move |app: &mut App| {
                if app.rhythm.busy.as_ref() == Some(&t.id) {
                    app.rhythm.busy = None;
                }
                match made {
                    Ok((ear, (bpm, hits))) => app.heard_all(&t, ear, bpm, hits),
                    Err(e) => app.rhythm.trouble = words(app.state.lang, &e),
                }
            })));
        });
    }
    /// A track of SoundCloud: its stream is heard in memory, once for every start of the app.
    fn look_at(&mut self, t: &Track) {
        let there = |c: &Chart| c.track == t.id && c.maker == Maker::Auto && !c.hits.is_empty();
        if !self.state.game.cloud || self.rhythm.charts.iter().any(there) {
            return;
        }
        if !self.rhythm.tried.contains(&t.id) {
            self.rhythm.tried.push(t.id.clone());
            if t.seconds.is_some_and(|s| s <= MOST.as_secs()) {
                self.rhythm.busy = Some(t.id.clone());
                let (t, tx) = (t.clone(), self.sender.clone());
                thread::spawn(move || {
                    let list = api::stream(&t).ok().map(Arc::new);
                    let heard = list.and_then(|l| live::whole(l).ok());
                    let heard = heard.and_then(|(v, rate)| {
                        let ear = Ear::listen(&v, rate, &|| true)?;
                        let chart = ear.chart();
                        Some((ear, chart))
                    });
                    let _ = tx.send(Event::Then(Box::new(move |app: &mut App| {
                        if app.rhythm.busy.as_ref() == Some(&t.id) {
                            app.rhythm.busy = None;
                        }
                        if let Some((ear, (bpm, hits))) = heard.filter(|h| h.1 .1.len() >= 8) {
                            app.heard_all(&t, ear, bpm, hits);
                        }
                    })));
                });
            }
        }
        if self.rhythm.busy.as_ref() == Some(&t.id) {
            return;
        }
        // It could not be heard: the picture of its loudness tells the beat at least.
        let (Some(Some(wave)), Some(s)) = (self.social.waves.get(&t.id).cloned(), t.seconds) else {
            return;
        };
        let (bpm, hits) = Ear::guess(&wave, s as u32 * 1000, t.facts.bpm);
        if hits.len() < 8 {
            return;
        }
        let old = |c: &&mut Chart| c.track == t.id && c.maker == Maker::Auto;
        if let Some(c) = self.rhythm.charts.iter_mut().find(old) {
            (c.bpm, c.hits) = (bpm, hits);
            return;
        }
        self.rhythm.charts.push(Chart {
            id: unix_ms(),
            track: t.id.clone(),
            title: t.title.clone(),
            artist: t.artist.clone(),
            maker: Maker::Auto,
            bpm,
            hits,
            of: Some(Box::new(t.clone())),
            ..Chart::default()
        });
    }
    fn heard_all(&mut self, t: &Track, ear: Ear, bpm: f32, hits: Vec<ghoulcloud::rhythm::Hit>) {
        self.rhythm.ears.push((t.id.clone(), Arc::new(ear)));
        if self.rhythm.ears.len() > 4 {
            self.rhythm.ears.remove(0);
        }
        let auto = |c: &&mut Chart| c.track == t.id && c.maker == Maker::Auto;
        if let Some(c) = self.rhythm.charts.iter_mut().find(auto) {
            // Found by an older way of hearing, or a track of SoundCloud from the last time.
            if (c.heard < HEARD || c.hits.is_empty()) && hits.len() >= 8 {
                (c.bpm, c.hits, c.heard) = (bpm, hits, HEARD);
                self.save_charts();
            }
            return;
        }
        if hits.len() < 8 {
            self.rhythm.trouble = tr(
                self.state.lang,
                "No clear beats were found here. Tap your own rhythm.",
                "Чётких ударов тут не нашлось. Настучи свой ритм.",
            )
            .into();
            return;
        }
        self.rhythm.charts.push(Chart {
            id: unix_ms(),
            track: t.id.clone(),
            title: t.title.clone(),
            artist: t.artist.clone(),
            maker: Maker::Auto,
            bpm,
            hits,
            heard: HEARD,
            of: matches!(t.source, Source::SoundCloud(_)).then(|| Box::new(t.clone())),
            ..Chart::default()
        });
        self.save_charts();
    }
    /// A rhythm in a file of its own, dropped on the window.
    pub(super) fn take_rhythm(&mut self, path: &std::path::Path) {
        let small = path.metadata().is_ok_and(|m| m.len() < 2_000_000);
        let text = small.then(|| std::fs::read_to_string(path).ok()).flatten();
        let Some(c) = text.and_then(|t| Chart::read(&t)) else {
            self.say(
                "This is not a rhythm for NullCloud.",
                "Это не ритм для NullCloud.",
            );
            return;
        };
        self.load_charts();
        let id = c.id;
        self.rhythm.charts.retain(|x| x.id != id);
        if let Some(t) = c.of.as_deref().cloned() {
            self.rhythm.charts.push(c);
            self.save_charts();
            self.round_for(&t);
            self.rhythm_pick(id);
        }
    }
    /// The words that came with the file, or a .lrc of the same name next to it.
    pub(super) fn words_of(&self, t: &Track) -> Option<String> {
        let Source::Local(path) = &t.source else {
            return None;
        };
        let beside = path.with_extension("lrc");
        if beside.metadata().is_ok_and(|m| m.len() < 1_000_000) {
            if let Ok(text) = std::fs::read_to_string(beside) {
                return Some(text);
            }
        }
        let tagged = lofty::read_from_path(path).ok()?;
        let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
        let words = tag.get_string(lofty::tag::ItemKey::Lyrics)?;
        Some(words.to_owned())
    }
}
