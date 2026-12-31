//! "Listen together": start or join a session, find people, change the common queue.
use super::*;
use egui::{pos2, vec2, Align2};
use ghoulcloud::together::{link, spaced, Add, Item, Op, Song};
/// The server takes this many tracks of one playlist.
const LIST: usize = 200;

impl App {
    /// What is pressed here counts for the session. Who waits for others in a session of their own
    /// still has the own music and the own queue.
    pub(super) fn in_room(&self) -> bool {
        self.together
            .room
            .as_ref()
            .is_some_and(|r| !r.idle() || r.members.len() > 1 && !r.led_by(&self.together.id))
    }
    /// Once per frame: what the others did, and whether we are still who we were.
    pub(super) fn follow_party(&mut self, ctx: &egui::Context) {
        let was = self.together.shared();
        self.together = self.party.view();
        let is = self.together.shared();
        if was && !is {
            // The deck is ours again and goes on with our own list.
            self.send_plan();
        } else if !was && is && self.game.is_some() {
            // The music belongs to everybody now, a round would stop and start it.
            self.drop_game(ctx);
        }
        if let Some(why) = self.party.notice() {
            self.status = words(self.state.lang, &why);
        }
        let name = self.account_data.as_ref().map(|d| d.username.clone());
        let me = (name, self.state.visible == Some(true));
        // The variant for pictures runs with somebody's real sign-in: it must not walk into the
        // session they are listening in.
        if cfg!(feature = "puppet") {
            return;
        }
        if self.told_party != me && self.account.as_ref().is_none_or(|s| s.by_server()) {
            self.party.me(me
                .0
                .clone()
                .zip(self.account.clone())
                .map(|(name, session)| Me {
                    session,
                    name,
                    visible: me.1,
                    urn: self.my_urn().map(str::to_owned),
                }));
            self.told_party = me;
        }
        // An invitation from Discord waits until the sign-in is back.
        if self.pending_join.is_some() {
            if self.account_data.is_some() {
                if let Some(code) = self.pending_join.take() {
                    self.party.ask(Op::Join { code });
                    self.jump(Page::Together);
                }
            } else if self.account.is_none()
                && !self.busy.account
                && self.page != Page::CloudLibrary
            {
                self.say(
                    "Sign in first, then you join by yourself.",
                    "Сначала войди в аккаунт, потом подключишься сам.",
                );
                self.jump(Page::CloudLibrary);
            }
        }
        if !self.together.calls.is_empty() && !ctx.input(|i| i.focused) {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }
    }
    /// Shares one track. With `after` everybody hears it now, and these follow.
    pub(super) fn share(&mut self, t: &Track, after: Option<Vec<Song>>) {
        let Some(track) = Song::of(t) else {
            self.say(
                "Files from this PC cannot be played for the others.",
                "Файлы с этого ПК остальным не сыграть, только треки SoundCloud.",
            );
            return;
        };
        let play = after.is_some();
        self.party.ask(Op::Add {
            items: vec![Add::One { track }],
            play,
            after,
        });
        if !play {
            self.say("Added for everybody.", "Добавлено в общую очередь.");
        }
    }
    /// A whole playlist as one block of the common queue.
    pub(super) fn share_list(&mut self, title: &str, rows: &[Track]) {
        let tracks: Vec<Song> = rows.iter().filter_map(Song::of).take(LIST).collect();
        if tracks.is_empty() {
            self.say(
                "There are no SoundCloud tracks in it.",
                "В нём нет треков SoundCloud.",
            );
            return;
        }
        self.party.ask(Op::Add {
            items: vec![Add::List {
                title: title.into(),
                tracks,
            }],
            play: false,
            after: None,
        });
        self.say("Added for everybody.", "Добавлено в общую очередь.");
    }
    pub(super) fn share_button(
        &mut self,
        ui: &mut egui::Ui,
        p: Palette,
        title: &str,
        rows: &[Track],
    ) {
        let name = tr(self.state.lang, "To the common queue", "В общую очередь");
        if self.in_room() && !rows.is_empty() && button(ui, name, p, false).clicked() {
            self.share_list(title, rows);
        }
    }
    pub(super) fn together_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        let view = self.together.clone();
        pages::head(
            ui,
            p,
            tr(l, "Listen together", "Слушать вместе"),
            |ui| {
                let room = view.room.is_some();
                if room && button(ui, tr(l, "Leave", "Выйти"), p, false).clicked() {
                    self.party.ask(Op::Leave);
                }
            },
        );
        if self.account_data.is_none() {
            pages::empty(
                ui,
                p,
                tr(
                    l,
                    "Sign in to listen with friends.",
                    "Войди в аккаунт, чтобы слушать с друзьями.",
                ),
                "",
            );
            self.sign_in(ui, p, true);
            return;
        }
        self.calls(ui, p);
        if let Some(room) = &view.room {
            panel(ui, p, |ui| {
                let names: Vec<_> = room
                    .members
                    .iter()
                    .map(|m| {
                        if m.id == view.id {
                            format!("{} ({})", m.name, tr(l, "you", "ты"))
                        } else {
                            m.name.clone()
                        }
                    })
                    .collect();
                label(ui, names.join(",  "), 17., p.text);
                ui.horizontal_wrapped(|ui| {
                    for m in room.members.iter().filter(|m| m.id != view.id) {
                        let Some(urn) = &m.urn else { continue };
                        let name = format!("{}: {}", tr(l, "Profile", "Профиль"), m.name);
                        if button(ui, &name, p, false).clicked() {
                            self.visit_urn(urn);
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    let code = spaced(&room.code);
                    label(ui, tr(l, "Code", "Код"), 14., p.soft);
                    label(ui, &code, 18., p.accent);
                    let name = tr(l, "Copy the link", "Скопировать ссылку");
                    if button(ui, name, p, true).clicked() {
                        ui.ctx().copy_text(link(&room.code));
                        self.say(
                            "Link copied. It opens NullCloud, or the page to get it.",
                            "Ссылка скопирована. Она откроет NullCloud или страницу, где его скачать.",
                        );
                    }
                    if button(ui, tr(l, "Copy the code", "Скопировать код"), p, false).clicked() {
                        ui.ctx().copy_text(code);
                        self.say(
                            "Code copied. Your friend enters it on this page.",
                            "Код скопирован. Друг вводит его на этой же странице.",
                        );
                    }
                });
                let hint = if self.state.discord.enabled {
                    tr(
                        l,
                        "In Discord: press + in a chat and invite to NullCloud. To somebody without the app send the link.",
                        "В Discord: нажми + в чате и пригласи в NullCloud. Кому ещё нужно скачать приложение, отправь ссылку.",
                    )
                } else {
                    tr(
                        l,
                        "To invite from Discord, turn on the Discord card in Settings.",
                        "Чтобы звать через Discord, включи карточку Discord в Настройках.",
                    )
                };
                label(ui, hint, 13.5, p.soft);
                if room.idle() && room.members.len() < 2 {
                    let text = tr(
                        l,
                        "While you wait, your own music and queue go on. When somebody comes, the track that plays and the next three stay, and the queue belongs to everybody.",
                        "Пока ты один, играет твоя музыка и твоя очередь. Когда кто-то зайдёт, останутся этот трек и три следующих, и очередь станет общей.",
                    );
                    label(ui, text, 14.5, p.text);
                }
            });
        } else {
            panel(ui, p, |ui| {
                label(
                    ui,
                    tr(
                        l,
                        "One queue for all, and everybody can change it. Each of you hears it from SoundCloud with your own sign-in.",
                        "Одна очередь на всех, менять её может каждый. Музыка идёт у каждого со своего SoundCloud.",
                    ),
                    14.5,
                    p.soft,
                );
                ui.horizontal_wrapped(|ui| {
                    if button(ui, tr(l, "Start a session", "Начать сеанс"), p, true).clicked()
                    {
                        self.party.ask(Op::Open);
                    }
                    ui.add_space(8.);
                    let hint = tr(l, "Friend's code", "Код друга");
                    let f = field(ui, "room-code", &mut self.room_code, hint, p, 190., false);
                    let enter = f.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (button(ui, tr(l, "Join", "Подключиться"), p, false).clicked() || enter)
                        && !self.room_code.trim().is_empty()
                    {
                        let code = std::mem::take(&mut self.room_code);
                        self.party.ask(Op::Join { code });
                    }
                });
            });
        }
        // Alone, the next thing is to call somebody. In company it is the music.
        let company = view.room.as_ref().is_some_and(|r| r.members.len() > 1);
        if company {
            self.common_queue(ui, p, view.queue());
        }
        self.people(ui, p);
        if self.in_room() && !company {
            self.common_queue(ui, p, view.queue());
        }
    }
    fn people(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        let view = self.together.clone();
        panel(ui, p, |ui| {
            label(
                ui,
                tr(l, "People in NullCloud", "Люди в NullCloud"),
                18.,
                p.text,
            );
            let on = self.state.visible == Some(true);
            if self.state.visible.is_none() {
                label(
                    ui,
                    tr(
                        l,
                        "Show you in this list while the app is open? The others see your SoundCloud name, can open your profile and call you. You see those who agreed as well.",
                        "Показывать тебя в этом списке, пока приложение открыто? Остальные увидят твоё имя SoundCloud, смогут открыть профиль и позвать. Ты увидишь тех, кто тоже согласился.",
                    ),
                    14.5,
                    p.text,
                );
                let mut answer = None;
                ui.horizontal(|ui| {
                    if button(ui, tr(l, "Show me", "Показывать"), p, true).clicked() {
                        answer = Some(true);
                    }
                    if button(ui, tr(l, "No", "Не надо"), p, false).clicked() {
                        answer = Some(false);
                    }
                });
                if answer.is_some() {
                    self.state.visible = answer;
                    self.save();
                }
                return;
            }
            if switch(ui, "visible", tr(l, "Others see me", "Меня видно"), on, p) {
                self.state.visible = Some(!on);
                self.save();
            }
            if !on {
                return;
            }
            let here: Vec<_> = view.room.iter().flat_map(|r| &r.members).collect();
            let others: Vec<_> = view
                .people
                .iter()
                .filter(|x| !here.iter().any(|m| m.id == x.id))
                .collect();
            if others.is_empty() {
                label(
                    ui,
                    tr(
                        l,
                        "Nobody else is here right now. Your friend has to open this page and agree once.",
                        "Сейчас больше никого нет. Другу надо один раз открыть эту вкладку и согласиться.",
                    ),
                    14.,
                    p.soft,
                );
            }
            for x in others {
                ui.push_id(&x.id, |ui| {
                    ui.horizontal(|ui| {
                        if button(ui, tr(l, "Call", "Позвать"), p, true).clicked() {
                            self.party.ask(Op::Call { id: x.id.clone() });
                            self.say("Called.", "Приглашение отправлено.");
                        }
                        if let Some(urn) = &x.urn {
                            if button(ui, &x.name, p, false).clicked() {
                                self.visit_urn(urn);
                            }
                        } else {
                            label(ui, &x.name, 16., p.text);
                        }
                        if x.busy {
                            label(
                                ui,
                                tr(l, "listens with somebody", "уже слушает с кем-то"),
                                13.,
                                p.soft,
                            );
                        }
                    });
                });
            }
        });
    }
    /// Who calls. Shown on the page and above the player on every other page.
    fn calls(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        for c in self.together.clone().calls.iter() {
            panel(ui, p, |ui| {
                ui.push_id(&c.id, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        label(
                            ui,
                            format!(
                                "{} {}",
                                c.name,
                                tr(l, "calls you to listen together", "зовёт слушать вместе")
                            ),
                            16.,
                            p.text,
                        );
                        if button(ui, tr(l, "Join", "Подключиться"), p, true).clicked()
                        {
                            let code = c.code.clone();
                            self.party.ask(Op::Join { code });
                            self.jump(Page::Together);
                        }
                        if button(ui, tr(l, "Not now", "Не сейчас"), p, false).clicked() {
                            self.party.ask(Op::Decline { id: c.id.clone() });
                        }
                    });
                });
            });
        }
    }
    pub(super) fn call_above(&mut self, ui: &mut egui::Ui, plan: &desk::Plan, p: Palette) {
        if self.together.calls.is_empty() || self.page == Page::Together || !self.toast.0.is_empty()
        {
            return;
        }
        let size = vec2(plan.content.width().min(600.), 76.);
        let r = Rect::from_center_size(
            pos2(
                plan.content.center().x,
                plan.player.top() - 14. - size.y * 0.5,
            ),
            size,
        );
        ui.interact(r, ui.id().with("call"), Sense::click());
        surface(ui.painter(), r, p, Surface::Slab);
        zone(ui, r, "call", |ui| self.calls(ui, p));
    }
    fn common_queue(&mut self, ui: &mut egui::Ui, p: Palette, items: &[Item]) {
        let l = self.state.lang;
        pages::part(ui, p, tr(l, "Common queue", "Общая очередь"));
        if items.is_empty() {
            pages::empty(
                ui,
                p,
                tr(l, "Nothing is next.", "Дальше пока ничего нет."),
                tr(
                    l,
                    "Press any track and all of you hear it. + puts it here. A playlist is added whole from its page.",
                    "Нажми на любой трек, и он заиграет у всех. Плюс добавит его сюда. Плейлист добавляется целиком со своей страницы.",
                ),
            );
        }
        for (i, item) in items.iter().enumerate() {
            let (r, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), track_rows::ROW), Sense::hover());
            if !ui.is_rect_visible(r) {
                continue;
            }
            let (track, title, about) = match &item.track {
                Some(s) => (s.track(), s.title.clone(), s.artist.clone()),
                None => (
                    None,
                    item.title.clone(),
                    format!(
                        "{}: {}",
                        tr(l, "Playlist, tracks left", "Плейлист, осталось треков"),
                        item.left
                    ),
                ),
            };
            let resp = interact(ui, r, ("common", item.key), &format!("{title}. {about}"));
            let feedback = motion::alive(&resp, true, None);
            row_face(ui.painter(), r, p, feedback.light, false);
            if resp.has_focus() {
                focus_ring(ui.painter(), r.shrink(2.), p);
            }
            if feedback.clicked {
                self.party.ask(Op::Jump { key: item.key });
            }
            let art = Rect::from_min_size(r.min + vec2(8., 6.), Vec2::splat(42.));
            if item.track.is_none() {
                // Sheets behind the cover: this is more than one track.
                for k in [2., 1.] {
                    let back = art.translate(vec2(k * 3., -k * 2.)).shrink(k);
                    ui.painter().rect_filled(back, 9, alpha(p.rim, 110));
                }
            }
            let face = track.unwrap_or_else(|| Track {
                id: format!("list:{}", item.key),
                title: title.clone(),
                artist: String::new(),
                seconds: None,
                cover_url: item
                    .cover
                    .as_deref()
                    .and_then(ghoulcloud::catalog::official_artwork_url)
                    .map(|u| u.to_string()),
                source: Source::Demo,
                facts: Default::default(),
            });
            zone(ui, art, ("common-art", item.key), |ui| {
                self.track_art(ui, art.size(), p, i, &face)
            });
            let text = Rect::from_min_max(
                pos2(art.right() + 14., r.top() + 6.),
                pos2(r.right() - 126., r.top() + 29.),
            );
            let left = Align2::LEFT_CENTER;
            fit(ui.painter(), text, &title, 15.5, 600, p.text, left);
            let below = text.translate(vec2(0., 20.));
            fit(ui.painter(), below, &about, 13., 500, p.soft, left);
            let actions = Rect::from_min_max(pos2(r.right() - 120., r.top() + 11.), r.max);
            zone(ui, actions, ("common-actions", item.key), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.;
                    let key = item.key;
                    let at = i + 1000; // apart from the buttons of the own queue
                    if queue_action(ui, p, at, "up", i > 0, tr(l, "Move up", "Выше")) {
                        self.party.ask(Op::Move { key, to: i - 1 });
                    }
                    let last = i + 1 >= items.len();
                    if queue_action(ui, p, at, "down", !last, tr(l, "Move down", "Ниже")) {
                        self.party.ask(Op::Move { key, to: i + 1 });
                    }
                    let name = tr(l, "Remove from the queue", "Убрать из очереди");
                    if queue_action(ui, p, at, "remove", true, name) {
                        self.party.ask(Op::Remove { key });
                    }
                });
            });
        }
    }
}
