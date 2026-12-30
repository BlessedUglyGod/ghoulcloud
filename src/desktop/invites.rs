//! Invitations, for the owner only: make, copy, change, take back. The server decides who the owner
//! is; this page only shows what it answers.
use super::*;
use egui::{pos2, vec2, Align2};
use ghoulcloud::service::{Change, Invite};
const TERMS: [u32; 4] = [1, 7, 30, 90];
const PEOPLE: [u32; 4] = [1, 3, 5, 10];

fn term(l: Language, days: u32) -> String {
    match (l, days) {
        (Language::Russian, 1) => "1 день".into(),
        (Language::Russian, n) => format!("{n} дн."),
        (_, 1) => "1 day".into(),
        (_, n) => format!("{n} days"),
    }
}
impl App {
    pub(super) fn open_invites(&mut self) {
        self.jump(Page::Invites);
        self.change_invites(Change::List);
    }
    pub(super) fn copy_invite(&mut self, ctx: &egui::Context, code: &str) {
        ctx.copy_text(code.to_owned());
        self.say("Code copied.", "Код скопирован.");
    }
    pub(super) fn invites_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        if !self.owner() {
            self.jump(Page::CloudLibrary);
            return;
        }
        // A new code is copied at once: the next thing to do with it is to send it.
        if let Some(code) = self.invites.as_mut().and_then(|v| v.invite.take()) {
            self.copy_invite(ui.ctx(), &code);
        }
        let all = self.invites.clone();
        pages::head(ui, p, tr(l, "Invitations", "Приглашения"), |ui| {
            if self.busy.invites {
                ui.spinner();
            } else if button(ui, tr(l, "Refresh", "Обновить"), p, false).clicked() {
                self.change_invites(Change::List);
            }
        });
        self.new_invite(ui, p);
        let on = self.cloud_game();
        let name = tr(
            l,
            "Rhythm with SoundCloud tracks, for everybody",
            "Ритм под треки SoundCloud, для всех",
        );
        if switch(ui, "all-rhythm", name, on, p) {
            self.switch_for_all("rhythm", !on);
        }
        let Some(all) = all else {
            return;
        };
        ui.add_space(4.);
        ui.horizontal(|ui| {
            ui.set_min_height(36.);
            for (ended, name) in [
                (false, tr(l, "Active", "Действуют")),
                (true, tr(l, "Ended", "Закончились")),
            ] {
                let n = all
                    .invites
                    .iter()
                    .filter(|v| v.ended(all.now) == ended)
                    .count();
                if button(ui, format!("{name}  {n}"), p, self.invites_ended == ended).clicked() {
                    self.invites_ended = ended;
                }
            }
            label(
                ui,
                format!(
                    "{} {} {} {}",
                    tr(l, "People:", "Людей:"),
                    all.users,
                    tr(l, "of", "из"),
                    all.max_users
                ),
                14.,
                p.soft,
            );
        });
        let rows: Vec<&Invite> = all
            .invites
            .iter()
            .filter(|v| v.ended(all.now) == self.invites_ended)
            .collect();
        if rows.is_empty() {
            label(ui, tr(l, "Nothing here.", "Здесь пусто."), 15., p.soft);
        }
        for v in rows {
            ui.push_id(&v.id, |ui| {
                self.invite_row(ui, p, v, all.now, all.max_users)
            });
        }
    }
    fn new_invite(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        panel(ui, p, |ui| {
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 150.).max(120.);
                field(
                    ui,
                    "invite-label",
                    &mut self.invite_new.label,
                    tr(
                        l,
                        "Who is it for? Only you see this",
                        "Для кого? Видишь только ты",
                    ),
                    p,
                    w,
                    false,
                );
                if button(ui, tr(l, "Create code", "Создать код"), p, true).clicked()
                    && !self.busy.invites
                {
                    let n = std::mem::take(&mut self.invite_new.label);
                    self.change_invites(Change::Create {
                        label: n,
                        uses: self.invite_new.people,
                        days: self.invite_new.days,
                    });
                    self.invites_ended = false;
                }
            });
            ui.horizontal_wrapped(|ui| {
                label(ui, tr(l, "People", "Людей"), 14., p.soft);
                for n in PEOPLE {
                    if button(ui, n.to_string(), p, self.invite_new.people == n).clicked() {
                        self.invite_new.people = n;
                    }
                }
                ui.add_space(10.);
                label(ui, tr(l, "Works for", "Действует"), 14., p.soft);
                for n in TERMS {
                    if button(ui, term(l, n), p, self.invite_new.days == n).clicked() {
                        self.invite_new.days = n;
                    }
                }
            });
        });
    }
    fn invite_row(&mut self, ui: &mut egui::Ui, p: Palette, v: &Invite, now: u64, most: u32) {
        let l = self.state.lang;
        let open = self.invite_edit.as_ref().is_some_and(|e| e.id == v.id);
        panel(ui, p, |ui| {
            let (r, seen) = ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::hover());
            let right = zone(ui, r.with_max_x(r.max.x - 5.), "buttons", |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, tr(l, "Change", "Изменить"), p, open).clicked() {
                        self.invite_edit = (!open).then(|| InviteEdit {
                            id: v.id.clone(),
                            label: v.label.clone(),
                            left: v.left,
                            days: None,
                            remove: false,
                        });
                    }
                    if let Some(code) = v.code.as_ref().filter(|_| !v.ended(now)) {
                        if button(ui, tr(l, "Copy", "Копировать"), p, false).clicked() {
                            self.copy_invite(ui.ctx(), code);
                        }
                    }
                    ui.min_rect().left()
                })
                .inner
            });
            let text = Rect::from_min_max(r.min, pos2(right - 12., r.min.y + 24.));
            let name = match (&v.label, &v.code) {
                (n, Some(c)) if n.is_empty() => c.clone(),
                (n, Some(c)) => format!("{n}  ·  {c}"),
                (n, None) if n.is_empty() => tr(l, "Older code", "Старый код").into(),
                (n, None) => n.clone(),
            };
            fit(
                ui.painter(),
                text,
                &name,
                16.,
                600,
                p.text,
                Align2::LEFT_CENTER,
            );
            let mut about = format!(
                "{}: {}   ·   {}: {}",
                tr(l, "Places left", "Осталось мест"),
                v.left,
                tr(l, "Came in", "Вошли"),
                v.joined
            );
            let left = v.days_left(now);
            about += &if left == 0 {
                format!("   ·   {}", tr(l, "expired", "срок вышел"))
            } else {
                format!("   ·   {} {}", tr(l, "works for", "ещё"), term(l, left))
            };
            if v.owner {
                about += tr(l, "   ·   yours", "   ·   твой");
            }
            // The words are painted, so screen readers get them here.
            seen.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("{name}. {about}"))
            });
            fit(
                ui.painter(),
                text.translate(vec2(0., 22.)),
                &about,
                13.,
                500,
                p.soft,
                Align2::LEFT_CENTER,
            );
            if open {
                self.invite_editor(ui, p, v, most);
            }
        });
    }
    fn invite_editor(&mut self, ui: &mut egui::Ui, p: Palette, v: &Invite, most: u32) {
        let l = self.state.lang;
        let Some(mut e) = self.invite_edit.take() else {
            return;
        };
        let mut go = None;
        if e.remove {
            label(
                ui,
                if v.joined == 0 || v.owner && v.joined == 1 {
                    tr(l, "Delete this code?", "Удалить этот код?").to_owned()
                } else {
                    format!(
                        "{} {}.",
                        tr(
                            l,
                            "Delete the code only, or sign out everybody who came in with it? People:",
                            "Удалить только код или ещё и закрыть вход тем, кто по нему вошёл? Людей:",
                        ),
                        v.joined
                    )
                },
                15.,
                p.text,
            );
            ui.horizontal_wrapped(|ui| {
                if button(ui, tr(l, "Only the code", "Только код"), p, true).clicked() {
                    go = Some(Change::Remove {
                        id: v.id.clone(),
                        people: false,
                    });
                }
                if v.joined > v.owner as u32
                    && button(ui, tr(l, "Code and people", "Код и людей"), p, false).clicked()
                {
                    go = Some(Change::Remove {
                        id: v.id.clone(),
                        people: true,
                    });
                }
                if button(ui, tr(l, "Keep", "Оставить"), p, false).clicked() {
                    e.remove = false;
                }
            });
        } else {
            let w = ui.available_width().min(420.);
            field(
                ui,
                "invite-edit",
                &mut e.label,
                tr(l, "Who is it for?", "Для кого?"),
                p,
                w,
                false,
            );
            ui.horizontal_wrapped(|ui| {
                label(ui, tr(l, "Places left", "Осталось мест"), 14., p.soft);
                if button(ui, "−", p, false).clicked() {
                    e.left = e.left.saturating_sub(1);
                }
                label(ui, e.left.to_string(), 16., p.text);
                if button(ui, "+", p, false).clicked() {
                    e.left = (e.left + 1).min(most);
                }
                ui.add_space(10.);
                label(ui, tr(l, "From now for", "С этого момента"), 14., p.soft);
                for n in TERMS {
                    if button(ui, term(l, n), p, e.days == Some(n)).clicked() {
                        e.days = (e.days != Some(n)).then_some(n);
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                if button(ui, tr(l, "Save", "Сохранить"), p, true).clicked() {
                    go = Some(Change::Edit {
                        id: v.id.clone(),
                        label: e.label.clone(),
                        left: e.left,
                        days: e.days,
                    });
                }
                if button(ui, tr(l, "Delete…", "Удалить…"), p, false).clicked() {
                    e.remove = true;
                }
            });
        }
        match go {
            Some(c) if !self.busy.invites => self.change_invites(c),
            _ => self.invite_edit = Some(e),
        }
    }
}
