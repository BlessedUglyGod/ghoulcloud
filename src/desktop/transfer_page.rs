//! Moving music here: lists from a file or the clipboard, what of them SoundCloud has, and where
//! it goes. Nothing is liked on SoundCloud itself: that would use up the day of everybody.
use super::*;
use ghoulcloud::transfer::{Got, List, LOVED};

/// SoundCloud allows the whole app some 3000 searches an hour. This leaves half to the others.
pub(super) const PACE: f64 = 2.4;

#[derive(Clone, Copy, Default, PartialEq)]
enum Show {
    #[default]
    Found,
    Unsure,
    Missing,
}
#[derive(Default)]
pub(super) struct Transfer {
    pub lists: Vec<List>,
    pub loaded: bool,
    /// Set while a thread searches. False stops it.
    pub going: Option<Arc<AtomicBool>>,
    pub trouble: String,
    show: Show,
    drop: bool,
}
impl Transfer {
    pub fn waiting(&self) -> usize {
        let rows = self.lists.iter().filter(|l| l.take).flat_map(|l| &l.rows);
        rows.filter(|r| r.got == Got::Waiting).count()
    }
}
impl App {
    pub(super) fn lists_came(&mut self, mut lists: Vec<List>) {
        lists.retain(|l| !l.rows.is_empty());
        if lists.is_empty() {
            self.say(
                "No tracks were found in it. A table needs columns with the title and the artist.",
                "Треков тут не нашлось. В таблице нужны колонки с названием и исполнителем.",
            );
            return;
        }
        let l = self.state.lang;
        for x in &mut lists {
            if x.name == LOVED {
                (x.name, x.loved) = (tr(l, "Liked songs", "Любимые треки").into(), true);
            }
        }
        self.transfer.lists.extend(lists);
        self.transfer.trouble.clear();
        self.save_transfer();
        if self.page != Page::Transfer {
            self.back.push(self.page.clone());
            self.jump(Page::Transfer);
        }
    }
    pub(super) fn transfer_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        self.load_transfer();
        pages::head(
            ui,
            p,
            tr(l, "Move music here", "Перенос музыки"),
            |ui| {
                self.back_button(ui, p);
            },
        );
        if self.account_data.is_none() {
            let text = tr(
                l,
                "Sign in first: the tracks are looked for on SoundCloud.",
                "Сначала войди в аккаунт: треки ищутся на SoundCloud.",
            );
            pages::empty(ui, p, text, "");
            self.sign_in(ui, p, true);
            return;
        }
        panel(ui, p, |ui| {
            ui.horizontal_wrapped(|ui| {
                let name = tr(l, "Choose files", "Выбрать файлы");
                if button(ui, name, p, self.transfer.lists.is_empty()).clicked() {
                    self.pick_lists();
                }
                let name = tr(l, "Paste a list", "Вставить список из буфера");
                if button(ui, name, p, false).clicked() {
                    self.paste_lists();
                }
            });
            let text = tr(
                l,
                "Works with any service that gives out a list: CSV, TXT or M3U files, or lines like “Artist - Title”. Spotify: Account, Privacy, Download your data, then drop the archive here as it is. For the others use any exporter to CSV or TXT.",
                "Подойдёт любая площадка, которая отдаёт список: файлы CSV, TXT, M3U или строки вида «Исполнитель - Название». Spotify: Аккаунт, Конфиденциальность, «Скачать свои данные», потом перетащи архив сюда как есть. Для остальных подойдёт любая выгрузка в CSV или TXT.",
            );
            label(ui, text, 13.5, p.soft);
        });
        if self.transfer.lists.is_empty() {
            return;
        }
        let going = self.transfer.going.is_some();
        let mut changed = false;
        for (i, x) in self.transfer.lists.iter_mut().enumerate() {
            ui.push_id(("list", i), |ui| {
                ui.horizontal_wrapped(|ui| {
                    let found = x
                        .rows
                        .iter()
                        .filter(|r| matches!(r.got, Got::Found(..)))
                        .count();
                    let name = format!("{}: {found} / {}", x.name, x.rows.len());
                    if switch(ui, &format!("take-{i}"), &name, x.take, p) && !going {
                        x.take = !x.take;
                        changed = true;
                    }
                    if x.take {
                        let new = tr(l, "Playlist of its own", "Отдельный плейлист");
                        if button(ui, new, p, !x.loved).clicked() {
                            (x.loved, changed) = (false, true);
                        }
                        let loved = tr(l, "Into favorites", "В избранное");
                        if button(ui, loved, p, x.loved).clicked() {
                            (x.loved, changed) = (true, true);
                        }
                    }
                });
            });
        }
        if changed {
            self.save_transfer();
        }
        let left = self.transfer.waiting();
        let taken = || self.transfer.lists.iter().filter(|x| x.take);
        let ready: usize = taken()
            .flat_map(|x| &x.rows)
            .filter(|r| matches!(r.got, Got::Found(_, true)))
            .count();
        ui.horizontal_wrapped(|ui| {
            if going {
                ui.spinner();
                if button(ui, tr(l, "Pause", "Пауза"), p, false).clicked() {
                    self.stop_transfer();
                }
            } else if left > 0
                && button(ui, tr(l, "Look for the tracks", "Искать треки"), p, true).clicked()
            {
                self.start_transfer(ui.ctx());
            }
            if ready > 0 {
                let name = format!("{}: {ready}", tr(l, "Add", "Добавить"));
                if button(ui, name, p, left == 0).clicked() {
                    self.finish_transfer();
                    return;
                }
            }
            let sure = self.transfer.drop;
            let name = if sure {
                tr(l, "Really forget the lists?", "Точно забыть списки?")
            } else {
                tr(l, "Start over", "Начать заново")
            };
            if button(ui, name, p, false).clicked() {
                if sure {
                    self.stop_transfer();
                    self.transfer.lists.clear();
                    self.save_transfer();
                }
                self.transfer.drop = !sure;
            }
        });
        if left > 0 {
            let time = format_time((left as f64 * PACE) as u64);
            let text = if l == Language::Russian {
                format!("Осталось {left}, примерно {time}. Можно слушать музыку, свернуть окно или закрыть приложение и продолжить потом.")
            } else {
                format!("{left} left, about {time}. You can listen, minimize the window, or close the app and go on later.")
            };
            label(ui, text, 13.5, p.soft);
        }
        if !self.transfer.trouble.is_empty() {
            label(ui, self.transfer.trouble.as_str(), 14.5, p.accent);
        }
        self.transfer_rows(ui, p);
    }
    fn transfer_rows(&mut self, ui: &mut egui::Ui, p: Palette) {
        let l = self.state.lang;
        let kind = |g: &Got| match g {
            Got::Found(_, true) => Some(Show::Found),
            Got::Found(_, false) => Some(Show::Unsure),
            Got::Missing => Some(Show::Missing),
            Got::Waiting => None,
        };
        let mut rows = vec![];
        let mut count = [0; 3];
        for (i, x) in self.transfer.lists.iter().enumerate().filter(|x| x.1.take) {
            for (j, r) in x.rows.iter().enumerate() {
                if let Some(k) = kind(&r.got) {
                    count[k as usize] += 1;
                    if k == self.transfer.show {
                        rows.push((i, j));
                    }
                }
            }
        }
        if count == [0; 3] {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for (show, name) in [
                (Show::Found, tr(l, "Found", "Нашлись")),
                (Show::Unsure, tr(l, "Have a look", "Проверить")),
                (Show::Missing, tr(l, "Not there", "Не нашлись")),
            ] {
                let name = format!("{name}: {}", count[show as usize]);
                if button(ui, name, p, self.transfer.show == show).clicked() {
                    self.transfer.show = show;
                }
            }
        });
        let mut act = None;
        let most = 200;
        for (i, j) in rows.iter().copied().take(most) {
            let r = self.transfer.lists[i].rows[j].clone();
            let want = if r.artist.is_empty() {
                r.title.clone()
            } else {
                format!("{} – {}", r.artist, r.title)
            };
            ui.push_id(("move", i, j), |ui| {
                if let Got::Found(t, sure) = &r.got {
                    let by = self.artist(t).to_owned();
                    let time = t.seconds.map(format_time).unwrap_or_default();
                    let about = format!(
                        "{by}  ·  {time}  ·  {}: {want}",
                        tr(l, "looked for", "искали")
                    );
                    if self.line_row(ui, p, ("moved", i, j), t, &t.title, &about, false) {
                        self.start(std::slice::from_ref(&**t), 0);
                    }
                    if !sure {
                        ui.horizontal(|ui| {
                            ui.add_space(56.);
                            if button(ui, tr(l, "This is it", "Это он"), p, true).clicked() {
                                act = Some((i, j, Got::Found(t.clone(), true)));
                            }
                            if button(ui, tr(l, "Something else", "Не то"), p, false).clicked()
                            {
                                act = Some((i, j, Got::Missing));
                            }
                        });
                    }
                } else {
                    let face = club_page::plain_face(&format!("want:{want}"), &r.title);
                    let hint = tr(
                        l,
                        "Press to look for it yourself",
                        "Нажми, чтобы поискать самому",
                    );
                    if self.line_row(ui, p, ("moved", i, j), &face, &want, hint, false) {
                        self.look_for_track(&r.query());
                    }
                }
            });
        }
        if rows.len() > most {
            let text = format!("{} {}", tr(l, "and more:", "и ещё:"), rows.len() - most);
            label(ui, text, 14., p.soft);
        }
        if let Some((i, j, got)) = act {
            self.transfer.lists[i].rows[j].got = got;
            self.save_transfer();
        }
    }
    /// An answer for one track.
    pub(super) fn row_came(&mut self, at: (usize, usize), want: &str, got: Result<Got, String>) {
        let row = self
            .transfer
            .lists
            .get_mut(at.0)
            .and_then(|x| x.rows.get_mut(at.1));
        // The lists may have been thrown away in the meantime.
        let Some(row) = row.filter(|r| r.title == want) else {
            return;
        };
        match got {
            Ok(g) => row.got = g,
            Err(e) => {
                self.transfer.trouble = words(self.state.lang, &e);
                self.stop_transfer();
            }
        }
        let left = self.transfer.waiting();
        if left == 0 {
            self.stop_transfer();
            self.say(
                "All tracks were looked for.",
                "Поиск закончен, посмотри, что нашлось.",
            );
        }
        if left % 10 == 0 {
            self.save_transfer();
        }
    }
    pub(super) fn stop_transfer(&mut self) {
        if let Some(go) = self.transfer.going.take() {
            go.store(false, Ordering::Relaxed);
        }
        self.save_transfer();
    }
    fn finish_transfer(&mut self) {
        self.stop_transfer();
        let mut added = 0;
        let mut last = None;
        for x in std::mem::take(&mut self.transfer.lists) {
            let mut rest = x.clone();
            if !x.take {
                self.transfer.lists.push(rest);
                continue;
            }
            let found = x.rows.iter().filter_map(|r| match &r.got {
                Got::Found(t, true) => Some((**t).clone()),
                _ => None,
            });
            let found: Vec<Track> = found.collect();
            // What still waits for a decision stays here.
            rest.rows.retain(|r| !matches!(r.got, Got::Found(_, true)));
            if !rest.rows.is_empty() {
                self.transfer.lists.push(rest);
            }
            if found.is_empty() {
                continue;
            }
            added += found.len();
            let list = (!x.loved).then(|| {
                let own = |s: &State| s.playlists.iter().position(|q| q.name == x.name);
                self.state.create_playlist(&x.name).or(own(&self.state))
            });
            let list = list.flatten();
            // The newest stands on top of the favorites: put in from the end, they keep their order.
            let order: Vec<Track> = if x.loved {
                found.into_iter().rev().collect()
            } else {
                found
            };
            for t in order {
                let id = t.id.clone();
                self.state.insert(t);
                match list {
                    Some(k) => drop(self.state.add_to_playlist(k, &id)),
                    None => drop(self.state.liked.insert(id)),
                }
            }
            last = Some(list.map_or(Page::Likes, Page::Playlist));
        }
        self.save();
        self.save_transfer();
        self.views.clear();
        if let Some(page) = last {
            self.jump(page);
        }
        let text = tr(self.state.lang, "Tracks added", "Добавлено треков");
        self.status = format!("{text}: {added}");
    }
}
