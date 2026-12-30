//! What the rhythm game needs from the disk: the sound of a music file, its words, the charts.
use super::*;
use ghoulcloud::rhythm::{Chart, Ear, Maker};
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
        let file = self.charts_file();
        let Ok(text) = std::fs::read_to_string(&file) else {
            return;
        };
        match serde_json::from_str(&text) {
            Ok(all) => self.rhythm.charts = all,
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
        let done = serde_json::to_vec(&self.rhythm.charts)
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
            return;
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
    fn heard_all(&mut self, t: &Track, ear: Ear, bpm: f32, hits: Vec<ghoulcloud::rhythm::Hit>) {
        self.rhythm.ears.push((t.id.clone(), Arc::new(ear)));
        if self.rhythm.ears.len() > 4 {
            self.rhythm.ears.remove(0);
        }
        let auto = |c: &Chart| c.track == t.id && c.maker == Maker::Auto;
        if self.rhythm.charts.iter().any(auto) {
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
            ..Chart::default()
        });
        self.save_charts();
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
