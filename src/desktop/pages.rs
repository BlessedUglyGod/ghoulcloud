//! What the middle of the window shows for each menu entry.
use super::*;
use egui::{pos2, vec2, Align2};
/// Page name, with the page's own small buttons at the right end of the same line.
pub(super) fn head(ui: &mut egui::Ui, p: Palette, title: &str, right: impl FnOnce(&mut egui::Ui)) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::hover());
    let taken = zone(ui, r, ("head", title), |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            right(ui);
            ui.min_rect().width()
        })
        .inner
    });
    let text = Rect::from_min_max(
        r.min + vec2(4., 0.),
        pos2(r.right() - taken - 10., r.bottom()),
    );
    fit(
        ui.painter(),
        text,
        title,
        27.,
        700,
        p.text,
        Align2::LEFT_CENTER,
    );
}
pub(super) fn part(ui: &mut egui::Ui, p: Palette, title: &str) {
    ui.add_space(6.);
    ui.horizontal(|ui| {
        ui.add_space(4.);
        label(ui, title, 18., p.text);
    });
}
/// An empty list says what to do and offers exactly that.
pub(super) fn empty(ui: &mut egui::Ui, p: Palette, title: &str, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(4.);
        ui.vertical(|ui| {
            label(ui, title, 18., p.text);
            if !text.is_empty() {
                label(ui, text, 14.5, p.soft);
            }
        });
    });
}
impl App {
    pub(super) fn render_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        match self.page.clone() {
            Page::Home => self.home_page(ui, p),
            Page::Search => self.search_page(ui, p),
            Page::Library => self.library_page(ui, p),
            Page::Together => self.together_page(ui, p),
            Page::Likes => self.likes_page(ui, p),
            Page::Playlist(i) => self.playlist_page(ui, p, i),
            Page::CloudPlaylist(i) => self.cloud_playlist_page(ui, p, i),
            Page::CloudLibrary => self.account_page(ui, p),
            Page::Profile(urn) => self.profile_page(ui, p, &urn),
            Page::ProfileList(urn, i) => self.profile_list_page(ui, p, &urn, i),
            Page::Station(urn) => self.station_page(ui, p, &urn),
            Page::Feed => self.feed_page(ui, p),
            Page::Rhythm => self.rhythm_page(ui, p),
            Page::Map(id) => self.map_page(ui, p, &id),
            Page::Transfer => self.transfer_page(ui, p),
            Page::Talks => self.talks_page(ui, p),
            Page::Talk(id) => self.talk_page(ui, p, &id),
            Page::Track(id) => self.track_page(ui, p, &id),
            Page::List(urn) => self.list_page(ui, p, &urn),
            Page::Settings => self.settings_page(ui, p),
            Page::Invites => self.invites_page(ui, p),
            Page::Queue => self.queue_page(ui, p),
        }
    }
    fn add_files(&mut self, ui: &mut egui::Ui, p: Palette, main: bool) {
        let l = self.state.lang;
        let name = if self.importing {
            tr(l, "Adding…", "Добавляю…")
        } else {
            tr(l, "Add files", "Добавить файлы")
        };
        if button(ui, name, p, main)
            .on_hover_text(tr(
                l,
                "Ctrl+O, or drop files and folders on the window",
                "Ctrl+O или перетащи файлы и папки в окно",
            ))
            .clicked()
        {
            self.import();
        }
    }
    pub(super) fn sign_in(&mut self, ui: &mut egui::Ui, p: Palette, main: bool) {
        let l = self.state.lang;
        if self.account.is_some() || self.busy.account || self.busy.app {
            return;
        }
        if button(
            ui,
            tr(l, "Sign in with SoundCloud", "Войти в SoundCloud"),
            p,
            main,
        )
        .clicked()
        {
            // The first time there is something to read and maybe a code to enter.
            if self.state.member || self.server.is_none() && self.token.is_some() {
                self.login_account();
            } else {
                self.jump(Page::CloudLibrary);
            }
        }
    }
    fn home_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        let recent = &self.state.recent;
        let recent =
            recent.iter().any(|id| self.state.find(id).is_some()) || !self.social.heard.is_empty();
        let likes = self.favorites(0, "");
        if !recent && likes.is_empty() && self.state.tracks.is_empty() {
            self.welcome(ui, p);
            return;
        }
        head(ui, p, tr(l, "Home", "Главная"), |ui| {
            if self.busy.picks {
                ui.spinner();
            }
        });
        self.no_name_yet(ui, p);
        self.picks(ui, p);
        self.recently(ui, p);
        let first = self.view("home-likes", self.likes_key(), |_| {
            likes.iter().take(8).cloned().collect()
        });
        if !first.is_empty() {
            part(ui, p, tr(l, "Favorites", "Избранное"));
            self.rows(ui, p, &first);
            if likes.len() > first.len()
                && button(ui, tr(l, "All favorites", "Всё избранное"), p, false).clicked()
            {
                self.jump(Page::Likes);
            }
        } else if !recent {
            let all = self.library_view(0, "");
            part(ui, p, tr(l, "Your library", "Твоя фонотека"));
            self.rows(ui, p, &all);
        }
    }
    /// Said once: the app is what the listener makes of it, the name included.
    fn no_name_yet(&mut self, ui: &mut egui::Ui, p: Palette) {
        if self.state.name_asked || !self.state.discord.word.is_empty() {
            return;
        }
        let l = self.state.lang;
        let mut answer = None;
        panel(ui, p, |ui| {
            label(
                ui,
                tr(l, "This app has no name", "У приложения нет имени"),
                18.,
                p.text,
            );
            let text = tr(
                l,
                "Null means nobody chose one yet. Name it yourself, and pick the icon, the prints, the colors and the menu.",
                "Null значит, что его ещё не выбрали. Назови как хочешь, а ещё подбери иконку, следы, цвета и меню.",
            );
            label(ui, text, 14.5, p.soft);
            ui.horizontal(|ui| {
                if button(ui, tr(l, "Make it mine", "Сделать своим"), p, true).clicked()
                {
                    answer = Some(true);
                }
                if button(ui, tr(l, "Leave it as it is", "Оставить так"), p, false).clicked()
                {
                    answer = Some(false);
                }
            });
        });
        if let Some(go) = answer {
            self.state.name_asked = true;
            self.save();
            if go {
                self.jump(Page::Settings);
            }
        }
    }
    fn welcome(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        let w = ui.available_width() - 1.;
        let plan = desk::Plan::new(ui.ctx().screen_rect(), self.deck.track.is_some());
        let h = (plan.content.height() - 6.).clamp(240., 430.);
        let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        surface(ui.painter(), r, p, Surface::Card);
        let tape = Rect::from_min_max(
            pos2(r.right() - w * 0.42, r.top() + 24.),
            r.max - vec2(22., 24.),
        );
        cassette(&ui.painter().with_clip_rect(tape), tape, p);
        let words = Rect::from_min_max(
            r.min + vec2(28., (h * 0.5 - 100.).max(20.)),
            pos2(tape.left() - 16., r.bottom() - 14.),
        );
        zone(ui, words, "welcome", |ui| {
            // Room for the glow of the buttons at the left edge.
            ui.set_clip_rect(words.expand(16.).intersect(r));
            label(
                ui,
                tr(l, "Your music, one desk", "Вся твоя музыка здесь"),
                27.,
                p.text,
            );
            label(
                ui,
                tr(
                    l,
                    "Sign in to see your SoundCloud likes, or add music files from this PC.",
                    "Войди, чтобы увидеть лайки SoundCloud, или добавь музыку с этого ПК.",
                ),
                15.,
                p.soft,
            );
            ui.add_space(6.);
            self.sign_in(ui, p, true);
            self.add_files(ui, p, self.account.is_some());
        });
    }
    fn search_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        let q = self.query.trim().to_owned();
        let mine = self.view("found", (&q, self.likes_key()), |a| {
            if q.is_empty() {
                return vec![];
            }
            let mut rows = a.state.filtered(&q);
            let low = q.to_lowercase();
            if let Some(d) = &a.account_data {
                for t in &d.likes {
                    if (t.title.to_lowercase().contains(&low)
                        || t.artist.to_lowercase().contains(&low))
                        && !rows.iter().any(|r| r.id == t.id)
                    {
                        rows.push(t.clone());
                    }
                }
            }
            rows
        });
        head(ui, p, tr(l, "Search", "Поиск"), |ui| {
            if self.busy.search {
                ui.spinner();
            }
        });
        if q.is_empty() {
            empty(
                ui,
                p,
                tr(
                    l,
                    "Type a title or an artist above.",
                    "Введи название или артиста вверху.",
                ),
                "",
            );
            return;
        }
        if let Some(link) = ghoulcloud::catalog::link_in(&q).filter(|_| self.account.is_some()) {
            // A link was put in: it leads straight to its page.
            if self.query_at.is_none() && self.social.waiting == 0 {
                self.query.clear();
                self.follow_link(link);
            }
            empty(ui, p, tr(l, "Opening the link…", "Открываю ссылку…"), "");
            return;
        }
        if self.account_data.is_some() {
            self.search_tabs(ui, p);
            if self.social.looking != social::Looking::Tracks {
                self.found(ui, p, &q);
                return;
            }
        }
        if !mine.is_empty() {
            part(ui, p, tr(l, "In your collection", "В твоей коллекции"));
            self.rows(ui, p, &mine);
        }
        part(ui, p, tr(l, "On SoundCloud", "На SoundCloud"));
        if self.token.is_none() {
            if self.busy.app {
                ui.spinner();
            } else {
                empty(
                    ui,
                    p,
                    tr(
                        l,
                        "Sign in to search SoundCloud.",
                        "Войди, чтобы искать на SoundCloud.",
                    ),
                    "",
                );
                self.sign_in(ui, p, true);
            }
            return;
        }
        if self.remote.is_empty() {
            let waiting = self.busy.search || self.query_at.is_some();
            empty(
                ui,
                p,
                if waiting {
                    tr(l, "Searching…", "Ищу…")
                } else {
                    tr(l, "Nothing found.", "Ничего не найдено.")
                },
                "",
            );
            return;
        }
        let rows = self.remote.clone();
        self.rows(ui, p, &rows);
        if self.remote_next.is_some()
            && !self.busy.search
            && self.remote_query == q
            && button(ui, tr(l, "More results", "Ещё результаты"), p, false).clicked()
        {
            self.search_more();
        }
    }
    pub(super) fn library_view(&mut self, sort: usize, filter: &str) -> Arc<Vec<Track>> {
        let filter = filter.to_owned();
        self.view("library", (sort, &filter), |a| {
            let mut rows: Vec<Track> = a
                .state
                .filtered(&filter)
                .into_iter()
                .filter(|t| matches!(t.source, Source::Local(_)))
                .collect();
            match sort {
                1 => rows.sort_by_cached_key(|t| t.title.to_lowercase()),
                2 => rows.sort_by_cached_key(|t| (t.artist.to_lowercase(), t.title.to_lowercase())),
                _ => rows.reverse(),
            }
            rows
        })
    }
    fn library_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        head(ui, p, tr(l, "Library", "Фонотека"), |ui| {
            self.add_files(ui, p, false);
            let name = tr(l, "Move music here", "Перенести музыку");
            if button(ui, name, p, false)
                .on_hover_text(tr(
                    l,
                    "Likes and playlists from Spotify and other services",
                    "Лайки и плейлисты из Spotify и других площадок",
                ))
                .clicked()
            {
                self.back.push(self.page.clone());
                self.jump(Page::Transfer);
            }
        });
        let any = self
            .state
            .tracks
            .iter()
            .any(|t| matches!(t.source, Source::Local(_)));
        if !any {
            empty(
                ui,
                p,
                tr(l, "No music files yet.", "Здесь пока нет файлов."),
                tr(
                    l,
                    "Drop files or a whole folder on this window. They stay where they are on the disk.",
                    "Перетащи в окно файлы или целую папку. На диске они останутся на своём месте.",
                ),
            );
            return;
        }
        ui.horizontal(|ui| {
            ui.set_min_height(39.);
            let w = (ui.available_width() - 169.).max(90.);
            field(
                ui,
                "lib-filter",
                &mut self.library_filter,
                tr(l, "Filter", "Найти в фонотеке"),
                p,
                w,
                false,
            );
            let choices = [
                tr(l, "Newest first", "Сначала новые"),
                tr(l, "By title", "По названию"),
                tr(l, "By artist", "По артисту"),
            ];
            ui.spacing_mut().interact_size.y = 39.;
            ui.spacing_mut().button_padding.x = 14.;
            egui::ComboBox::from_id_salt("sort")
                .width(160.)
                .selected_text(R::new(choices[self.library_sort.min(2)]).font(font(14., 500)))
                .show_ui(ui, |ui| {
                    for (i, v) in choices.into_iter().enumerate() {
                        ui.selectable_value(&mut self.library_sort, i, v);
                    }
                });
        });
        let filter = self.library_filter.clone();
        let rows = self.library_view(self.library_sort, &filter);
        if rows.is_empty() {
            empty(ui, p, tr(l, "Nothing matches.", "Ничего не подходит."), "");
        }
        self.rows(ui, p, &rows);
    }
    fn likes_key(&self) -> (usize, bool) {
        (
            self.account_data.as_ref().map_or(0, |d| d.likes.len()),
            self.account_data.is_some(),
        )
    }
    /// Everything loved: SoundCloud likes in their own order after the tracks saved on this PC.
    /// A track that is in both places appears once.
    fn favorites(&mut self, from: usize, filter: &str) -> Arc<Vec<Track>> {
        let low = filter.trim().to_lowercase();
        let key = (from, &low, self.likes_key());
        let slot = if from == 0 && low.is_empty() {
            "likes-all"
        } else {
            "likes"
        };
        self.view(slot, key, |a| {
            let cloud = a.account_data.as_ref().map_or(&[][..], |d| &d.likes);
            let in_cloud: HashSet<&str> = cloud.iter().map(|t| t.id.as_str()).collect();
            let mut rows: Vec<Track> = vec![];
            if from != 1 {
                rows.extend(
                    a.state
                        .tracks
                        .iter()
                        .rev()
                        .filter(|t| {
                            a.state.liked.contains(&t.id)
                                && a.state.shown(t)
                                && !in_cloud.contains(t.id.as_str())
                        })
                        .cloned(),
                );
            }
            if from != 2 {
                rows.extend(cloud.iter().cloned());
            }
            if !low.is_empty() {
                rows.retain(|t| {
                    t.title.to_lowercase().contains(&low) || t.artist.to_lowercase().contains(&low)
                });
            }
            rows
        })
    }
    fn likes_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        let signed = self.account_data.is_some();
        head(ui, p, tr(l, "Favorites", "Избранное"), |ui| {
            if signed
                && !self.busy.account
                && button(ui, tr(l, "Refresh", "Обновить"), p, false).clicked()
            {
                self.refresh_account();
            }
            if self.busy.account {
                ui.spinner();
            }
        });
        if !signed {
            self.likes_from = 0;
            self.trouble(ui, p);
            if self.account.is_some() {
                // Signed in, but the likes could not be fetched.
                if !self.busy.account
                    && button(ui, tr(l, "Try again", "Повторить"), p, true).clicked()
                {
                    self.refresh_account();
                }
            } else if !self.busy.account && !self.busy.app {
                ui.horizontal(|ui| {
                    ui.add_space(4.);
                    self.sign_in(ui, p, true);
                    label(
                        ui,
                        tr(l, "to see your likes here.", "и лайки появятся здесь."),
                        14.5,
                        p.soft,
                    );
                });
            }
        }
        let any = !self.favorites(0, "").is_empty();
        if any {
            ui.horizontal(|ui| {
                ui.set_min_height(39.);
                if signed {
                    for (i, name) in [
                        tr(l, "All", "Все"),
                        "SoundCloud",
                        tr(l, "On this PC", "На этом ПК"),
                        tr(l, "Stations", "Станции"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if button(ui, name, p, self.likes_from == i).clicked() {
                            self.likes_from = i;
                        }
                    }
                }
                let w = ui.available_width();
                field(
                    ui,
                    "likes-filter",
                    &mut self.likes_filter,
                    tr(l, "Filter", "Найти в избранном"),
                    p,
                    w,
                    false,
                );
            });
        }
        if self.likes_from == 3 {
            self.liked_stations_part(ui, p);
            return;
        }
        let filter = self.likes_filter.clone();
        let rows = self.favorites(self.likes_from, &filter);
        if rows.is_empty() {
            if any {
                empty(ui, p, tr(l, "Nothing matches.", "Ничего не подходит."), "");
            } else if !self.busy.account {
                empty(
                    ui,
                    p,
                    tr(l, "Nothing here yet.", "Здесь пока пусто."),
                    tr(
                        l,
                        "Press the heart next to any track.",
                        "Нажми на сердце рядом с любым треком.",
                    ),
                );
            }
        }
        self.rows(ui, p, &rows);
        let more = self
            .account_data
            .as_ref()
            .is_some_and(|d| d.next_likes.is_some());
        if more && self.likes_from != 2 {
            let (end, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::hover());
            if self.busy.account {
                zone(ui, end, "more-likes", |ui| ui.spinner());
            } else if ui.is_rect_visible(end) && filter.is_empty() {
                // The end came into view: the next page loads by itself.
                self.more_account_likes();
            } else {
                zone(ui, end, "more-likes", |ui| {
                    if button(
                        ui,
                        tr(l, "Load more likes", "Загрузить ещё лайки"),
                        p,
                        false,
                    )
                    .clicked()
                    {
                        self.more_account_likes();
                    }
                });
            }
        }
    }
    fn playlist_page(&mut self, ui: &mut egui::Ui, p: Palette, i: usize) {
        let l = self.state.lang;
        let Some(name) = self.state.playlists.get(i).map(|pl| pl.name.clone()) else {
            self.jump(Page::Library);
            return;
        };
        let rows = self.view("playlist", i, |a| {
            a.state.playlists[i]
                .tracks
                .iter()
                .filter_map(|id| a.state.find(id).cloned())
                .collect()
        });
        let first = (!rows.is_empty()).then_some(0);
        head(ui, p, &name, |ui| {
            if button(ui, tr(l, "Delete", "Удалить"), p, false).clicked() {
                self.pending_playlist_delete = Some(i);
            }
            if button(ui, tr(l, "Rename", "Переименовать"), p, false).clicked() {
                self.playlist_rename = Some((i, name.clone()));
            }
            self.share_button(ui, p, &name, &rows);
            if let Some(at) = first {
                if button(ui, tr(l, "Play", "Играть"), p, true).clicked()
                    && !self.is_current(&rows[at].id)
                {
                    self.start(&rows, at);
                }
            }
        });
        if self.playlist_rename.as_ref().is_some_and(|(j, _)| *j == i) {
            let (mut save, mut cancel) = (false, false);
            ui.horizontal(|ui| {
                if let Some((_, name)) = &mut self.playlist_rename {
                    let w = (ui.available_width() - 230.).clamp(90., 420.);
                    let f = field(ui, "rename", name, "", p, w, false);
                    save = button(ui, tr(l, "Save", "Сохранить"), p, true).clicked()
                        || f.lost_focus() && ui.input(|v| v.key_pressed(egui::Key::Enter));
                    cancel = button(ui, tr(l, "Cancel", "Отмена"), p, false).clicked();
                }
            });
            if cancel {
                self.playlist_rename = None;
            } else if save {
                let n = self
                    .playlist_rename
                    .as_ref()
                    .map(|v| v.1.clone())
                    .unwrap_or_default();
                if self.state.rename_playlist(i, &n) {
                    self.playlist_rename = None;
                    self.save();
                } else {
                    self.say(
                        "Give the playlist a new, unused name.",
                        "Дай плейлисту новое название, такое уже есть или оно пустое.",
                    );
                }
            }
        }
        if self.pending_playlist_delete == Some(i) {
            ui.horizontal(|ui| {
                ui.add_space(4.);
                label(
                    ui,
                    tr(
                        l,
                        "Delete the playlist? The tracks stay.",
                        "Удалить плейлист? Треки останутся.",
                    ),
                    14.5,
                    p.text,
                );
                if button(ui, tr(l, "Delete", "Удалить"), p, true).clicked() {
                    self.state.playlists.remove(i);
                    self.jump(Page::Library);
                    self.save();
                }
                if button(ui, tr(l, "Keep", "Оставить"), p, false).clicked() {
                    self.pending_playlist_delete = None;
                }
            });
        }
        if rows.is_empty() {
            empty(
                ui,
                p,
                tr(l, "This playlist is empty.", "В этом плейлисте пусто."),
                tr(
                    l,
                    "Open the ••• menu of a track to add it here.",
                    "Добавь трек через меню ••• в его строке.",
                ),
            );
        }
        self.rows(ui, p, &rows);
    }
    fn cloud_playlist_page(&mut self, ui: &mut egui::Ui, p: Palette, i: usize) {
        let l = self.state.lang;
        let Some((title, url, count, urn)) = self
            .account_data
            .as_ref()
            .and_then(|d| d.playlists.get(i))
            .map(|pl| {
                (
                    pl.title().to_owned(),
                    pl.official_url(),
                    pl.displayed_track_count(),
                    pl.name().map(str::to_owned),
                )
            })
        else {
            self.jump(Page::CloudLibrary);
            return;
        };
        let rows = self.view("cloud-playlist", i, |a| {
            a.account_data
                .as_ref()
                .map(|d| d.playlists[i].track_entries())
                .unwrap_or_default()
        });
        head(ui, p, &title, |ui| {
            self.share_button(ui, p, &title, &rows);
            if urn.is_some() && button(ui, tr(l, "Delete", "Удалить"), p, false).clicked() {
                self.pending_cloud_delete = urn.clone();
            }
            if let Some(url) = url {
                if button(
                    ui,
                    tr(l, "Open on SoundCloud", "Открыть на SoundCloud"),
                    p,
                    true,
                )
                .clicked()
                    && api::open_page(url.as_str()).is_err()
                {
                    self.say("Could not open the browser.", "Не удалось открыть браузер.");
                }
            }
        });
        if urn.is_some() && self.pending_cloud_delete == urn {
            ui.horizontal_wrapped(|ui| {
                let text = format!(
                    "{} «{title}», {}: {count}? {}",
                    tr(
                        l,
                        "Delete the playlist on SoundCloud itself:",
                        "Удалить плейлист на самом SoundCloud:"
                    ),
                    tr(l, "tracks", "треков"),
                    tr(l, "It cannot be brought back.", "Вернуть его нельзя.")
                );
                label(ui, text, 14.5, p.text);
                if button(ui, tr(l, "Delete for good", "Удалить навсегда"), p, true).clicked()
                {
                    if let Some(urn) = self.pending_cloud_delete.take() {
                        self.delete_cloud_list(urn);
                    }
                }
                if button(ui, tr(l, "Keep", "Оставить"), p, false).clicked() {
                    self.pending_cloud_delete = None;
                }
            });
        }
        if rows.is_empty() {
            empty(
                ui,
                p,
                tr(l, "No tracks to show.", "Нет треков для показа."),
                "",
            );
        } else if (rows.len() as u64) < count {
            ui.horizontal(|ui| {
                ui.add_space(4.);
                label(
                    ui,
                    format!(
                        "{} {} {} {count}",
                        tr(l, "Showing", "Показано"),
                        rows.len(),
                        tr(l, "of", "из")
                    ),
                    13.5,
                    p.soft,
                );
            });
        }
        self.rows(ui, p, &rows);
    }
    fn queue_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        head(ui, p, tr(l, "Queue", "Очередь"), |ui| {
            if !self.state.queue.is_empty()
                && button(ui, tr(l, "Clear", "Очистить"), p, false).clicked()
            {
                self.state.queue.clear();
                self.save();
                self.send_plan();
            }
        });
        let ids = self.state.queue.clone();
        for (i, id) in ids.iter().enumerate() {
            let Some(t) = self.state.find(id).cloned() else {
                continue;
            };
            let (r, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), track_rows::ROW), Sense::hover());
            if !ui.is_rect_visible(r) {
                continue;
            }
            let resp = interact(ui, r, ("queue-row", i), &t.title);
            let feedback = motion::alive(&resp, true, None);
            row_face(ui.painter(), r, p, feedback.light, false);
            if resp.has_focus() {
                focus_ring(ui.painter(), r.shrink(2.), p);
            }
            if feedback.clicked {
                self.play_ahead(t);
                return;
            }
            let art = Rect::from_min_size(r.min + vec2(8., 6.), Vec2::splat(42.));
            zone(ui, art, ("queue-art", i), |ui| {
                self.track_art(ui, art.size(), p, i, &t)
            });
            let text = Rect::from_min_max(
                pos2(art.right() + 12., r.top() + 6.),
                pos2(r.right() - 126., r.top() + 29.),
            );
            fit(
                ui.painter(),
                text,
                &t.title,
                15.5,
                600,
                p.text,
                Align2::LEFT_CENTER,
            );
            fit(
                ui.painter(),
                text.translate(vec2(0., 20.)),
                self.artist(&t),
                13.,
                500,
                p.soft,
                Align2::LEFT_CENTER,
            );
            let actions = Rect::from_min_max(pos2(r.right() - 120., r.top() + 11.), r.max);
            let mut change = None;
            zone(ui, actions, ("queue-actions", i), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.;
                    if queue_action(ui, p, i, "up", i > 0, tr(l, "Move up", "Выше")) {
                        change = Some(Some(i - 1));
                    }
                    let last = i + 1 >= ids.len();
                    if queue_action(ui, p, i, "down", !last, tr(l, "Move down", "Ниже")) {
                        change = Some(Some(i + 1));
                    }
                    let name = tr(l, "Remove from the queue", "Убрать из очереди");
                    if queue_action(ui, p, i, "remove", true, name) {
                        change = Some(None);
                    }
                });
            });
            match change {
                Some(Some(to)) => {
                    self.state.move_queue(i, to);
                }
                Some(None) if i < self.state.queue.len() => {
                    self.state.queue.remove(i);
                }
                _ => continue,
            }
            self.save();
            self.send_plan();
        }
        let ahead = self.flow.ahead().len().min(60);
        let rest = self.view("ahead", self.flow.ahead().to_vec(), |a| {
            a.flow
                .ahead()
                .iter()
                .take(ahead)
                .filter_map(|id| a.state.playable(id).cloned())
                .collect()
        });
        if ids.is_empty() {
            empty(
                ui,
                p,
                tr(l, "The queue is empty.", "Очередь пуста."),
                tr(
                    l,
                    "Press + next to a track to hear it next.",
                    "Нажми + рядом с треком, и он сыграет следующим.",
                ),
            );
        }
        if !rest.is_empty() {
            part(ui, p, tr(l, "Then from the list", "Потом из списка"));
            for (i, t) in rest.iter().enumerate() {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let resp = interact(ui, r, ("then", i), &t.title);
                let feedback = motion::alive(&resp, true, None);
                if feedback.light > 0.001 {
                    ui.painter()
                        .rect_filled(r, 11, alpha(p.soft, (feedback.light * 28.) as u8));
                }
                if resp.has_focus() {
                    focus_ring(ui.painter(), r.shrink(2.), p);
                }
                if feedback.clicked {
                    self.play_ahead(t.clone());
                    return;
                }
                fit(
                    ui.painter(),
                    r.shrink2(vec2(10., 0.)),
                    &format!("{}.  {}  ·  {}", i + 1, t.title, self.artist(t)),
                    14.,
                    500,
                    p.soft,
                    Align2::LEFT_CENTER,
                );
            }
        }
    }
}
