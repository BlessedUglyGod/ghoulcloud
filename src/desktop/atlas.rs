//! Maps of OSU in the window: offered for the track, chosen by hand, shifted, and a tab with all of them.
use super::*;
use ghoulcloud::osu::{words, Beat, Head};
use ghoulcloud::rhythm::Chart;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Row {
    pub path: PathBuf,
    /// None: a map for another game of OSU.
    pub head: Option<Head>,
}
pub(super) struct Found {
    pub beat: Beat,
    pub stars: f32,
}
pub(super) struct ForTrack {
    pub track: String,
    pub beats: Vec<Found>,
}
#[derive(Default)]
pub(super) struct Atlas {
    pub rows: Arc<Vec<Row>>,
    pub asked: bool,
    pub ready: bool,
    pub looking: Option<String>,
    pub found: Option<ForTrack>,
    pub query: String,
    /// A map is chosen by hand for the track that is open.
    pub by_hand: bool,
}
impl App {
    /// Under the rhythms of a track: maps that carry the same song.
    pub(super) fn maps_line(&mut self, ui: &mut egui::Ui, p: Palette, t: &Track) {
        let l = self.state.lang;
        self.list_maps();
        self.maps_for(t);
        if !self.atlas.ready {
            ui.horizontal(|ui| {
                ui.spinner();
                let text = tr(
                    l,
                    "Looking for maps of OSU on this PC…",
                    "Ищу карты OSU на этом ПК…",
                );
                label(ui, text, 13.5, p.soft);
            });
            return;
        }
        if self.atlas.rows.is_empty() {
            return;
        }
        let mut take: Option<Beat> = None;
        ui.horizontal_wrapped(|ui| {
            label(ui, tr(l, "From OSU", "Из OSU"), 14., p.soft);
            let found = self.atlas.found.as_ref().filter(|f| f.track == t.id);
            let beats = found.map_or(&[][..], |f| &f.beats);
            let here = |b: &Beat| {
                let same = |c: &Chart| c.track == t.id && c.id == b.chart.id;
                self.rhythm.charts.iter().any(same)
            };
            for f in beats.iter().filter(|f| !here(&f.beat)).take(10) {
                let name = format!("{}  ★ {}", f.beat.head.version, f.stars);
                let hint = format!(
                    "{} {}",
                    tr(l, "Map by", "Автор карты:"),
                    f.beat.head.creator
                );
                if button(ui, name, p, false).on_hover_text(&hint).clicked() {
                    take = Some(f.beat.clone());
                }
            }
            if self.atlas.looking.is_some() {
                ui.spinner();
            }
            let name = tr(l, "Choose by hand", "Выбрать вручную");
            if button(ui, name, p, self.atlas.by_hand).clicked() {
                self.atlas.by_hand = !self.atlas.by_hand;
                self.atlas.query = t.title.clone();
            }
        });
        if self.atlas.by_hand {
            let hint = tr(l, "Song, author or level", "Песня, автор или сложность");
            field(
                ui,
                "osu-search",
                &mut self.atlas.query,
                hint,
                p,
                420.,
                false,
            );
            let rows = self.maps_like(12);
            ui.horizontal_wrapped(|ui| {
                for r in &rows {
                    let Some(h) = &r.head else { continue };
                    let (title, artist) = h.shown();
                    let name = format!("{artist} – {title} [{}]", h.version);
                    if button(ui, name, p, false).clicked() {
                        take = self.read_map(r);
                    }
                }
                if rows.is_empty() {
                    label(
                        ui,
                        tr(l, "Nothing found.", "Ничего не нашлось."),
                        14.,
                        p.soft,
                    );
                }
            });
        }
        if let Some(b) = take {
            self.put_map(b, t);
        }
    }
    fn maps_like(&self, most: usize) -> Vec<Row> {
        let want = words(&self.atlas.query);
        let rows = self.atlas.rows.iter();
        let rows = rows.filter(|r| r.head.as_ref().is_some_and(|h| h.has(&want)));
        rows.take(most).cloned().collect()
    }
    /// The map becomes a rhythm of this track.
    fn put_map(&mut self, b: Beat, t: &Track) {
        let mut c = b.chart;
        let shift = self.aligned(&c, t);
        if b.head.map == 0 {
            // Never sent to OSU: it has no number there, the time makes one.
            c.id = unix_ms();
        }
        if let Some(o) = &mut c.osu {
            o.shift = shift;
        }
        (c.track, c.title, c.artist) = (t.id.clone(), t.title.clone(), t.artist.clone());
        if matches!(t.source, Source::SoundCloud(_)) {
            c.of = Some(Box::new(t.clone()));
        }
        // The same map for another upload of the song is a rhythm of its own.
        if self
            .rhythm
            .charts
            .iter()
            .any(|x| x.id == c.id && x.track != t.id)
        {
            c.id = unix_ms();
        }
        let id = c.id;
        self.rhythm.charts.retain(|x| x.id != id);
        self.rhythm.charts.push(c);
        self.save_charts();
        self.atlas.by_hand = false;
        self.rhythm_pick(id);
    }
    /// Instead of the levels: whose map it is, and where the music begins.
    pub(super) fn osu_line(&mut self, ui: &mut egui::Ui, p: Palette, c: &Chart) {
        let l = self.state.lang;
        let Some(o) = &c.osu else { return };
        let stars = ghoulcloud::rhythm::stars(&c.round(Default::default()));
        let by = format!(
            "{}  ★ {stars}  ·  {} {}",
            o.version,
            tr(l, "map by", "автор"),
            o.creator
        );
        label(ui, by, 14., p.text);
        if o.set > 0 && button(ui, tr(l, "On OSU", "В OSU"), p, false).clicked() {
            self.open_map_page(o.set);
        }
        label(ui, tr(l, "Shift", "Сдвиг"), 14., p.soft);
        let mut by = 0;
        for (n, step) in [("−100", -100), ("−10", -10), ("+10", 10), ("+100", 100)] {
            if step == 10 {
                label(ui, format!("{} ms", o.shift), 14., p.text);
            }
            let name = tr(l, "Circles earlier or later", "Кружочки раньше или позже");
            if button(ui, n, p, false).on_hover_text(name).clicked() {
                by = step;
            }
        }
        if by != 0 {
            let same = |x: &&mut Chart| x.id == c.id;
            if let Some(o) = self
                .rhythm
                .charts
                .iter_mut()
                .find(same)
                .and_then(|x| x.osu.as_mut())
            {
                o.shift = (o.shift + by).clamp(-60_000, 60_000);
            }
            self.save_charts();
        }
    }
    /// All maps on this PC. A press looks for the track.
    pub(super) fn maps_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        self.list_maps();
        let text = tr(
            l,
            "Maps from OSU on this PC are found by themselves. An .osz file can be dropped on the window. Press a map to look for its track, then choose Rhythm in its three dots: the map is offered there.",
            "Карты из OSU на этом ПК находятся сами. Файл .osz можно перетащить в окно. Нажми на карту, чтобы найти её трек, и выбери «Ритм» в его трёх точках: карта будет там.",
        );
        label(ui, text, 13.5, p.soft);
        let hint = tr(l, "Song, author or level", "Песня, автор или сложность");
        field(
            ui,
            "osu-search",
            &mut self.atlas.query,
            hint,
            p,
            420.,
            false,
        );
        if !self.atlas.ready {
            ui.spinner();
            return;
        }
        let rows = self.maps_like(300);
        let count = format!("{}: {}", tr(l, "Maps", "Карт"), self.atlas.rows.len());
        label(ui, count, 13., p.soft);
        // One line for a set, whatever levels it has.
        let mut sets: Vec<(Head, usize)> = vec![];
        for h in rows.iter().filter_map(|r| r.head.as_ref()) {
            let same = |s: &&mut (Head, usize)| {
                s.0.title == h.title && s.0.artist == h.artist && s.0.creator == h.creator
            };
            match sets.iter_mut().find(same) {
                Some(s) => s.1 += 1,
                None => sets.push((h.clone(), 1)),
            }
        }
        for (i, (h, n)) in sets.iter().take(80).enumerate() {
            let (title, artist) = h.shown();
            let about = format!(
                "{artist}  ·  {} {}  ·  {}: {n}",
                tr(l, "map by", "автор"),
                h.creator,
                tr(l, "levels", "сложностей")
            );
            let face = club_page::plain_face(&format!("osu:{}", h.title), title);
            if self.line_row(ui, p, ("osu", i), &face, title, &about, false) {
                self.look_for_track(&format!("{artist} {title}"));
            }
        }
    }
    pub(super) fn look_for_track(&mut self, words: &str) {
        self.query = words.to_owned();
        self.back.push(self.page.clone());
        self.jump(Page::Search);
        self.search_cloud();
    }
}
