//! The player strip: what is on, the controls, the time line and the volume. Same place on every page.
use super::*;
use egui::{pos2, vec2, Align2};
fn control(
    ui: &mut egui::Ui,
    r: Rect,
    id: &str,
    name: &str,
    ico: Icon,
    p: Palette,
    on: bool,
    enabled: bool,
) -> bool {
    let resp = if enabled {
        interact(ui, r, ("deck", id), name)
    } else {
        ui.interact(r, ui.id().with(("disabled", id)), Sense::hover())
    };
    let feedback = motion::alive(&resp, enabled, (id == "play").then_some(egui::Key::Space));
    feedback.paint(ui.painter(), r, || {
        if id == "play" {
            pill_face(ui.painter(), r, 21., p, enabled, feedback.light);
        } else if feedback.light > 0.001 {
            pill_face(ui.painter(), r, 17., p, false, feedback.light);
        }
        if resp.has_focus() {
            focus_ring(ui.painter(), r, p);
        }
        let ink = if !enabled {
            mix(p.rim, p.soft, 0.4)
        } else if id == "play" {
            p.on
        } else if on {
            p.hot
        } else {
            p.text
        };
        let size = if id == "play" { 25. } else { 22. };
        icon(
            ui.painter(),
            Rect::from_center_size(r.center(), Vec2::splat(size)),
            ico,
            ink,
        );
        if on && enabled && id != "play" {
            // Shape as well as color says that the mode is on.
            ui.painter()
                .circle_filled(pos2(r.center().x, r.bottom() - 1.), 2., p.hot);
        }
    });
    resp.on_hover_text(name);
    feedback.clicked
}
/// A line that is dragged, clicked or moved with the arrow keys. The value is sent on release.
pub(super) fn rail(
    ui: &mut egui::Ui,
    r: Rect,
    id: &str,
    progress: f32,
    p: Palette,
    enabled: bool,
    name: &str,
    step: f32,
    wave: Option<(&[u8], &[f32])>,
) -> (Option<f32>, bool) {
    let id = egui::Id::new(("rail", id));
    let resp = ui.interact(
        r,
        id,
        if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        },
    );
    let mut chosen = None;
    let line = Rect::from_center_size(r.center(), vec2((r.width() - 12.).max(1.), 5.));
    if enabled && (resp.is_pointer_button_down_on() || resp.clicked() || resp.drag_stopped()) {
        if let Some(pt) = resp.interact_pointer_pos() {
            chosen = Some(((pt.x - line.left()) / line.width()).clamp(0., 1.));
        }
    }
    let mut key = false;
    if enabled && resp.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            )
        });
        let n = ui.input(|i| {
            i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32
        });
        if n != 0. {
            chosen = Some((progress + n * step).clamp(0., 1.));
            key = true;
        }
        focus_ring(ui.painter(), r, p);
    }
    if enabled {
        // A screen reader steps the line or sets it outright.
        use egui::accesskit::Action;
        let n = ui.input(|i| {
            i.num_accesskit_action_requests(id, Action::Increment) as f32
                - i.num_accesskit_action_requests(id, Action::Decrement) as f32
        });
        let set = ui.input(|i| {
            i.accesskit_action_requests(id, Action::SetValue)
                .filter_map(|r| match r.data {
                    Some(egui::accesskit::ActionData::NumericValue(v)) => Some(v as f32 / 100.),
                    _ => None,
                })
                .last()
        });
        if n != 0. || set.is_some() {
            chosen = Some(set.unwrap_or(progress + n * step).clamp(0., 1.));
            key = true;
        }
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_min_numeric_value(0.);
            node.set_max_numeric_value(100.);
            node.set_numeric_value_step(step as f64 * 100.);
            node.add_action(Action::Increment);
            node.add_action(Action::Decrement);
            node.add_action(Action::SetValue);
        });
    }
    let n = chosen.unwrap_or(progress).clamp(0., 1.);
    let end = line.left() + line.width() * n;
    if let Some((loud, talk)) = wave {
        let hand = resp.hover_pos().map(|at| at.x);
        bars(
            ui.painter(),
            line.with_min_y(r.top()).with_max_y(r.bottom()),
            loud,
            end,
            hand,
            p,
        );
        for x in talk {
            let at = pos2(line.left() + line.width() * x, r.bottom() - 1.);
            ui.painter().circle_filled(at, 1.6, alpha(p.text, 170));
        }
    } else {
        ui.painter()
            .rect_filled(line, 3, mix(p.card, p.rim, if enabled { 0.7 } else { 0.4 }));
    }
    if n > 0. && wave.is_none() {
        ui.painter().rect_filled(
            Rect::from_min_max(line.min, pos2(end, line.bottom())),
            3,
            p.hot,
        );
    }
    if enabled {
        let open = resp.hovered() || resp.dragged();
        let open = ui.ctx().animate_bool_with_time(id, open, 0.14);
        knob(ui.painter(), pos2(end, r.center().y), p, open);
    }
    resp.widget_info(|| {
        let mut w = egui::WidgetInfo::labeled(egui::WidgetType::Slider, enabled, name);
        w.value = Some((n * 100.).round() as f64);
        w
    });
    let done = resp.clicked() || resp.drag_stopped() || key;
    resp.on_hover_text(name);
    (chosen, done)
}
/// The sound from start to end as SoundCloud draws it: bars above a line and their shorter
/// reflection. What was heard already is bright.
fn bars(paint: &egui::Painter, r: Rect, loud: &[u8], heard: f32, hand: Option<f32>, p: Palette) {
    let dot = 1. / paint.ctx().pixels_per_point();
    let step = 4.;
    let n = (r.width() / step) as usize;
    if n == 0 || loud.is_empty() {
        return;
    }
    let ground = r.top() + (r.height() * 0.70 / dot).round() * dot;
    let quiet = mix(p.card, p.soft, 0.42);
    let mut mesh = egui::Mesh::default();
    for i in 0..n {
        let part =
            &loud[i * loud.len() / n..((i + 1) * loud.len() / n).max(i * loud.len() / n + 1)];
        let mean = part.iter().map(|v| *v as f32).sum::<f32>() / part.len() as f32 / 255.;
        let high = (mean.powf(1.6) * (ground - r.top())).max(1.5);
        let x = r.left() + (i as f32 * step / dot).round() * dot;
        let mut c = if x < heard { p.hot } else { quiet };
        // Between the played part and the pointer: this is what a press would jump over.
        if hand.is_some_and(|h| (x < h) != (x < heard)) {
            c = mix(p.hot, quiet, 0.55);
        }
        mesh.add_colored_rect(
            Rect::from_min_max(pos2(x, ground - high), pos2(x + 2., ground)),
            c,
        );
        mesh.add_colored_rect(
            Rect::from_min_max(
                pos2(x, ground + dot),
                pos2(x + 2., ground + dot + high * 0.38),
            ),
            alpha(c, 105),
        );
    }
    paint.add(egui::Shape::mesh(mesh));
}
impl App {
    /// The whole strip. Returns the place of the time line.
    pub(super) fn playbar(&mut self, ui: &mut egui::Ui, r: Rect, p: Palette) -> Rect {
        let l = self.state.lang;
        // The page runs on below: what is there must not take the clicks of the player.
        ui.interact(r, ui.id().with("player"), Sense::CLICK);
        surface(ui.painter(), r, p, Surface::Slab);
        let side = (r.width() * 0.29).clamp(210., 400.);
        self.now_line(
            ui,
            Rect::from_min_size(r.min + vec2(12., 0.), vec2(side, r.height())),
            p,
        );
        let vol = (r.width() * 0.17).clamp(150., 230.);
        let mid = Rect::from_min_max(
            pos2(r.left() + side + 24., r.top()),
            pos2(r.right() - vol - 24., r.bottom()),
        );
        let cy = r.top() + 29.;
        let cx = mid.center().x;
        let cr = |x: f32, w: f32, h: f32| Rect::from_center_size(pos2(cx + x, cy), vec2(w, h));
        let any = self.deck.track.is_some()
            || !self.state.queue.is_empty()
            || self
                .state
                .tracks
                .iter()
                .any(|t| matches!(t.source, Source::Local(_)));
        let playing = self.deck.playing || self.deck.loading;
        if control(
            ui,
            cr(-116., 34., 34.),
            "shuffle",
            tr(l, "Shuffle", "Вперемешку"),
            Icon::Shuffle,
            p,
            self.state.shuffle,
            true,
        ) {
            self.toggle_shuffle();
        }
        if control(
            ui,
            cr(-66., 38., 38.),
            "prev",
            tr(l, "Previous", "Назад"),
            Icon::Prev,
            p,
            false,
            self.deck.track.is_some(),
        ) {
            self.previous();
        }
        if control(
            ui,
            cr(0., 68., 42.),
            "play",
            if playing {
                tr(l, "Pause (Space)", "Пауза (пробел)")
            } else {
                tr(l, "Play (Space)", "Играть (пробел)")
            },
            if playing { Icon::Pause } else { Icon::Play },
            p,
            true,
            any,
        ) {
            self.toggle_transport();
        }
        let more = self.has_next();
        if control(
            ui,
            cr(66., 38., 38.),
            "next",
            tr(l, "Next", "Дальше"),
            Icon::Next,
            p,
            false,
            more,
        ) {
            self.next();
        }
        if control(
            ui,
            cr(116., 34., 34.),
            "repeat",
            tr(l, "Repeat this track", "Повторять этот трек"),
            Icon::Repeat,
            p,
            self.state.repeat,
            true,
        ) {
            self.toggle_repeat();
        }
        let time = Rect::from_min_max(
            pos2(mid.left(), r.bottom() - 37.),
            pos2(mid.right(), r.bottom() - 6.),
        );
        self.timeline(ui, time, p);
        self.volume_line(
            ui,
            Rect::from_min_max(pos2(r.right() - vol - 8., r.top()), r.max),
            p,
        );
        time.shrink2(vec2(50., 0.))
    }
    /// Cover, title and artist of the current track, with its heart.
    fn now_line(&mut self, ui: &mut egui::Ui, r: Rect, p: Palette) {
        let l = self.state.lang;
        let cover = Rect::from_center_size(pos2(r.left() + 29., r.center().y), Vec2::splat(58.));
        let Some(t) = self.deck.track.clone() else {
            zone(ui, cover, "transport-art", |ui| {
                artwork(ui, cover.size(), p, 0)
            });
            fit(
                ui.painter(),
                Rect::from_min_max(pos2(cover.right() + 12., r.top()), r.max),
                tr(l, "Nothing is playing", "Ничего не играет"),
                15.,
                600,
                p.soft,
                Align2::LEFT_CENTER,
            );
            return;
        };
        zone(ui, cover, "transport-art", |ui| {
            self.track_art(ui, cover.size(), p, 0, &t)
        });
        let heart = Rect::from_center_size(pos2(r.right() - 17., r.center().y), Vec2::splat(34.));
        let x = cover.right() + 12.;
        let cy = r.center().y;
        let cloud = matches!(t.source, Source::SoundCloud(_));
        if cloud {
            let mark = Rect::from_min_size(pos2(x, cy + 3.), vec2(84., 18.));
            self.source_mark(ui, mark);
            self.official_link(ui, mark, &t);
        }
        let mut end = heart.left();
        if cloud {
            let station = heart.translate(egui::vec2(-34., 0.));
            end = station.left();
            let name = tr(l, "Station: similar tracks", "Станция: похожие треки");
            if icon_button(ui, station, "now-station", Icon::Station, name, p, false).clicked() {
                self.play_station(&t);
            }
        }
        let title = Rect::from_min_max(pos2(x, cy - 23.), pos2(end - 4., cy + 1.));
        self.title_line(ui, title, &t, 16.5, p);
        let below = title.translate(vec2(if cloud { 92. } else { 0. }, 22.));
        let below = below.with_max_x(end - 4.);
        if self.deck.loading {
            let text = tr(l, "Loading…", "Загружаю…");
            fit(
                ui.painter(),
                below,
                text,
                13.,
                500,
                p.soft,
                Align2::LEFT_CENTER,
            );
        } else {
            self.author_line(ui, below, &t, 13., p);
        }
        self.heart(ui, heart, &t, p);
    }
    /// SoundCloud's own logo, as its rules for custom players ask. It comes from SoundCloud, is
    /// not changed, and stands on the background they prescribe. Without it, the name in words.
    fn source_mark(&mut self, ui: &mut egui::Ui, r: Rect) {
        let a = ui.painter();
        a.rect_filled(r, 4, C::from_rgb(0x12, 0x12, 0x12));
        if let Some(Some(tex)) = self.covers.get(LOGO) {
            let k = (r.width() / tex.size_vec2().x).min(r.height() / tex.size_vec2().y);
            let at = Rect::from_center_size(r.center(), tex.size_vec2() * k);
            let all = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
            a.image(tex.id(), at, all, C::WHITE);
        } else {
            fit(a, r, "SC", 11., 700, C::WHITE, Align2::CENTER_CENTER);
            self.want_logo();
        }
    }
    fn timeline(&mut self, ui: &mut egui::Ui, r: Rect, p: Palette) {
        let l = self.state.lang;
        let len = self.deck.length.map_or(0., |d| d.as_secs_f32());
        let id = egui::Id::new("seek-value");
        let real = if len > 0. {
            self.deck.position().as_secs_f32() / len
        } else {
            0.
        };
        let shown = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(real);
        let word = |a: Align2, r: Rect, s: &str| {
            fit(ui.painter(), r, s, 12., 600, p.soft, a);
        };
        let now = if self.deck.track.is_some() {
            format_time(if len > 0. {
                (shown * len) as u64
            } else {
                self.deck.position().as_secs()
            })
        } else {
            "–:––".into()
        };
        word(
            Align2::RIGHT_CENTER,
            Rect::from_min_size(r.min, vec2(46., r.height())),
            &now,
        );
        word(
            Align2::LEFT_CENTER,
            Rect::from_min_max(pos2(r.right() - 46., r.top()), r.max),
            &if len > 0. {
                format_time(len as u64)
            } else {
                "–:––".into()
            },
        );
        let wave = self.deck.track.as_ref();
        let wave = wave.and_then(|t| self.social.waves.get(&t.id)?.clone());
        let talk = self.whispers();
        // Without a picture of the sound a thin line is enough.
        let line = if wave.is_some() {
            r
        } else {
            r.with_min_y(r.bottom() - 22.)
        };
        let (v, done) = rail(
            ui,
            line.shrink2(vec2(50., 0.)),
            "seek",
            shown,
            p,
            len > 0.,
            tr(l, "Position in the track", "Место в треке"),
            if len > 0. { 5. / len } else { 0. },
            wave.as_ref().map(|w| (w.as_slice(), talk.as_slice())),
        );
        if done {
            ui.data_mut(|d| d.remove_temp::<f32>(id));
            if let Some(v) = v {
                self.seek_to(v);
                ui.ctx().request_repaint();
            }
        } else if let Some(v) = v {
            ui.data_mut(|d| d.insert_temp(id, v));
        } else {
            ui.data_mut(|d| d.remove_temp::<f32>(id));
        }
    }
    fn volume_line(&mut self, ui: &mut egui::Ui, r: Rect, p: Palette) {
        let l = self.state.lang;
        let cy = r.center().y;
        let silent = self.state.volume <= 0.;
        let mute = Rect::from_center_size(pos2(r.left() + 17., cy), Vec2::splat(34.));
        if icon_button(
            ui,
            mute,
            "mute",
            if silent { Icon::Mute } else { Icon::Volume },
            if silent {
                tr(l, "Sound on", "Включить звук")
            } else {
                tr(l, "Mute", "Без звука")
            },
            p,
            silent,
        )
        .clicked()
        {
            self.toggle_mute();
            self.save();
        }
        let (v, done) = rail(
            ui,
            Rect::from_min_max(
                pos2(mute.right() + 2., cy - 13.),
                pos2(r.right() - 42., cy + 13.),
            ),
            "vol",
            self.state.volume,
            p,
            true,
            tr(l, "Volume", "Громкость"),
            0.05,
            None,
        );
        if let Some(v) = v {
            if v != self.state.volume {
                self.set_volume(v);
            }
        }
        if done && self.dirty {
            self.save();
        }
        fit(
            ui.painter(),
            Rect::from_min_max(
                pos2(r.right() - 42., cy - 12.),
                pos2(r.right() - 8., cy + 12.),
            ),
            &format!("{:.0}", self.state.volume * 100.),
            12.,
            600,
            p.soft,
            Align2::CENTER_CENTER,
        );
    }
}
