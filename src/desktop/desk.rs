//! Composition of the window: search on top, menu and playlists on the left, player strip below.
//! A wide window also shows the current cover and what is next. Nothing is stretched to fill space.
use super::*;
use egui::{pos2, vec2, Align2};
use ghoulcloud::Nav;
const KEYS: [egui::Key; 8] = [
    egui::Key::Num1,
    egui::Key::Num2,
    egui::Key::Num3,
    egui::Key::Num4,
    egui::Key::Num5,
    egui::Key::Num6,
    egui::Key::Num7,
    egui::Key::Num8,
];
const FIELDS: [&str; 20] = [
    "top-discord",
    "osu-search",
    "popular-search",
    "club-comment",
    "club-letter",
    "icon-letters",
    "app-name",
    "mark-letters",
    "comment",
    "invite-label",
    "invite-edit",
    "invite",
    "desk-query",
    "likes-filter",
    "lib-filter",
    "new-playlist",
    "rename",
    "client-id",
    "client-secret",
    "room-code",
];
const BAR: f32 = 10.;
/// Every measure of the layout in one place, for the window and for the UI check.
#[derive(Clone, Copy)]
pub(super) struct Plan {
    pub board: Rect,
    pub search: Rect,
    pub queue: Rect,
    pub menu: Rect,
    pub step: f32,
    pub lists: Rect,
    pub content: Rect,
    pub side: Option<Rect>,
    pub player: Rect,
}
impl Plan {
    pub(super) fn new(view: Rect, deck_in_use: bool) -> Self {
        let size = vec2(
            view.width().clamp(560., 1930.),
            view.height().clamp(420., 1230.),
        );
        let board = Rect::from_center_size(view.center(), size);
        let narrow = size.x < 1000.;
        let rail = if narrow { 190. } else { 222. };
        let top = board.top() + if narrow { 72. } else { 78. };
        let player = Rect::from_min_max(
            pos2(board.left() + 14., board.bottom() - 104.),
            pos2(board.right() - 14., board.bottom() - 14.),
        );
        let bottom = player.top() - 12.;
        let left = board.left() + 16.;
        // The entries leave room for the playlists in a low window as well.
        let step = match size.y {
            y if y < 680. => 32.,
            _ if narrow => 36.,
            _ => 40.,
        };
        let entries = Nav::DEFAULT.len() as f32;
        let menu = Rect::from_min_size(pos2(left, top), vec2(rail, step * entries + 14.));
        let lists = Rect::from_min_max(pos2(left, menu.bottom() + 10.), pos2(left + rail, bottom));
        let wide = size.x >= 1180. && deck_in_use;
        let side_w = (size.x * 0.21).clamp(258., 350.);
        let side = wide.then(|| {
            Rect::from_min_max(
                pos2(board.right() - 16. - side_w, top),
                pos2(board.right() - 16., bottom),
            )
        });
        let content = Rect::from_min_max(
            pos2(menu.right() + 14., top),
            pos2(side.map_or(board.right() - 16., |s| s.left() - 14.), bottom),
        );
        let cy = board.top() + if narrow { 37. } else { 40. };
        let queue = Rect::from_center_size(pos2(board.right() - 16. - 74., cy), vec2(148., 40.));
        let search = Rect::from_min_max(
            pos2(content.left() + 46., cy - 21.),
            pos2(
                (content.left() + 46. + 640.).min(queue.left() - 58.),
                cy + 21.,
            ),
        );
        Self {
            board,
            search,
            queue,
            menu,
            step,
            lists,
            content,
            side,
            player,
        }
    }
    /// The page goes on below the player, which floats above it. The plain painter cannot blur what
    /// lies behind, so there the page ends earlier.
    pub(super) fn page(&self) -> Rect {
        let bottom = if lens::ready() {
            self.board.bottom()
        } else {
            self.content.bottom()
        };
        // The scroll bar has the gap next to the page for itself.
        self.content
            .with_max_y(bottom)
            .with_max_x(self.content.right() + BAR)
    }
    pub(super) fn slot(&self, i: f32) -> Rect {
        Rect::from_min_size(
            self.menu.min + vec2(7., 7. + self.step * i),
            vec2(self.menu.width() - 14., self.step - 3.),
        )
    }
}
fn nav(lang: Language, n: Nav) -> (Page, &'static str, Icon) {
    match n {
        Nav::Home => (Page::Home, tr(lang, "Home", "Главная"), Icon::Home),
        Nav::Feed => (Page::Feed, tr(lang, "Feed", "Лента"), Icon::Feed),
        Nav::Favorites => (Page::Likes, tr(lang, "Favorites", "Избранное"), Icon::Heart),
        Nav::Library => (
            Page::Library,
            tr(lang, "Library", "Фонотека"),
            Icon::Library,
        ),
        Nav::Together => (
            Page::Together,
            tr(lang, "Together", "Вместе"),
            Icon::Together,
        ),
        Nav::Rhythm => (Page::Rhythm, tr(lang, "Rhythm", "Ритм"), Icon::Rhythm),
        Nav::Account => (
            Page::CloudLibrary,
            tr(lang, "Account", "Аккаунт"),
            Icon::User,
        ),
        Nav::Settings => (
            Page::Settings,
            tr(lang, "Settings", "Настройки"),
            Icon::Gear,
        ),
    }
}
/// Somebody with soft feet has walked over the wallpaper: middle, size, turn, strength.
fn trail(plan: &Plan) -> Vec<(Pos2, f32, f32, f32)> {
    let y = plan.queue.center().y;
    let x = plan.content.left();
    let mut out = vec![
        (pos2(x + 2., y + 5.), 24., 18., 0.13),
        (pos2(x + 25., y - 7.), 24., 32., 0.10),
    ];
    if lens::ready() {
        let (from, to) = (
            plan.content.left_bottom() + vec2(90., -30.),
            plan.content.right_top() + vec2(-70., 70.),
        );
        let way = (to - from).normalized();
        let side = vec2(-way.y, way.x);
        let n = ((to - from).length() / 104.) as i32;
        out.extend((0..=n).map(|i| {
            let foot = if i % 2 == 0 { 1. } else { -1. };
            let at = from + way * (104. * i as f32) + side * foot * 27.;
            let turn = way.x.atan2(-way.y).to_degrees() + foot * 7.;
            (at, 58., turn, 0.05)
        }));
    }
    out
}
struct MenuDrop {
    at: Rect,
    tail: Option<Rect>,
    /// 0 lies under its words, 1 floats over them as a clear drop.
    lift: f32,
    to: Option<usize>,
}
impl App {
    pub(super) fn jump(&mut self, page: Page) {
        if self.page == page {
            return;
        }
        self.pending_playlist_delete = None;
        self.pending_cloud_delete = None;
        self.playlist_rename = None;
        self.leaving = None;
        self.page = page;
    }
    pub(super) fn queue_toggle(&mut self) {
        if self.in_room() {
            self.jump(Page::Together);
        } else if self.page == Page::Queue {
            self.jump(self.last_page.clone());
        } else {
            self.last_page = self.page.clone();
            self.jump(Page::Queue);
        }
    }
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::K)) {
            self.search_focus = true;
            return;
        }
        if ctx.memory(|m| {
            m.focused()
                .is_some_and(|id| FIELDS.iter().any(|v| id == egui::Id::new(*v)))
        }) {
            return;
        }
        if self.menu_edit
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.menu_edit = false;
            self.menu_drag = None;
            return;
        }
        for (i, k) in KEYS.into_iter().enumerate() {
            if motion::take_shortcut(ctx, k) {
                let n = self.state.menu()[i];
                self.jump(nav(self.state.lang, n).0);
            }
        }
        if motion::take_shortcut(ctx, egui::Key::Q)
            || self.page == Page::Queue
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.queue_toggle();
        }
        let ctrl = |k| ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, k));
        if ctrl(egui::Key::ArrowRight) {
            self.next();
        } else if ctrl(egui::Key::ArrowLeft) {
            self.previous();
        }
    }
    fn style(&mut self, ctx: &egui::Context, p: Palette) {
        if self.styled == Some(p) && (ctx.style().animation_time == 0.) == self.state.reduced_motion
        {
            return;
        }
        self.styled = Some(p);
        let mut s = (*ctx.style()).clone();
        s.visuals = egui::Visuals::dark();
        s.visuals.panel_fill = p.bg;
        s.visuals.window_fill = mix(p.sidebar, p.card, 0.5);
        if lens::ready() {
            // The glass below it does the rest.
            s.visuals.window_fill = alpha(s.visuals.window_fill, 90);
            s.visuals.popup_shadow = egui::Shadow::NONE;
        }
        s.visuals.window_stroke = Stroke::NONE;
        s.visuals.menu_corner_radius = 18.into();
        for w in [
            &mut s.visuals.widgets.inactive,
            &mut s.visuals.widgets.hovered,
            &mut s.visuals.widgets.active,
            &mut s.visuals.widgets.open,
        ] {
            w.corner_radius = 13.into();
        }
        s.visuals.extreme_bg_color = p.sidebar;
        s.visuals.override_text_color = Some(p.text);
        s.visuals.faint_bg_color = p.card;
        s.visuals.widgets.inactive.bg_fill = p.card;
        s.visuals.widgets.inactive.weak_bg_fill = mix(p.card, p.rim, 0.22);
        s.visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        s.visuals.widgets.hovered.bg_fill = p.deep;
        s.visuals.widgets.active.bg_fill = p.rim;
        s.visuals.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, p.text);
        s.visuals.selection.bg_fill = p.rim;
        s.visuals.selection.stroke = Stroke::new(1_f32, p.text);
        s.spacing.item_spacing = vec2(8., 8.);
        s.spacing.menu_margin = 8.into();
        s.spacing.scroll.bar_width = 6.;
        s.spacing.interact_size.y = 30.;
        s.interaction.tooltip_delay = 0.6;
        s.animation_time = if self.state.reduced_motion { 0. } else { 0.12 };
        ctx.set_style(s);
    }
    pub(super) fn desk(&mut self, ctx: &egui::Context) {
        lens::matter(self.state.matter);
        if self.game_screen(ctx) {
            return;
        }
        self.shortcuts(ctx);
        let (now, seen, focused) =
            ctx.input(|i| (i.time, i.viewport().minimized != Some(true), i.focused));
        let own = self.palette(now);
        let cover = self.adapted(now);
        let a = self.state.adapt;
        let part = |follows: bool| cover.filter(|_| follows).unwrap_or(own);
        let (p, left, right, player) =
            (part(a.middle), part(a.left), part(a.right), part(a.player));
        self.tell_discord();
        if self.recoloring && seen {
            ctx.request_repaint();
        }
        if self.state.paint.moves() && seen {
            // Slow color needs few frames: fewer still when nobody works in this window.
            let calm = self.state.reduced_motion || !focused;
            ctx.request_repaint_after(Duration::from_millis(if calm { 250 } else { 66 }));
        }
        self.style(ctx, p);
        if lens::ready() {
            under_popups(ctx, p);
        }
        egui::CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                let view = ui.max_rect();
                let plan = Plan::new(view, self.deck.track.is_some());
                let transform = motion::begin(ui, plan.board, self.state.reduced_motion);
                let back = transform.inverse().mul_rect(view);
                let mut backdrop = ui.painter().clone();
                backdrop.set_clip_rect(back);
                wallpaper(&backdrop, back, p);
                let doodles = ui.painter().add(egui::Shape::Noop);
                if lens::ready() {
                    backdrop.add(lens::scene(back));
                }
                self.masthead(ui, &plan, p);
                self.menu(ui, &plan, left);
                if self.menu_edit {
                    self.menu_editor(ui, plan.lists, left);
                } else {
                    self.playlists(ui, plan.lists, left);
                }
                let page = plan.page();
                zone(ui, page, ("content", format!("{:?}", self.page)), |ui| {
                    let bed = ui.painter().add(egui::Shape::Noop);
                    let mut top = 0.;
                    // A finger drags the page. A mouse that moves and presses at once would throw it away.
                    let finger = ui.input(|i| i.any_touches());
                    let mut area = egui::ScrollArea::vertical()
                        .drag_to_scroll(finger)
                        .id_salt(("body", format!("{:?}", self.page)))
                        .scroll_bar_rect(page.with_max_y(plan.content.bottom()))
                        .auto_shrink([false, false]);
                    // After a restart the list grows until its old place exists again.
                    let still = self.page_wanted.is_none();
                    if let (Some(y), true) = (self.scroll_wanted, still) {
                        area = area.vertical_scroll_offset(y);
                    }
                    let scroll = area.show(ui, |ui| {
                        top = ui.min_rect().top();
                        ui.set_width(plan.content.width());
                        self.render_page(ui, p);
                        ui.add_space(page.bottom() - plan.content.bottom() + 4.);
                    });
                    if lens::ready() {
                        if let Some((r, seen)) = motion::line_glass(ui.ctx(), top) {
                            let glass = lens::glass(ui.ctx(), line_face(r, p, false, seen));
                            ui.painter().set(bed, glass);
                        }
                        // Lines dissolve on their way out instead of being cut off.
                        let gone = (scroll.state.offset.y / 24.).min(1.);
                        if gone > 0. {
                            let edge = page.with_max_y(page.top() + 26.);
                            let (top, end) = (edge.top(), edge.bottom());
                            ui.painter().add(lens::fade(edge, top, end, gone));
                        }
                        let below = page.with_min_y(plan.content.bottom() + 4.);
                        let (whole, none) = (plan.player.bottom() - 4., below.top());
                        ui.painter().add(lens::fade(below, whole, none, 1.));
                    }
                    if let (Some(y), true) = (self.scroll_wanted, still) {
                        let there = scroll.content_size.y - scroll.inner_rect.height() >= y;
                        let moved = ui.input(|i| i.raw_scroll_delta != Vec2::ZERO || i.time > 20.);
                        if there || moved {
                            self.scroll_wanted = None;
                        }
                    }
                    self.trace_page(scroll.state.offset.y);
                });
                if let Some(r) = plan.side {
                    self.side(ui, r, right);
                }
                let time = self.playbar(ui, plan.player, player);
                self.message(ui, &plan, p);
                self.whisper(ui, &plan, time, p);
                if self.together.calls.is_empty() {
                    self.ask_discord(ui, &plan, p);
                }
                self.call_above(ui, &plan, p);
                let marks = trail(&plan);
                motion::finish(
                    ui,
                    plan.board,
                    p,
                    doodles,
                    self.state.reduced_motion,
                    &marks,
                );
            });
    }
    fn masthead(&mut self, ui: &mut egui::Ui, plan: &Plan, p: Palette) {
        let lang = self.state.lang;
        // A long name of the listener's own gets smaller letters.
        let name = self.state.discord.name();
        let place = Rect::from_min_max(
            pos2(plan.menu.left() + 8., plan.search.top() - 2.),
            pos2(plan.menu.right() + 2., plan.search.bottom() + 2.),
        );
        let shown = readable(ui.ctx(), &name).into_owned();
        let wide = ui.painter().layout_no_wrap(shown, font(29., 700), p.text);
        let size = (29. * place.width() / wide.size().x.max(1.))
            .floor()
            .clamp(14., 29.);
        fit(
            ui.painter(),
            place,
            &name,
            size,
            700,
            p.text,
            Align2::LEFT_CENTER,
        );
        let mail = pos2(plan.queue.left() - 27., plan.queue.center().y);
        club_page::mail_button(self, ui, Rect::from_center_size(mail, Vec2::splat(38.)), p);
        if let Some(from) = self.updated_from.clone() {
            // A small mark, nothing more. It tells its story on hover and goes on a click.
            let at = pos2(plan.menu.right() - 13., plan.search.center().y);
            let r = Rect::from_center_size(at, Vec2::splat(26.));
            let story = format!(
                "{} {from} → {VERSION}. {}",
                tr(
                    lang,
                    "Updated and restarted:",
                    "Приложение обновлено и перезапущено:"
                ),
                tr(lang, "Click to hide.", "Нажми, чтобы скрыть.")
            );
            let mark = icon_button(ui, r, "updated", Icon::Fresh, &story, p, true);
            if mark.clicked() {
                self.updated_from = None;
            }
        }
        // Search is a field, not a page to go to first: type anywhere, results open below.
        zone(ui, plan.search, "masthead-search", |ui| {
            let resp = field_with(
                ui,
                "desk-query",
                &mut self.query,
                tr(lang, "Search tracks and artists", "Найти трек или артиста"),
                p,
                plan.search.width(),
                false,
                Some((Icon::Search, "Ctrl K")),
            );
            if self.search_focus {
                resp.request_focus();
                self.search_focus = false;
            }
            if resp.changed() {
                if !self.query.trim().is_empty() {
                    if self.page != Page::Search {
                        self.last_page = self.page.clone();
                        self.jump(Page::Search);
                    }
                    self.query_at = Some(ui.input(|i| i.time));
                } else {
                    self.query_at = None;
                    if self.page == Page::Search {
                        self.jump(match self.last_page.clone() {
                            Page::Queue | Page::Search => Page::Home,
                            page => page,
                        });
                    }
                }
            }
            if resp.lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                && !self.query.trim().is_empty()
            {
                self.jump(Page::Search);
                self.search_cloud();
            }
        });
        let q = plan.queue;
        // Together there is one queue, and it lies on its own page.
        let count = if self.in_room() {
            self.together.queue().len()
        } else {
            self.state.queue.len()
        };
        let qstr = if count > 0 {
            format!("{}  {count}", tr(lang, "Queue", "Очередь"))
        } else {
            tr(lang, "Queue", "Очередь").into()
        };
        let qr = interact(ui, q, "queue-toggle", &qstr);
        let feedback = motion::alive(&qr, true, Some(egui::Key::Q));
        let on = self.page == Page::Queue;
        feedback.paint(ui.painter(), q, || {
            pill_face(ui.painter(), q, 20., p, on, feedback.light);
            if qr.has_focus() {
                focus_ring(ui.painter(), q, p);
            }
            let ink = if on { p.on } else { p.text };
            icon(
                ui.painter(),
                Rect::from_center_size(pos2(q.left() + 21., q.center().y), Vec2::splat(18.)),
                Icon::List,
                ink,
            );
            fit(
                ui.painter(),
                Rect::from_min_max(q.min + vec2(37., 0.), pos2(q.right() - 32., q.bottom())),
                &qstr,
                14.5,
                600,
                ink,
                Align2::LEFT_CENTER,
            );
            key(
                ui.painter(),
                Rect::from_center_size(pos2(q.right() - 19., q.center().y), vec2(21., 21.)),
                p,
                "Q",
                on,
            );
        });
        if feedback.clicked {
            self.queue_toggle();
        }
    }
    /// Where the chosen piece of the menu is: on its way, in its place, or in the hand.
    fn menu_drop(&mut self, ui: &mut egui::Ui, plan: &Plan, i: usize, n: usize) -> MenuDrop {
        let (ctx, id) = (ui.ctx().clone(), egui::Id::new("menu-pill"));
        let slot = plan.slot(i as f32);
        let to = |y: f32| Rect::from_min_size(pos2(slot.left(), y), slot.size());
        let last = ctx
            .data(|d| d.get_temp::<f32>(id.with("top")))
            .unwrap_or(slot.top());
        // The entries above take the presses, this one only hears that it is dragged.
        let resp = ui.interact(to(last), id.with("hold"), Sense::drag());
        let at = resp.interact_pointer_pos();
        if let Some(pt) = at.filter(|_| resp.drag_started()) {
            self.menu_hold = Some(pt.y - last);
        }
        let low = plan.slot(n.saturating_sub(1) as f32).top();
        let held = at
            .zip(self.menu_hold)
            .map(|(pt, grab)| (pt.y - grab).clamp(plan.slot(0.).top(), low));
        let mut chosen = None;
        if resp.drag_stopped() || at.is_none() {
            if self.menu_hold.take().is_some() {
                let near = ((last - plan.slot(0.).top()) / plan.step).round() as usize;
                chosen = Some(near.min(n - 1)).filter(|k| *k != i);
            }
        }
        let want = held.unwrap_or(slot.top());
        let top = motion::follow(&ctx, id, want, if held.is_some() { 45. } else { 24. });
        let tail = motion::follow(&ctx, id.with("tail"), want, 13.);
        ctx.data_mut(|d| d.insert_temp(id.with("top"), top));
        let far = (top - tail).abs();
        let moves = held.is_some() || far > 3.;
        if held.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        MenuDrop {
            at: to(top),
            tail: (far > 5.).then(|| {
                // What is left behind gets smaller the farther the drop is.
                let k = 1. - (far / (plan.step * 2.6)).min(1.) * 0.7;
                Rect::from_center_size(to(tail).center(), slot.size() * vec2(k, k))
            }),
            lift: ctx.animate_bool_with_time(id.with("lift"), moves, 0.13),
            to: chosen,
        }
    }
    fn menu(&mut self, ui: &mut egui::Ui, plan: &Plan, p: Palette) {
        let lang = self.state.lang;
        surface(ui.painter(), plan.menu, p, Surface::Card);
        let mut place = None;
        let mut edit = false;
        zone(ui, plan.menu, "nav", |ui| {
            let order = self.state.menu();
            // The bright piece flows from the old entry to the new one.
            let here = order.iter().position(|n| nav(lang, *n).0 == self.page);
            let here = here.filter(|_| !self.menu_edit);
            let drop = here.map(|i| self.menu_drop(ui, plan, i, order.len()));
            let pill = drop.as_ref().map(|d| d.at);
            if let Some(d) = &drop {
                if d.lift < 0.99 {
                    pill_seen(ui.painter(), d.at, 19., p, true, 0., 1. - d.lift);
                }
                if let Some(i) = d.to {
                    self.jump(nav(lang, order[i]).0);
                }
            }
            for (i, n) in order.iter().enumerate() {
                let (page, name, ico) = nav(lang, *n);
                let mut r = plan.slot(i as f32);
                if self.menu_edit {
                    let resp = ui
                        .interact(r, egui::Id::new(("menu", *n)), Sense::click_and_drag())
                        .on_hover_cursor(egui::CursorIcon::Grab);
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            true,
                            format!(
                                "{name}, {} {}. {}",
                                tr(lang, "position", "место"),
                                i + 1,
                                tr(lang, "Arrows move it", "Стрелки двигают")
                            ),
                        )
                    });
                    if let Some(pt) = resp.interact_pointer_pos() {
                        if resp.drag_started() {
                            self.menu_drag = Some((*n, pt.y - r.top()));
                        }
                        if let Some((_, grab)) = self.menu_drag.filter(|(d, _)| d == n) {
                            let y = (pt.y - grab - plan.menu.top() - 7.) / plan.step;
                            let y = y.clamp(0., order.len() as f32 - 1.);
                            r = plan.slot(y);
                            place = Some((i, y.round() as usize));
                        }
                    }
                    if resp.drag_stopped() {
                        self.menu_drag = None;
                        self.save();
                    }
                    if resp.has_focus() {
                        ui.memory_mut(|m| {
                            m.set_focus_lock_filter(
                                resp.id,
                                egui::EventFilter {
                                    vertical_arrows: true,
                                    ..Default::default()
                                },
                            )
                        });
                        let (up, down) = ui.input(|i| {
                            (
                                i.key_pressed(egui::Key::ArrowUp),
                                i.key_pressed(egui::Key::ArrowDown),
                            )
                        });
                        if up && i > 0 {
                            place = Some((i, i - 1));
                        } else if down && i + 1 < order.len() {
                            place = Some((i, i + 1));
                        }
                    }
                    let held = self.menu_drag.is_some_and(|(d, _)| d == *n);
                    if held {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    }
                    grip_item(ui, r, name, ico, p, held, resp.hovered(), resp.has_focus());
                } else {
                    let covered = pill.map_or(0., |pill| pill.intersect(r).height().max(0.));
                    let lifted = drop.as_ref().map_or(0., |d| d.lift);
                    let lit = covered / r.height() * (1. - lifted);
                    let resp = rail_item(ui, r, *n, i, name, ico, p, lit);
                    if resp.0 {
                        self.jump(page);
                    }
                    motion::own_right_click(ui.ctx(), r);
                    resp.1.context_menu(|ui| {
                        if ui.button(tr(lang, "Edit menu", "Изменить меню")).clicked() {
                            edit = true;
                            ui.close_menu();
                        }
                    });
                }
            }
            if let Some(d) = &drop {
                let swell = 3. * d.lift;
                drop_face(ui.painter(), d.at.expand(swell), d.tail, p, d.lift);
            }
        });
        if edit {
            self.menu_edit = true;
        }
        if let Some((from, to)) = place {
            if self.state.move_menu(from, to) && self.menu_drag.is_none() {
                self.save();
            }
        }
    }
    fn menu_editor(&mut self, ui: &mut egui::Ui, r: Rect, p: Palette) {
        let l = self.state.lang;
        surface(ui.painter(), r, p, Surface::Card);
        zone(ui, r.shrink(14.), "menu-editor", |ui| {
            // In a low window the two buttons matter more than the words.
            if r.height() > 150. {
                label(ui, tr(l, "Edit menu", "Правка меню"), 18., p.text);
                label(
                    ui,
                    tr(
                        l,
                        "Drag the entries into your order.",
                        "Перетащи пункты в удобном порядке.",
                    ),
                    13.,
                    p.soft,
                );
            }
            if button(ui, tr(l, "Done", "Готово"), p, true).clicked() {
                self.menu_edit = false;
                self.menu_drag = None;
            }
            if !self.state.nav.is_empty()
                && button(ui, tr(l, "Default order", "Вернуть как было"), p, false).clicked()
            {
                self.state.nav.clear();
                self.save();
            }
        });
    }
    fn playlists(&mut self, ui: &mut egui::Ui, r: Rect, p: Palette) {
        let l = self.state.lang;
        surface(ui.painter(), r, p, Surface::Card);
        let head = Rect::from_min_size(r.min + vec2(15., 6.), vec2(r.width() - 55., 34.));
        fit(
            ui.painter(),
            head,
            tr(l, "Playlists", "Плейлисты"),
            14.,
            600,
            p.soft,
            Align2::LEFT_CENTER,
        );
        let plus = Rect::from_center_size(pos2(r.right() - 24., r.top() + 23.), Vec2::splat(32.));
        if icon_button(
            ui,
            plus,
            "playlist-new",
            if self.naming { Icon::Close } else { Icon::Plus },
            tr(l, "New playlist", "Новый плейлист"),
            p,
            false,
        )
        .clicked()
        {
            self.naming = !self.naming;
            self.new_playlist.clear();
            if self.naming {
                ui.memory_mut(|m| m.request_focus(egui::Id::new("new-playlist")));
            }
        }
        let body = Rect::from_min_max(r.min + vec2(8., 42.), r.max - vec2(5., 7.));
        zone(ui, body, "playlist-list", |ui| {
            ui.spacing_mut().item_spacing.y = 3.;
            if self.naming {
                let w = ui.available_width() - 6.;
                let resp = field(
                    ui,
                    "new-playlist",
                    &mut self.new_playlist,
                    tr(l, "Name, then Enter", "Название и Enter"),
                    p,
                    w,
                    false,
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    if let Some(i) = self.state.create_playlist(&self.new_playlist) {
                        self.new_playlist.clear();
                        self.naming = false;
                        self.jump(Page::Playlist(i));
                        self.save();
                    } else {
                        self.say(
                            "Give the playlist a new, unused name.",
                            "Дай плейлисту новое название, такое уже есть или оно пустое.",
                        );
                        resp.request_focus();
                    }
                }
            }
            egui::ScrollArea::vertical()
                .id_salt("playlists")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut go = None;
                    for (i, pl) in self.state.playlists.iter().enumerate() {
                        let page = Page::Playlist(i);
                        if list_item(ui, ("own", i), &pl.name, None, p, self.page == page) {
                            go = Some(page);
                        }
                    }
                    if let Some(d) = &self.account_data {
                        for (i, pl) in d.playlists.iter().enumerate() {
                            let page = Page::CloudPlaylist(i);
                            let on = self.page == page;
                            if list_item(ui, ("cloud", i), pl.title(), Some("SC"), p, on) {
                                go = Some(page);
                            }
                        }
                        if d.next_playlists.is_some() && !self.busy.account {
                            // The end of the list came into view: bring the next page.
                            let (end, _) = ui.allocate_exact_size(vec2(1., 8.), Sense::hover());
                            if ui.is_rect_visible(end) {
                                self.more_account_playlists();
                            }
                        }
                    }
                    if let Some(page) = go {
                        self.jump(page);
                    }
                    let none = self.state.playlists.is_empty()
                        && self
                            .account_data
                            .as_ref()
                            .is_none_or(|d| d.playlists.is_empty());
                    if none && !self.naming {
                        ui.horizontal_wrapped(|ui| {
                            ui.add_space(6.);
                            label(
                                ui,
                                tr(l, "Press + to make one.", "Нажми +, чтобы создать."),
                                13.,
                                p.soft,
                            );
                        });
                    }
                });
        });
    }
    /// The current cover and what comes next. Only in a window that is wide enough. The name leads
    /// to the page of the track, the author to the profile.
    fn side(&mut self, ui: &mut egui::Ui, r: Rect, p: Palette) {
        let l = self.state.lang;
        surface(ui.painter(), r, p, Surface::Card);
        let inner = r.shrink(16.);
        let cover = inner.width().min(r.height() * 0.46);
        let art = Rect::from_center_size(
            pos2(inner.center().x, inner.top() + cover * 0.5),
            Vec2::splat(cover),
        );
        let Some(track) = self.deck.track.clone() else {
            return;
        };
        zone(ui, art, "side-art", |ui| {
            self.track_art(ui, art.size(), p, 0, &track)
        });
        let y = art.bottom() + 12.;
        let line = Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), 26.));
        self.title_line(ui, line, &track, 19., p);
        self.author_line(ui, line.translate(vec2(0., 24.)), &track, 14., p);
        let list = Rect::from_min_max(pos2(inner.left(), y + 62.), inner.max);
        if list.height() < 70. {
            return;
        }
        let room = ((list.height() - 24.) / 40.) as usize;
        let next = if self.in_room() {
            vec![]
        } else {
            self.state.planned(&self.flow, room)
        };
        if next.is_empty() {
            return;
        }
        fit(
            ui.painter(),
            Rect::from_min_size(list.min, vec2(list.width(), 20.)),
            tr(l, "Next", "Дальше"),
            13.,
            600,
            p.soft,
            Align2::LEFT_CENTER,
        );
        let mut go = None;
        for (i, t) in next.iter().enumerate() {
            let row = Rect::from_min_size(
                list.min + vec2(0., 24. + i as f32 * 40.),
                vec2(list.width(), 38.),
            );
            let resp = interact(ui, row, ("ahead", i), &t.title);
            let feedback = motion::alive(&resp, true, None);
            if feedback.light > 0.001 {
                ui.painter().rect_filled(
                    row.expand2(vec2(5., 0.)),
                    10,
                    alpha(p.soft, (feedback.light * 28.) as u8),
                );
            }
            if resp.has_focus() {
                focus_ring(ui.painter(), row, p);
            }
            if feedback.clicked {
                go = Some(t.clone());
            }
            let small =
                Rect::from_center_size(pos2(row.left() + 16., row.center().y), Vec2::splat(32.));
            zone(ui, small, ("side-next", i), |ui| {
                self.track_art(ui, small.size(), p, i, t)
            });
            let text = Rect::from_min_max(
                pos2(small.right() + 10., row.top() + 1.),
                pos2(row.right(), row.top() + 20.),
            );
            fit(
                ui.painter(),
                text,
                &t.title,
                13.5,
                600,
                p.text,
                Align2::LEFT_CENTER,
            );
            fit(
                ui.painter(),
                text.translate(vec2(0., 17.)),
                self.artist(t),
                12.,
                500,
                p.soft,
                Align2::LEFT_CENTER,
            );
        }
        if let Some(t) = go {
            self.play_ahead(t);
        }
    }
    /// Asked once, while music plays and Discord is open. One press, nothing to type.
    fn ask_discord(&mut self, ui: &mut egui::Ui, plan: &Plan, p: Palette) {
        let d = &self.state.discord;
        if d.asked || d.enabled || !self.deck.playing || !self.toast.0.is_empty() {
            return;
        }
        if !*self.discord_here.get_or_insert_with(discord::here) {
            return;
        }
        let l = self.state.lang;
        let size = vec2(plan.content.width().min(560.), 92.);
        let r = Rect::from_center_size(
            pos2(
                plan.content.center().x,
                plan.player.top() - 14. - size.y * 0.5,
            ),
            size,
        );
        // Whatever lies under the question must not take its clicks.
        ui.interact(r, ui.id().with("discord-ask"), Sense::click());
        surface(ui.painter(), r, p, Surface::Slab);
        let mut answer = None;
        zone(ui, r.shrink2(vec2(18., 12.)), "discord-ask", |ui| {
            label(
                ui,
                tr(
                    l,
                    "Show friends on Discord what you listen to?",
                    "Показывать друзьям в Discord, что ты слушаешь?",
                ),
                15.5,
                p.text,
            );
            ui.horizontal(|ui| {
                if button(ui, tr(l, "Show", "Показывать"), p, true).clicked() {
                    answer = Some(true);
                }
                if button(ui, tr(l, "No, thanks", "Не надо"), p, false).clicked() {
                    answer = Some(false);
                }
            });
        });
        if let Some(yes) = answer {
            self.state.discord.asked = true;
            self.state.discord.enabled = yes;
            self.save();
        }
    }
    /// A short message above the player. It never moves or shrinks a control.
    fn message(&mut self, ui: &mut egui::Ui, plan: &Plan, p: Palette) {
        if self.toast.0.is_empty() {
            return;
        }
        let max = plan.content.width() - 40.;
        let g = ui
            .painter()
            .layout(self.toast.0.clone(), font(14., 600), p.text, max - 36.);
        let size = g.size() + vec2(36., 20.);
        let r = Rect::from_center_size(
            pos2(
                plan.content.center().x,
                plan.player.top() - 14. - size.y * 0.5,
            ),
            size,
        );
        surface(ui.painter(), r, p, Surface::Slab);
        ui.painter().galley(r.min + vec2(18., 10.), g, p.text);
        let resp = ui.interact(r, ui.id().with("toast"), Sense::click());
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Label, true, self.toast.0.as_str())
        });
        if resp.clicked() {
            self.toast.1 = 0.;
            ui.ctx().request_repaint();
        }
    }
}
