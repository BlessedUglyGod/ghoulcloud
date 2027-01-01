//! Maps of OSU in the window: offered for the track, chosen by hand, shifted, and a tab with all of them.
use super::*;
use ghoulcloud::osu::{same_set, words, Beat, Head};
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
impl Found {
    pub fn of(beat: Beat) -> Self {
        let stars = ghoulcloud::rhythm::stars(&beat.chart.round(Default::default()));
        Self { stars, beat }
    }
}
/// Is this a level of the map the rhythm was made from?
pub(super) fn of_set(c: &Chart, h: &Head) -> bool {
    c.osu.as_ref().is_some_and(|o| {
        same_set((o.set, &o.creator), (h.set, &h.creator))
            && (o.set > 0 || h.fits(&c.title, &c.artist))
    })
}
/// Rhythms of this track that were made from the same map.
pub(super) fn relatives<'a>(all: &'a [Chart], c: &'a Chart) -> impl Iterator<Item = &'a Chart> {
    all.iter().filter(move |x| {
        let both = x.osu.as_ref().zip(c.osu.as_ref());
        x.track == c.track
            && both.is_some_and(|(a, b)| same_set((a.set, &a.creator), (b.set, &b.creator)))
    })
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
    /// Levels of the map of this rhythm.
    pub family: Option<(u64, Vec<Found>)>,
    pub query: String,
    /// A map is chosen by hand for the track that is open.
    pub by_hand: bool,
}
/// One row for a map, whatever levels it has: the first that was found, and how many there are.
fn sets_of(rows: Vec<Row>) -> Vec<(Row, usize)> {
    let mut sets: Vec<(Row, usize)> = vec![];
    for r in rows {
        let Some(h) = &r.head else { continue };
        let same = |s: &&mut (Row, usize)| {
            s.0.head.as_ref().is_some_and(|x| {
                x.title == h.title && x.artist == h.artist && x.creator == h.creator
            })
        };
        match sets.iter_mut().find(same) {
            Some(s) => s.1 += 1,
            None => sets.push((r, 1)),
        }
    }
    sets
}
impl App {
    /// Under the rhythms of a track: maps that carry the same song, one button for all levels of a map.
    /// The level nearest to `want` stars is taken first.
    pub(super) fn maps_line(&mut self, ui: &mut egui::Ui, p: Palette, t: &Track, want: f32) {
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
            let here = |h: &Head| {
                let all = self.rhythm.charts.iter().filter(|c| c.track == t.id);
                all.clone().any(|c| of_set(c, h))
            };
            let mut sets: Vec<Vec<&Found>> = vec![];
            for f in beats.iter().filter(|f| !here(&f.beat.head)) {
                let h = &f.beat.head;
                let same = |s: &&mut Vec<&Found>| {
                    let first = &s[0].beat.head;
                    same_set((first.set, &first.creator), (h.set, &h.creator))
                };
                match sets.iter_mut().find(same) {
                    Some(s) => s.push(f),
                    None => sets.push(vec![f]),
                }
            }
            for s in sets.iter().take(10) {
                let (first, last) = (s[0], s[s.len() - 1]);
                let h = &first.beat.head;
                let name = if s.len() == 1 {
                    format!("{}  ★ {}", h.version, first.stars)
                } else {
                    let many = tr(l, "levels", "сложностей");
                    format!(
                        "{}  ·  {many}: {}  ★ {}–{}",
                        h.creator,
                        s.len(),
                        first.stars,
                        last.stars
                    )
                };
                let hint = format!("{} {}", tr(l, "Map by", "Автор карты:"), h.creator);
                if button(ui, name, p, false).on_hover_text(&hint).clicked() {
                    let far = |f: &&&Found| (f.stars - want).abs();
                    let near = s.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
                    take = near.map(|f| f.beat.clone());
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
            let rows = sets_of(self.maps_like(300));
            ui.horizontal_wrapped(|ui| {
                for (r, n) in rows.iter().take(12) {
                    let Some(h) = &r.head else { continue };
                    let (title, artist) = h.shown();
                    let name = if *n == 1 {
                        format!("{artist} – {title} [{}]", h.version)
                    } else {
                        let many = tr(l, "levels", "сложностей");
                        format!("{artist} – {title}  ·  {}  ·  {many}: {n}", h.creator)
                    };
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
            self.put_map(b, t, None);
        }
    }
    fn maps_like(&self, most: usize) -> Vec<Row> {
        let want = words(&self.atlas.query);
        let rows = self.atlas.rows.iter();
        let rows = rows.filter(|r| r.head.as_ref().is_some_and(|h| h.has(&want)));
        rows.take(most).cloned().collect()
    }
    /// The map becomes a rhythm of this track.
    fn put_map(&mut self, b: Beat, t: &Track, shift: Option<i32>) {
        let mut c = b.chart;
        let shift = shift.unwrap_or_else(|| self.aligned(&c, t));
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
    /// Every level of the map in one row, whether it was played before or not.
    pub(super) fn osu_levels(&mut self, ui: &mut egui::Ui, p: Palette, c: &Chart, t: &Track) {
        self.family_for(c);
        let Some(o) = &c.osu else { return };
        let mine: Vec<Chart> = relatives(&self.rhythm.charts, c).cloned().collect();
        let family = self.atlas.family.as_ref().filter(|f| f.0 == c.id);
        // Name, stars, the rhythm that is there already or the map to make one of.
        let mut all: Vec<(String, f32, Result<u64, Beat>)> = vec![];
        for f in family.map_or(&[][..], |f| &f.1) {
            let name = &f.beat.head.version;
            let same = |x: &&Chart| x.osu.as_ref().is_some_and(|o| o.version == *name);
            let there = mine.iter().find(same).map(|x| x.id);
            all.push((name.clone(), f.stars, there.ok_or_else(|| f.beat.clone())));
        }
        for x in &mine {
            let Some(o) = &x.osu else { continue };
            if !all.iter().any(|a| a.0 == o.version) {
                let stars = ghoulcloud::rhythm::stars(&x.round(Default::default()));
                all.push((o.version.clone(), stars, Ok(x.id)));
            }
        }
        if all.len() < 2 {
            return;
        }
        all.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut take = None;
        ui.horizontal_wrapped(|ui| {
            for (name, stars, what) in all {
                let short: String = name.chars().take(28).collect();
                let on = name == o.version;
                if button(ui, format!("{short}  ★ {stars}"), p, on).clicked() && !on {
                    take = Some(what);
                }
            }
        });
        match take {
            Some(Ok(id)) => self.rhythm_pick(id),
            // The same music: it begins where the listener has put it.
            Some(Err(b)) => self.put_map(b, t, Some(o.shift)),
            None => {}
        }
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
        for (i, (r, n)) in sets_of(rows).iter().take(80).enumerate() {
            let Some(h) = &r.head else { continue };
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
