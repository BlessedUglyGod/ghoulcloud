//! Account and Settings: everything that is needed rarely.
use super::*;
fn line(ui: &mut egui::Ui, p: Palette, name: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal_wrapped(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(118., 35.), Sense::hover());
        fit(
            ui.painter(),
            r,
            name,
            14.5,
            500,
            p.soft,
            egui::Align2::LEFT_CENTER,
        );
        add(ui);
    });
}
impl App {
    pub(super) fn account_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        panel(ui, p, |ui| {
            if self.account_data.is_some() {
                self.account_in(ui, p);
            } else if self.account.is_some() {
                self.account_waiting(ui, p);
            } else {
                self.account_out(ui, p);
            }
        });
    }
    pub(super) fn trouble(&self, ui: &mut egui::Ui, p: Palette) {
        if !self.account_trouble.is_empty() {
            label(ui, self.account_trouble.as_str(), 15., p.accent);
            if let Some(note) = api::refused() {
                let name = tr(
                    self.state.lang,
                    "Copy the details",
                    "Скопировать подробности",
                );
                if button(ui, name, p, false).clicked() {
                    ui.ctx().copy_text(format!("NullCloud {VERSION}\n{note}"));
                }
            }
        }
    }
    fn privacy_link(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        let Some(page) = self.server.as_ref().and_then(|s| s.page("/privacy")) else {
            return;
        };
        if button(ui, tr(l, "Privacy", "Приватность"), p, false).clicked()
            && api::open_page(&page).is_err()
        {
            self.say("Could not open the browser.", "Не удалось открыть браузер.");
        }
    }
    /// Nobody is signed in.
    fn account_out(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        label(ui, tr(l, "Your SoundCloud", "Твой SoundCloud"), 27., p.text);
        if let Some(cancel) = self.login_cancel.clone() {
            label(
                ui,
                tr(
                    l,
                    "The SoundCloud page is open in your browser. Sign in there and allow access, then come back.",
                    "В браузере открылась страница SoundCloud. Войди там, разреши доступ и вернись сюда.",
                ),
                15.,
                p.soft,
            );
            ui.horizontal_wrapped(|ui| {
                ui.spinner();
                if let Some(page) = self.login_page.clone() {
                    if button(
                        ui,
                        tr(l, "Open the page again", "Открыть ещё раз"),
                        p,
                        false,
                    )
                    .clicked()
                    {
                        let _ = api::open_page(&page);
                    }
                    if button(ui, tr(l, "Copy the link", "Скопировать ссылку"), p, false).clicked()
                    {
                        ui.ctx().copy_text(page);
                        self.say(
                            "Copied. Open the link in a browser on this PC.",
                            "Скопировано. Открой ссылку в браузере на этом ПК.",
                        );
                    }
                }
                if button(ui, tr(l, "Cancel sign-in", "Отменить вход"), p, false).clicked()
                {
                    cancel.store(true, Ordering::Release);
                }
            });
            return;
        }
        if self.server.is_none() && self.token.is_none() {
            if self.busy.app {
                ui.spinner();
                return;
            }
            label(
                ui,
                tr(
                    l,
                    "This copy of NullCloud has no sign-in server yet. Music from this PC works without it.",
                    "К этой копии NullCloud ещё не подключён сервер входа. Музыка с этого ПК работает и без него.",
                ),
                15.,
                p.soft,
            );
            return;
        }
        label(
            ui,
            tr(
                l,
                "You sign in on SoundCloud's own page, so this app never sees your password. It reads your profile, likes and playlists, and changes only what you press yourself: a like, a repost, a follow, a comment.",
                "Вход идёт на странице самого SoundCloud, пароль приложение не видит. Оно читает профиль, лайки и плейлисты, а меняет только то, что ты нажмёшь сам: лайк, репост, подписку, комментарий.",
            ),
            15.,
            p.soft,
        );
        self.trouble(ui, p);
        if self.server.is_some() && !self.state.member {
            let w = ui.available_width().min(420.);
            let resp = field(
                ui,
                "invite",
                &mut self.invite,
                tr(
                    l,
                    "Invitation code, only the first time",
                    "Код приглашения, только в первый раз",
                ),
                p,
                w,
                false,
            );
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.login_account();
            }
        }
        ui.add_space(2.);
        ui.horizontal_wrapped(|ui| {
            if self.busy.account {
                ui.spinner();
                return;
            }
            let name = tr(l, "Sign in with SoundCloud", "Войти в SoundCloud");
            if button(ui, name, p, true).clicked() {
                self.login_account();
            }
            self.privacy_link(ui, p);
        });
        if self.server.is_some() && self.state.member {
            // Signed in before, perhaps with another account or on a server that forgot them.
            ui.collapsing(
                tr(
                    l,
                    "I have an invitation code",
                    "У меня есть код приглашения",
                ),
                |ui| {
                    let w = ui.available_width().min(420.);
                    field(
                        ui,
                        "invite",
                        &mut self.invite,
                        tr(l, "Invitation code", "Код приглашения"),
                        p,
                        w,
                        false,
                    );
                },
            );
        }
    }
    /// There is a sign-in, but the likes have not come yet: loading, or no connection.
    fn account_waiting(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        label(ui, tr(l, "Your SoundCloud", "Твой SoundCloud"), 27., p.text);
        if self.busy.account {
            ui.spinner();
            return;
        }
        self.trouble(ui, p);
        label(
            ui,
            tr(
                l,
                "You are still signed in. Try again when the connection is back.",
                "Вход сохранён. Повтори, когда связь появится.",
            ),
            15.,
            p.soft,
        );
        ui.horizontal_wrapped(|ui| {
            if button(ui, tr(l, "Try again", "Повторить"), p, true).clicked() {
                self.refresh_account();
            }
            if button(ui, tr(l, "Sign out", "Выйти"), p, false).clicked() {
                self.disconnect_account();
            }
        });
    }
    fn account_in(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        let Some((name, likes, more, lists)) = self.account_data.as_ref().map(|d| {
            (
                d.username.clone(),
                d.likes.len(),
                d.next_likes.is_some(),
                d.playlists.len(),
            )
        }) else {
            return;
        };
        label(ui, name, 27., p.text);
        label(
            ui,
            format!(
                "{}: {likes}{}   ·   {}: {lists}",
                tr(l, "Likes loaded", "Загружено лайков"),
                if more { "+" } else { "" },
                tr(l, "Playlists", "Плейлистов")
            ),
            15.,
            p.soft,
        );
        self.trouble(ui, p);
        ui.add_space(4.);
        if let Some(other) = self.leaving {
            let saved = self.state.saved_by_viewer();
            let mut text = if other {
                tr(
                    l,
                    "Sign out and sign in with another account?",
                    "Выйти и войти другим аккаунтом?",
                )
            } else {
                tr(l, "Sign out?", "Выйти из аккаунта?")
            }
            .to_owned();
            if saved > 0 {
                text += &format!(
                    " {}: {saved}.",
                    tr(
                        l,
                        "SoundCloud tracks you saved in this app will be removed from it",
                        "Из приложения уберутся сохранённые тобой треки SoundCloud"
                    )
                );
            }
            if other {
                text += tr(
                    l,
                    " Your browser may remember the old account: sign out on soundcloud.com first.",
                    " Браузер может помнить старый аккаунт: сначала выйди из него на soundcloud.com.",
                );
            }
            label(ui, text, 15., p.text);
            ui.horizontal_wrapped(|ui| {
                let yes = if other {
                    tr(l, "Switch account", "Сменить аккаунт")
                } else {
                    tr(l, "Sign out", "Выйти")
                };
                if button(ui, yes, p, true).clicked() {
                    self.switch = other;
                    self.disconnect_account();
                }
                if button(ui, tr(l, "Stay", "Остаться"), p, false).clicked() {
                    self.leaving = None;
                }
                if other
                    && button(
                        ui,
                        tr(l, "Open soundcloud.com", "Открыть soundcloud.com"),
                        p,
                        false,
                    )
                    .clicked()
                {
                    let _ = api::open_page("https://soundcloud.com/");
                }
            });
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if let Some(me) = self.account_data.as_ref().and_then(|d| d.me.clone()) {
                if button(ui, tr(l, "My profile", "Мой профиль"), p, true).clicked() {
                    self.visit(&me);
                }
            }
            if button(ui, tr(l, "Open favorites", "Открыть избранное"), p, false).clicked()
            {
                self.jump(Page::Likes);
            }
            if self.busy.account {
                ui.spinner();
                return;
            }
            if button(ui, tr(l, "Refresh", "Обновить"), p, false).clicked() {
                self.refresh_account();
            }
            if self.owner() && button(ui, tr(l, "Invitations", "Приглашения"), p, false).clicked()
            {
                self.open_invites();
            }
            if button(ui, tr(l, "Switch account", "Сменить аккаунт"), p, false).clicked()
            {
                self.leaving = Some(true);
            }
            if button(ui, tr(l, "Sign out", "Выйти"), p, false).clicked() {
                self.leaving = Some(false);
            }
            self.privacy_link(ui, p);
        });
        ui.add_space(4.);
        label(
            ui,
            tr(
                l,
                "Likes and playlists are kept only while the app is open. Windows encrypts the sign-in for this user. SoundCloud tracks play here from SoundCloud and are never saved. Tracks it does not give in full are not shown. On SoundCloud the app changes only what you press yourself: likes, reposts, follows and comments.",
                "Лайки и плейлисты хранятся, только пока приложение открыто. Вход шифрует Windows для этого пользователя. Треки SoundCloud играют здесь прямо с SoundCloud и не сохраняются. Те, что он не даёт целиком, не показаны. На SoundCloud приложение меняет только то, что ты нажмёшь сам: лайки, репосты, подписки и комментарии.",
            ),
            13.5,
            p.soft,
        );
    }
    pub(super) fn settings_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        panel(ui, p, |ui| {
            label(ui, tr(l, "Appearance", "Вид"), 20., p.text);
            self.name_lines(ui, p);
            line(ui, p, tr(l, "Glass", "Стекло"), |ui| {
                let cover = self.state.adapt.on;
                let own = self.state.paint.on && !cover;
                let black = self.state.black();
                let mut chosen = None;
                let name = tr(l, "From the cover", "По обложке");
                if button(ui, name, p, cover).clicked() {
                    chosen = Some((true, false, None));
                }
                if button(ui, tr(l, "My own", "Свой цвет"), p, own).clicked() {
                    chosen = Some((false, true, None));
                }
                if button(ui, tr(l, "Black", "Чёрное"), p, black && !own && !cover).clicked()
                {
                    chosen = Some((false, false, None));
                    self.state.black = Some(true);
                }
                for (t, n) in [
                    (Theme::Blue, tr(l, "Blue", "Синее")),
                    (Theme::Pink, tr(l, "Pink", "Розовое")),
                    (Theme::Amber, tr(l, "Amber", "Янтарь")),
                ] {
                    let on = self.state.theme == t && !black && !own && !cover;
                    if button(ui, n, p, on).clicked() {
                        chosen = Some((false, false, Some(t)));
                    }
                }
                if let Some((cover, own, theme)) = chosen {
                    self.state.adapt.on = cover;
                    self.state.paint.on = own;
                    if let Some(t) = theme {
                        self.state.theme = t;
                        self.state.black = Some(false);
                    }
                    self.save();
                }
            });
            line(ui, p, tr(l, "Material", "Материал"), |ui| {
                use ghoulcloud::Matter;
                for (m, n) in [
                    (Matter::Water, tr(l, "Water", "Вода")),
                    (Matter::Glass, tr(l, "Glass", "Стекло")),
                    (Matter::Diamond, tr(l, "Diamond", "Алмаз")),
                ] {
                    if button(ui, n, p, self.state.matter == m).clicked() {
                        self.state.matter = m;
                        self.save();
                    }
                }
            });
            self.cover_lines(ui, p);
            self.paint_lines(ui, p);
            self.mark_lines(ui, p, false);
            self.mark_lines(ui, p, true);
            line(ui, p, tr(l, "Language", "Язык"), |ui| {
                for (t, n) in [
                    (Language::English, "English"),
                    (Language::Russian, "Русский"),
                ] {
                    if button(ui, n, p, self.state.lang == t).clicked() {
                        self.state.lang = t;
                        self.save();
                        self.discord.set(self.told.clone(), t == Language::Russian);
                    }
                }
            });
            line(ui, p, tr(l, "Menu", "Меню"), |ui| {
                if button(ui, tr(l, "Edit menu", "Изменить меню"), p, self.menu_edit).clicked()
                {
                    self.menu_edit = !self.menu_edit;
                }
                if switch(
                    ui,
                    "reduced-motion",
                    tr(l, "Reduce motion", "Меньше анимации"),
                    self.state.reduced_motion,
                    p,
                ) {
                    self.state.reduced_motion = !self.state.reduced_motion;
                    self.save();
                }
            });
        });
        self.discord_card(ui, p);
        self.version_card(ui, p);
        panel(ui, p, |ui| {
            label(ui, tr(l, "Keys", "Клавиши"), 20., p.text);
            for (k, what) in [
                ("Space", tr(l, "Play and pause", "Играть и пауза")),
                (
                    "Ctrl ← →",
                    tr(l, "Previous and next track", "Предыдущий и следующий трек"),
                ),
                ("Ctrl K", tr(l, "Search", "Поиск")),
                ("Ctrl O", tr(l, "Add files", "Добавить файлы")),
                ("Q", tr(l, "Queue", "Очередь")),
                (
                    "⏯  ⏮  ⏭",
                    tr(
                        l,
                        "Media keys and headset. Pause twice: next track",
                        "Клавиши музыки и наушники. Пауза дважды: следующий трек",
                    ),
                ),
                (
                    "1–8",
                    tr(l, "Menu entries, top to bottom", "Пункты меню сверху вниз"),
                ),
            ] {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(82., 25.), Sense::hover());
                    key(ui.painter(), r, p, k, false);
                    label(ui, what, 14., p.text);
                });
            }
        });
        self.catalog_card(ui, p);
    }
    /// The app has no name of its own. The listener writes the first word, "Cloud" is always there.
    fn name_lines(&mut self, ui: &mut egui::Ui, p: Palette) {
        use ghoulcloud::presence::{borrowed, named, WORD_MOST};
        let l = self.state.lang;
        line(ui, p, tr(l, "Name", "Название"), |ui| {
            let now = &self.state.discord.word;
            let mut word = self.word.clone().unwrap_or_else(|| now.clone());
            let f = field(ui, "app-name", &mut word, "Null", p, 190., false);
            if f.changed() {
                self.word = Some(word.chars().take(WORD_MOST).collect());
            }
            label(ui, "Cloud", 18., p.text);
            // Friends see it when it is finished, not letter by letter.
            let ready = button(ui, tr(l, "Save", "Сохранить"), p, false).clicked();
            if let Some(word) = self.word.clone().filter(|_| ready || f.lost_focus()) {
                if !borrowed(&named(&word)) {
                    self.state.discord.word = word.trim().to_owned();
                    self.state.name_asked = true;
                    self.word = None;
                    self.save();
                }
            }
        });
        let own = self.word.as_deref();
        if own.is_some_and(|w| borrowed(&named(w))) {
            let text = tr(
                l,
                "This name belongs to SoundCloud, take another one.",
                "Это название принадлежит SoundCloud, возьми другое.",
            );
            label(ui, text, 14., p.accent);
        } else {
            let text = tr(
                l,
                "The app comes without a name: Null stands for nothing chosen yet. Name, icon, prints, colors and menu are yours. Friends see the name on Discord.",
                "У приложения изначально нет имени: Null значит, что ничего не выбрано. Название, иконка, следы, цвета и меню твои. Название друзья видят в Discord.",
            );
            label(ui, text, 14., p.soft);
        }
    }
    /// What a press leaves behind, or the picture of the program (`icon`).
    fn mark_lines(&mut self, ui: &mut egui::Ui, p: Palette, icon: bool) {
        use ghoulcloud::mark::{Hand, Kind, Mark};
        let l = self.state.lang;
        let now = if icon {
            &self.state.icon
        } else {
            &self.state.mark
        };
        let mut next = now.clone();
        let name = if icon {
            tr(l, "App icon", "Иконка")
        } else {
            tr(l, "Print", "След")
        };
        line(ui, p, name, |ui| {
            for (k, n) in [
                (Kind::Paw, tr(l, "Paw", "Лапа")),
                (Kind::Cloud, tr(l, "Cloud", "Облако")),
                (Kind::Letters, tr(l, "Letters", "Буквы")),
                (Kind::Picture, tr(l, "My picture", "Своя картинка")),
            ] {
                if button(ui, n, p, next.kind == k).clicked() {
                    // The first time there is nothing to show yet, later a second press changes it.
                    if k == Kind::Picture && (next.picture == 0 || next.kind == k) {
                        self.pick_mark(icon);
                    } else {
                        next.kind = k;
                    }
                }
            }
            let (r, _) = ui.allocate_exact_size(egui::vec2(64., 52.), Sense::hover());
            if !icon {
                ui.painter().add(motion::print(r.center(), 44., 0., 1., p));
            } else if let Some(view) = &self.icon_view {
                let whole = Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.));
                let place = Rect::from_center_size(r.center(), Vec2::splat(46.));
                ui.painter().image(view.id(), place, whole, C::WHITE);
            }
            if icon {
                let name = tr(l, "Shortcut on the desktop", "Ярлык на рабочий стол");
                if button(ui, name, p, false).clicked() {
                    self.make_shortcut();
                }
            }
        });
        if next.kind == Kind::Letters {
            line(ui, p, tr(l, "Characters", "Знаки"), |ui| {
                let hint = tr(l, "Up to three", "До трёх знаков");
                let id = if icon { "icon-letters" } else { "mark-letters" };
                field(ui, id, &mut next.letters, hint, p, 150., false);
                if next.letters.chars().count() > Mark::MOST {
                    next.letters = next.shown();
                }
                let name = tr(l, "Only the edge", "Только контур");
                let hollow = if icon { "icon-hollow" } else { "mark-hollow" };
                if switch(ui, hollow, name, next.hollow, p) {
                    next.hollow = !next.hollow;
                }
            });
            line(ui, p, tr(l, "Style", "Стиль"), |ui| {
                for (h, n) in [
                    (Hand::Round, tr(l, "Round", "Круглый")),
                    (Hand::Poster, tr(l, "Poster", "Плакат")),
                    (Hand::Pen, tr(l, "Handwriting", "От руки")),
                    (Hand::Book, tr(l, "Book", "Книжный")),
                    (Hand::Comic, tr(l, "Comic", "Комикс")),
                ] {
                    if button(ui, n, p, next.hand == h).clicked() {
                        next.hand = h;
                    }
                }
            });
        }
        let now = if icon {
            &mut self.state.icon
        } else {
            &mut self.state.mark
        };
        if next != *now {
            *now = next;
            self.save();
        }
    }
    /// What follows the cover of the track, and where.
    fn cover_lines(&mut self, ui: &mut egui::Ui, p: Palette) {
        if !self.state.adapt.on {
            return;
        }
        let l = self.state.lang;
        let mut a = self.state.adapt;
        let text = tr(
            l,
            "Colors come from the cover of the track that plays. What you switch off here takes your own color, its line appears below.",
            "Цвета берутся с обложки трека, который играет. Что выключишь здесь, возьмёт твой цвет, его строка появится ниже.",
        );
        label(ui, text, 14., p.soft);
        line(ui, p, tr(l, "Follows", "Подстраивать"), |ui| {
            for (id, on, n) in [
                ("cover-accent", &mut a.accent, tr(l, "Buttons", "Кнопки")),
                ("cover-ground", &mut a.ground, tr(l, "Background", "Фон")),
                ("cover-panel", &mut a.panel, tr(l, "Panels", "Панели")),
                ("cover-words", &mut a.words, tr(l, "Text", "Текст")),
                (
                    "cover-faint",
                    &mut a.faint,
                    tr(l, "Small text", "Мелкий текст"),
                ),
                ("cover-paws", &mut a.paws, tr(l, "Prints", "Следы")),
            ] {
                if switch(ui, id, n, *on, p) {
                    *on = !*on;
                }
            }
        });
        line(ui, p, tr(l, "Where", "Где"), |ui| {
            for (id, on, n) in [
                (
                    "cover-left",
                    &mut a.left,
                    tr(l, "Left panels", "Панели слева"),
                ),
                ("cover-middle", &mut a.middle, tr(l, "Middle", "Центр")),
                (
                    "cover-right",
                    &mut a.right,
                    tr(l, "Now playing", "Трек справа"),
                ),
                (
                    "cover-player",
                    &mut a.player,
                    tr(l, "Player", "Плеер снизу"),
                ),
            ] {
                if switch(ui, id, n, *on, p) {
                    *on = !*on;
                }
            }
        });
        line(ui, p, tr(l, "Second color", "Второй цвет"), |ui| {
            let n = tr(l, "Gradient on buttons", "Градиент на кнопках");
            if switch(ui, "cover-gradient", n, a.gradient, p) {
                a.gradient = !a.gradient;
            }
        });
        if a != self.state.adapt {
            self.state.adapt = a;
            self.save();
        }
    }
    /// One color or two, still or flowing. Everything on the page follows at once.
    fn paint_lines(&mut self, ui: &mut egui::Ui, p: Palette) {
        use ghoulcloud::paint::Motion;
        let adapt = self.state.adapt;
        if !self.state.paint.on && !adapt.on {
            return;
        }
        let l = self.state.lang;
        let mut next = self.state.paint;
        let rainbow = next.motion == Motion::Rainbow;
        if !rainbow && !(adapt.on && adapt.accent) {
            line(ui, p, tr(l, "Accent", "Акцент"), |ui| {
                ui.spacing_mut().interact_size = egui::vec2(54., 35.);
                egui::color_picker::color_edit_button_srgb(ui, &mut next.a);
                if next.two {
                    egui::color_picker::color_edit_button_srgb(ui, &mut next.b);
                }
                if switch(ui, "paint-two", tr(l, "Gradient", "Градиент"), next.two, p) {
                    next.two = !next.two;
                }
            });
        }
        if !adapt.on || !adapt.accent {
            line(ui, p, tr(l, "Flow", "Переливание"), |ui| {
                for (m, n) in [
                    (Motion::Still, tr(l, "Off", "Нет")),
                    (Motion::Shimmer, tr(l, "My colors", "Свои цвета")),
                    (Motion::Rainbow, "RGB"),
                ] {
                    if button(ui, n, p, next.motion == m).clicked() {
                        next.motion = m;
                    }
                }
                if next.motion != Motion::Still {
                    ui.add_space(8.);
                    label(ui, tr(l, "Speed", "Скорость"), 14., p.soft);
                    for n in 1..=5u8 {
                        if button(ui, n.to_string(), p, next.speed == n).clicked() {
                            next.speed = n;
                        }
                    }
                }
            });
        }
        // Every other color follows from these, until it is set by hand.
        let shown = next.glass(ui.input(|i| i.time), self.state.reduced_motion);
        for (own, i, n, follows) in [
            (
                &mut next.ground,
                0,
                tr(l, "Background", "Фон"),
                adapt.ground,
            ),
            (&mut next.panel, 2, tr(l, "Panels", "Панели"), adapt.panel),
            (&mut next.words, 5, tr(l, "Text", "Текст"), adapt.words),
            (
                &mut next.faint,
                6,
                tr(l, "Small text", "Мелкий текст"),
                adapt.faint,
            ),
            (&mut next.paws, 11, tr(l, "Prints", "Следы"), adapt.paws),
        ] {
            // The cover decides about this one.
            if adapt.on && follows {
                continue;
            }
            line(ui, p, n, |ui| {
                ui.spacing_mut().interact_size = egui::vec2(54., 35.);
                let mut c = own.unwrap_or(shown[i]);
                if egui::color_picker::color_edit_button_srgb(ui, &mut c).changed() {
                    *own = Some(c);
                }
                if own.is_none() {
                    let text = tr(l, "Matches by itself", "Подбирается сам");
                    label(ui, text, 14., p.soft);
                } else if button(ui, tr(l, "Automatic", "Сам подбери"), p, false).clicked()
                {
                    *own = None;
                }
            });
        }
        if next != self.state.paint {
            self.state.paint = next;
            self.dirty = true;
        }
        // Dragging in the color field changes it many times a second: write once, afterwards.
        if self.dirty && !ui.input(|i| i.pointer.any_down()) {
            self.save();
        }
    }
    fn version_card(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        panel(ui, p, |ui| {
            let name = self.state.discord.name();
            label(ui, format!("{name} {VERSION}"), 20., p.text);
            if name != ghoulcloud::presence::NAME {
                let text = tr(l, "Made from NullCloud.", "Сделано из NullCloud.");
                label(ui, text, 14., p.soft);
            }
            if !UPDATES {
                return;
            }
            ui.horizontal_wrapped(|ui| {
                let auto = !self.state.updates_off;
                let name = tr(l, "Update automatically", "Обновлять автоматически");
                if switch(ui, "updates", name, auto, p) {
                    self.auto_updates(!auto);
                }
                if matches!(self.update, Some(Ok(Some(_)))) {
                    let name = tr(l, "Restart now", "Перезапустить сейчас");
                    if button(ui, name, p, true).clicked() {
                        self.restart_updated();
                    }
                } else if self.busy.update {
                    ui.spinner();
                } else if button(ui, tr(l, "Check now", "Проверить"), p, false).clicked() {
                    self.check_update();
                }
                if button(ui, tr(l, "What is new", "Что нового"), p, false).clicked() {
                    let _ = api::open_page("https://github.com/BlessedUglyGod/ghoulcloud/releases");
                }
            });
            let text = match &self.update {
                None => return,
                Some(Ok(None)) => {
                    tr(l, "This is the newest version.", "Это последняя версия.").into()
                }
                Some(Ok(Some(v))) => ready_next(l, v),
                Some(Err(e)) => words(l, e),
            };
            label(ui, text, 14., p.soft);
        });
    }
    fn discord_card(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        let mut next = self.state.discord.clone();
        panel(ui, p, |ui| {
            label(ui, "Discord", 20., p.text);
            ui.horizontal_wrapped(|ui| {
                if switch(
                    ui,
                    "discord-on",
                    tr(l, "Show what I listen to", "Показывать, что я слушаю"),
                    next.enabled,
                    p,
                ) {
                    next.enabled = !next.enabled;
                }
                if next.enabled
                    && switch(
                        ui,
                        "discord-track",
                        tr(l, "With title and artist", "С названием и артистом"),
                        next.share_track,
                        p,
                    )
                {
                    next.share_track = !next.share_track;
                }
            });
            let state = match self.discord.link() {
                Link::Off => tr(
                    l,
                    "Off. Discord gets nothing from this app.",
                    "Выключено. Discord ничего не получает от приложения.",
                )
                .into(),
                Link::Ready => tr(
                    l,
                    "Ready. The card appears while a track plays.",
                    "Готово. Карточка появится, пока играет трек.",
                )
                .into(),
                Link::Shown => {
                    tr(l, "Discord accepted the card.", "Discord принял карточку.").into()
                }
                Link::Closed => tr(
                    l,
                    "Discord is not running. The app will try again by itself.",
                    "Discord не запущен. Приложение само попробует ещё раз.",
                )
                .into(),
                Link::Refused(why) => {
                    format!("{}: {why}", tr(l, "Discord refused", "Discord отказал"))
                }
            };
            label(ui, state, 14., p.soft);
            if !next.enabled {
                return;
            }
            label(
                ui,
                tr(
                    l,
                    "On the card the title opens the track on SoundCloud, the cover opens the app on GitHub, and the button leads to the NullCloud page. Discord shows it to other people only, not to you. While you listen together the card invites instead. The name on the card is the one from Appearance above.",
                    "На карточке название открывает трек на SoundCloud, обложка ведёт на GitHub, а кнопка на страницу NullCloud. Discord показывает её только другим людям, себе ты её не увидишь. Пока открыт общий сеанс, вместо кнопки приглашение. Название на карточке берётся из «Вида» выше.",
                ),
                14.,
                p.soft,
            );
        });
        if next != self.state.discord {
            next.asked = true;
            self.state.discord = next;
            self.save();
        }
    }
    /// Only for whoever registered the application. With a sign-in server nobody needs a key.
    fn catalog_card(&mut self, ui: &mut egui::Ui, p: Palette) {
        if self.server.is_some() {
            return;
        }
        let l = self.state.lang;
        panel(ui, p, |ui| {
            ui.collapsing(
                tr(l, "For the owner of the app", "Для владельца приложения"),
                |ui| {
                    if self.busy.app {
                        ui.spinner();
                        return;
                    }
                    if self.token.is_some() {
                        label(
                            ui,
                            tr(
                                l,
                                "The SoundCloud key is connected.",
                                "Ключ SoundCloud подключён.",
                            ),
                            14.,
                            p.soft,
                        );
                        return;
                    }
                    if api::saved_key_path().is_some_and(|v| v.is_file())
                        && button(
                            ui,
                            tr(l, "Connect the saved key", "Подключить сохранённый ключ"),
                            p,
                            true,
                        )
                        .clicked()
                    {
                        self.connect_saved();
                    }
                    label(
                        ui,
                        tr(
                            l,
                            "Friends do not need this. The keys of your own registered SoundCloud application work only on this PC, encrypted by Windows.",
                            "Друзьям это не нужно. Ключи твоего зарегистрированного приложения SoundCloud работают только на этом ПК, их шифрует Windows.",
                        ),
                        14.,
                        p.soft,
                    );
                    let w = ui.available_width().min(470.);
                    field(ui, "client-id", &mut self.client_id, "Client ID", p, w, false);
                    field(
                        ui,
                        "client-secret",
                        &mut self.client_secret,
                        "Client secret",
                        p,
                        w,
                        true,
                    );
                    if button(ui, tr(l, "Connect", "Подключить"), p, true).clicked() {
                        self.connect();
                    }
                },
            );
        });
    }
}
