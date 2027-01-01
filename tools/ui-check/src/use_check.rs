//! What a listener does: click a cover, open a link, sort out favorites, move the menu.
//! Real pointer and key events go through the shipping window. Sound and network are stand-ins.
use super::motion_check::{key, pointer, Desk};
use super::*;
use egui::{pos2, vec2, Event as Input, Key};
use ghoulcloud::Nav;

fn log(d: &Desk) -> Vec<String> {
    d.app.engine.log.borrow().clone()
}
fn last(d: &Desk) -> String {
    log(d).last().cloned().unwrap_or_default()
}
fn tap_named(d: &mut Desk, name: &str) {
    let at = d.named(name).center();
    d.tap(at);
    d.settle();
}
/// The track's name in the middle list, not in the player or beside it.
fn row_of(d: &Desk, word: &str) -> Rect {
    let area = d.plan().content;
    d.texts(word)
        .into_iter()
        .find(|r| area.contains(r.center()))
        .unwrap_or_else(|| panic!("no row {word:?}"))
}
fn files(d: &mut Desk) {
    populate(&mut d.app);
    // Click-to-play checks that the file exists. These are empty files, never decoded here.
    for t in &d.app.state.tracks {
        if let Source::Local(p) = &t.source {
            std::fs::write(p, b"").unwrap();
        }
    }
    d.app.state.queue.clear();
    d.app.save();
}
fn listening(d: &mut Desk) {
    files(d);
    let l = d.app.state.lang;
    d.key(Key::Num4);
    d.settle();
    assert_eq!(d.app.page, Page::Library);
    // Newest first: five, four, long, red, one.
    let title = row_of(d, "Tape four (sample)");
    d.tap(title.center());
    assert_eq!(
        last(d),
        "load Tape four (sample)",
        "a click on the title plays"
    );
    d.settle();
    assert_eq!(
        d.app.engine.plan.borrow().len(),
        3,
        "the list goes on after it"
    );
    let row = d
        .texts("Tape four (sample)")
        .into_iter()
        .find(|r| d.plan().content.contains(r.center()))
        .unwrap();
    let cover = pos2(row.left() - 30., row.center().y + 8.);
    d.tap(cover);
    assert_eq!(
        last(d),
        "pause",
        "a click on the cover of the current track pauses"
    );
    d.settle();
    d.key(Key::Space);
    assert_eq!(last(d), "play", "space goes on");
    d.settle();
    let red = row_of(d, "Красный маршрут (пример)");
    d.tap(pos2(red.left() - 30., red.center().y + 8.));
    assert_eq!(
        last(d),
        "load Красный маршрут (пример)",
        "a click on another cover plays it"
    );
    d.settle();
    // Next, previous, keyboard.
    tap_named(d, tr(l, "Next", "Дальше"));
    assert_eq!(last(d), "load Tape one (sample)");
    let ctrl = |k| {
        [true, false].map(|pressed| Input::Key {
            key: k,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::CTRL,
        })
    };
    d.tick(0.05, ctrl(Key::ArrowLeft).to_vec());
    assert_eq!(
        last(d),
        "load Красный маршрут (пример)",
        "Ctrl+Left goes back"
    );
    d.settle();
    // Seek: the value goes out once, on release.
    let rail = d
        .ctx
        .read_response(egui::Id::new(("rail", "seek")))
        .unwrap()
        .rect;
    let before = log(d).len();
    d.tick(
        0.02,
        vec![Input::PointerMoved(rail.left_center() + vec2(20., 0.))],
    );
    d.tick(
        0.02,
        vec![pointer(rail.left_center() + vec2(20., 0.), true)],
    );
    d.tick(0.02, vec![Input::PointerMoved(rail.center())]);
    d.tick(0.02, vec![]);
    assert_eq!(log(d).len(), before, "nothing is sent while dragging");
    d.tick(0.02, vec![pointer(rail.center(), false)]);
    assert_eq!(log(d).len(), before + 1);
    let at = d.app.engine.deck().at.as_secs();
    assert!((64..=67).contains(&at), "the middle of 131 s, got {at}");
    d.settle();
    // Volume follows the drag, mute returns to the same level.
    let vol = d
        .ctx
        .read_response(egui::Id::new(("rail", "vol")))
        .unwrap()
        .rect;
    // A mouse arrives before it presses.
    d.tick(0.02, vec![Input::PointerMoved(vol.center())]);
    d.tick(0.02, vec![]);
    d.tap(vol.center());
    d.settle();
    assert!(
        (d.app.state.volume - 0.5).abs() < 0.02,
        "{} at {vol:?} {:?} popup {}",
        d.app.state.volume,
        log(d),
        d.ctx.memory(|m| m.any_popup_open())
    );
    tap_named(d, tr(l, "Mute", "Без звука"));
    assert_eq!(d.app.state.volume, 0.);
    tap_named(d, tr(l, "Sound on", "Включить звук"));
    assert!((d.app.state.volume - 0.5).abs() < 0.02);
    // The audio thread went on by itself while the window was minimized.
    let next = d.app.state.tracks[0].clone();
    let broken = d.app.state.tracks[2].clone();
    d.app.engine.notes.borrow_mut().extend([
        Note::Skipped(broken, "The file was moved or deleted".into()),
        Note::Next(next.clone()),
    ]);
    d.app.engine.deck.borrow_mut().track = Some(next.clone());
    d.settle();
    assert_eq!(d.app.flow.now(), Some(next.id.as_str()));
    assert_eq!(d.app.state.recent[0], next.id);
    assert!(d
        .app
        .toast
        .0
        .contains(tr(l, "moved or deleted", "переместили или удалили")));
    d.tick(7., vec![]);
    d.tick(0.1, vec![]);
    assert!(d.app.toast.0.is_empty(), "messages go away");
    // A missing file says so and leaves the deck alone.
    let gone = d.app.state.tracks[3].clone();
    let Source::Local(path) = &gone.source else {
        unreachable!()
    };
    std::fs::remove_file(path).unwrap();
    let before = log(d).len();
    d.tap(row_of(d, "Tape four (sample)").center());
    assert_eq!(log(d).len(), before);
    assert!(!d.app.status.is_empty() || !d.app.toast.0.is_empty());
    d.settle();
}
fn queue(d: &mut Desk) {
    let l = d.app.state.lang;
    files(d);
    let ids: Vec<_> = d.app.state.tracks.iter().map(|t| t.id.clone()).collect();
    for id in &ids[..3] {
        d.app.state.enqueue(id);
    }
    d.app.save();
    d.key(Key::Q);
    d.settle();
    let press = |d: &mut Desk, i: usize, op: &str| {
        let r = d
            .ctx
            .read_response(egui::Id::new(("queue-action", i, op)))
            .unwrap()
            .rect;
        d.tap(r.center());
        d.settle();
    };
    press(d, 0, "down");
    assert_eq!(
        d.app.state.queue,
        [&ids[1], &ids[0], &ids[2]].map(Clone::clone)
    );
    // A click on a queued track plays it now and leaves the others where they are.
    let third = d.app.state.tracks[2].title.clone();
    d.tap(row_of(d, &third).center());
    assert_eq!(last(d), format!("load {third}"));
    assert_eq!(d.app.state.queue, [&ids[1], &ids[0]].map(Clone::clone));
    d.app.state.enqueue(&ids[2]);
    d.app.save();
    d.settle();
    press(d, 1, "remove");
    assert_eq!(d.app.state.queue, [&ids[1], &ids[2]].map(Clone::clone));
    d.tap(d.text_bounds(tr(l, "Clear", "Очистить")).center());
    assert!(d.app.state.queue.is_empty());
    d.key(Key::Escape);
    d.settle();
}
fn favorites(d: &mut Desk) {
    let l = d.app.state.lang;
    files(d);
    sign_in(&mut d.app);
    // The same track saved here and liked there.
    let both = cloud(0);
    d.app.state.insert(both.clone());
    d.app.state.toggle_like(&both.id);
    d.app.account_data.as_mut().unwrap().next_likes =
        url::Url::parse("https://api.soundcloud.com/me/likes/tracks?cursor=x").ok();
    d.app.save();
    d.key(Key::Num3);
    d.settle();
    let shown = d.app.views["likes-all"].rows.clone();
    assert_eq!(
        shown.len(),
        62,
        "60 likes and 2 files, the double appears once"
    );
    let saved = serde_json::to_string(&d.app.state).unwrap();
    assert!(
        !saved.contains("sc:soundcloud:tracks:5"),
        "account likes stay out of the file"
    );
    // A catalog track plays here, and the list goes on after it. The site opens only on request.
    let mine = Arc::new(d.app.state.tracks.clone());
    d.app.start(&mine, 0);
    d.settle();
    crate::OPENED.lock().unwrap().clear();
    let t = row_of(d, &cloud(1).title);
    d.tap(t.center());
    assert_eq!(last(d), format!("load {}", cloud(1).title));
    assert!(crate::OPENED.lock().unwrap().is_empty());
    d.settle();
    assert!(d.app.engine.plan.borrow().len() > 50);
    let plus = Rect::from_center_size(
        pos2(d.plan().content.right() - 60., t.center().y + 9.),
        vec2(2., 2.),
    );
    d.tap(plus.center());
    assert_eq!(d.app.state.queue, [cloud(1).id]);
    d.app.state.queue.clear();
    let tag = d
        .texts("SoundCloud")
        .into_iter()
        .find(|r| (r.center().y - t.center().y).abs() < 25.)
        .unwrap();
    d.tap(tag.center());
    assert_eq!(
        *crate::OPENED.lock().unwrap(),
        ["https://soundcloud.com/sample/1"]
    );
    d.settle();
    // Paging: the next page is asked for when the end of the list comes into view.
    assert!(!log(d).contains(&"more likes".into()));
    let at = d.plan().content.center();
    for _ in 0..40 {
        d.tick(
            0.05,
            vec![
                Input::PointerMoved(at),
                Input::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0., -400.),
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    d.settle();
    assert_eq!(log(d).iter().filter(|s| *s == "more likes").count(), 1);
    d.app.likes_from = 2;
    d.settle();
    assert_eq!(d.app.views["likes"].rows.len(), 2, "only this PC");
    d.app.likes_from = 1;
    d.settle();
    assert_eq!(d.app.views["likes"].rows.len(), 60, "only SoundCloud");
    d.app.likes_from = 0;
    // Signing out removes the likes from the page at once.
    d.app.account_data = None;
    d.app.rev += 1;
    d.settle();
    assert_eq!(d.app.views["likes-all"].rows.len(), 3);
    let _ = l;
}
fn menu(d: &mut Desk) {
    let l = d.app.state.lang;
    d.key(Key::Num8);
    d.settle();
    d.wheel(160.);
    d.tap(d.text_bounds(tr(l, "Edit menu", "Изменить меню")).center());
    d.settle();
    assert!(d.app.menu_edit);
    let plan = d.plan();
    let slot = |i: f32| {
        pos2(
            plan.menu.center().x,
            plan.menu.top() + 7. + plan.step * (i + 0.5),
        )
    };
    d.tick(0.02, vec![Input::PointerMoved(slot(3.))]);
    d.tick(0.02, vec![pointer(slot(3.), true)]);
    for k in 1..=10 {
        d.tick(0.02, vec![Input::PointerMoved(slot(3. - k as f32 * 0.3))]);
    }
    d.tick(0.02, vec![pointer(slot(0.), false)]);
    d.settle();
    assert_eq!(
        d.app.state.menu()[..3],
        [Nav::Library, Nav::Home, Nav::Feed]
    );
    assert!(d.app.menu_drag.is_none());
    // The same with the keyboard.
    d.ctx
        .memory_mut(|m| m.request_focus(egui::Id::new(("menu", Nav::Library))));
    d.tick(0.02, vec![]);
    d.tick(
        0.02,
        vec![
            key(Key::ArrowDown, true, false),
            key(Key::ArrowDown, false, false),
        ],
    );
    d.settle();
    assert_eq!(d.app.state.menu()[..2], [Nav::Home, Nav::Library]);
    d.ctx
        .memory_mut(|m| m.surrender_focus(egui::Id::new(("menu", Nav::Library))));
    d.tick(0.02, vec![]);
    d.key(Key::Escape);
    assert!(!d.app.menu_edit);
    d.key(Key::Num2);
    assert_eq!(
        d.app.page,
        Page::Library,
        "number keys follow the new order"
    );
    // Restart: the order comes from the saved file.
    let saved = serde_json::to_string(&d.app.state).unwrap();
    let again: State = serde_json::from_str(&saved).unwrap();
    assert_eq!(again.menu(), d.app.state.menu());
    d.app.menu_edit = true;
    d.settle();
    d.tap(
        d.text_bounds(tr(l, "Default order", "Вернуть как было"))
            .center(),
    );
    d.settle();
    assert_eq!(d.app.state.menu(), Nav::DEFAULT);
    d.tap(d.text_bounds(tr(l, "Done", "Готово")).center());
    d.settle();
    assert!(!d.app.menu_edit);
}
fn search(d: &mut Desk) {
    d.app.token = Some(api::Session::default());
    d.key(Key::Num1);
    d.tick(
        0.02,
        vec![Input::Key {
            key: Key::K,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::CTRL,
        }],
    );
    d.tick(0.02, vec![]);
    d.tick(0.1, vec![Input::Text("tape".into())]);
    assert_eq!(d.app.page, Page::Search);
    assert!(!last(d).starts_with("search"), "not on every letter");
    d.tick(0.1, vec![Input::Text(" 1".into())]);
    d.tick(0.6, vec![]);
    d.tick(0.1, vec![]);
    assert_eq!(
        last(d),
        "search tape 1",
        "half a second after the last letter"
    );
    d.key(Key::Num4);
    assert_eq!(d.app.page, Page::Search, "digits are text while typing");
    d.app.query.clear();
    d.app.token = None;
    d.ctx
        .memory_mut(|m| m.surrender_focus(egui::Id::new("desk-query")));
    d.key(Key::Num1);
}
fn account(d: &mut Desk) {
    let l = d.app.state.lang;
    let button = |d: &mut Desk, en: &'static str, ru: &'static str| {
        d.tap(row_of(d, tr(l, en, ru)).center());
        d.settle();
    };
    // Without a server and a key the app says so and offers no button that cannot work.
    d.key(Key::Num7);
    d.settle();
    assert!(d
        .texts(tr(l, "Sign in with SoundCloud", "Войти в SoundCloud"))
        .is_empty());
    // First start with a server: the code is typed on the same page as the button.
    d.app.server = Some(api::Server);
    d.settle();
    let at = d.ctx.read_response(egui::Id::new("invite")).unwrap().rect;
    d.tap(at.center());
    d.settle();
    d.tick(0.05, vec![Input::Text("AbC-123_xyz4".into())]);
    assert_eq!(
        d.app.page,
        Page::CloudLibrary,
        "digits in the code do not change the page"
    );
    assert_eq!(d.app.invite, "AbC-123_xyz4");
    button(d, "Sign in with SoundCloud", "Войти в SoundCloud");
    assert_eq!(last(d), "sign in");
    // While the browser is open.
    let cancel = Arc::new(AtomicBool::new(false));
    d.app.busy.account = true;
    d.app.login_cancel = Some(cancel.clone());
    d.app
        .sender
        .send(Event::LoginPage(
            "https://secure.soundcloud.com/authorize?x".into(),
        ))
        .unwrap();
    d.settle();
    crate::OPENED.lock().unwrap().clear();
    button(d, "Open the page again", "Открыть ещё раз");
    assert_eq!(crate::OPENED.lock().unwrap().len(), 1);
    button(d, "Cancel sign-in", "Отменить вход");
    assert!(cancel.load(Ordering::Acquire));
    // A refusal stays readable on the page.
    cancel.store(false, Ordering::Release);
    d.app
        .sender
        .send(Event::Account(Err(ghoulcloud::service::explain(
            "invite_invalid",
            None,
        ))))
        .unwrap();
    d.settle();
    assert!(!d.app.account_trouble.is_empty() && d.app.login_cancel.is_none());
    d.tick(20., vec![]);
    assert_eq!(d.texts(&d.app.account_trouble.clone()).len(), 1);
    // In: likes open at once, search works without any key.
    let data = |key: &str, n: usize| api::AccountData {
        key: key.into(),
        username: key.into(),
        likes: (0..n).map(cloud).collect(),
        ..Default::default()
    };
    let session = || api::Session {
        by_server: true,
        owner: false,
    };
    d.app
        .sender
        .send(Event::Account(Ok((session(), data("ann", 5)))))
        .unwrap();
    d.settle();
    assert_eq!(d.app.page, Page::Likes);
    assert!(d.app.token.is_some() && d.app.state.member && d.app.invite.is_empty());
    let saved = cloud(20);
    d.app.state.insert(saved.clone());
    d.app.state.toggle_like(&saved.id);
    d.app.save();
    d.settle();
    assert_eq!(d.app.views["likes-all"].rows.len(), 6);
    // No connection at a refresh: still signed in, with a way to try again.
    d.app.account_data = None;
    d.app
        .sender
        .send(Event::AccountRefresh(
            Err("Could not reach SoundCloud".into()),
            session(),
            true,
        ))
        .unwrap();
    d.key(Key::Num7);
    d.settle();
    button(d, "Try again", "Повторить");
    assert_eq!(last(d), "refresh");
    // The access was revoked on soundcloud.com: signed out, what was saved waits out of sight.
    d.app
        .sender
        .send(Event::AccountRefresh(
            Err(ghoulcloud::service::EXPIRED.into()),
            session(),
            true,
        ))
        .unwrap();
    d.settle();
    assert!(d.app.account.is_none() && d.app.token.is_none());
    d.key(Key::Num3);
    d.settle();
    assert!(d.app.views["likes-all"].rows.is_empty());
    assert!(d.app.state.tracks.iter().any(|t| t.id == saved.id));
    assert!(d.app.state.cloud.is_empty());
    // Somebody else on the same PC sees nothing of the first account.
    d.app
        .sender
        .send(Event::Account(Ok((session(), data("bob", 2)))))
        .unwrap();
    d.settle();
    assert_eq!(d.app.views["likes-all"].rows.len(), 2);
    // Signing out and switching ask first.
    d.key(Key::Num7);
    d.settle();
    button(d, "Sign out", "Выйти");
    assert_ne!(last(d), "sign out");
    button(d, "Stay", "Остаться");
    button(d, "Switch account", "Сменить аккаунт");
    button(d, "Switch account", "Сменить аккаунт");
    assert_eq!(last(d), "switch");
}
fn colors(d: &mut Desk) {
    use ghoulcloud::paint::Motion;
    let l = d.app.state.lang;
    let press = |d: &mut Desk, en: &'static str, ru: &'static str| {
        d.tap(row_of(d, tr(l, en, ru)).center());
        d.settle();
    };
    d.key(Key::Num8);
    d.settle();
    let delay = |d: &Desk| d.wake();
    press(d, "My own", "Свой цвет");
    assert!(d.app.state.paint.on);
    press(d, "Gradient", "Градиент");
    assert!(d.app.state.paint.two);
    d.idle();
    press(d, "RGB", "RGB");
    assert_eq!(d.app.state.paint.motion, Motion::Rainbow);
    let before = d.app.palette(d.time());
    d.tick(2., vec![Input::PointerGone]);
    assert!(before != d.app.palette(d.time()), "it flows");
    for _ in 0..4 {
        d.tick(1., vec![]);
    }
    let w = delay(d);
    assert!(
        (40..=70).contains(&w.as_millis()),
        "about 15 frames a second, {w:?}"
    );
    press(d, "Off", "Нет");
    d.idle();
    press(d, "Blue", "Синее");
    assert!(!d.app.state.paint.on && !d.app.state.black() && d.app.state.theme == Theme::Blue);
    press(d, "Black", "Чёрное");
    assert!(d.app.state.black() && d.app.state.theme == Theme::Blue);
}
/// A whole round with a pointer that never misses, a pause, a recording and a tempo by hand.
fn rhythm_game(d: &mut Desk) {
    use ghoulcloud::rhythm::{Level, Maker, HIGH, WIDE};
    let l = d.app.state.lang;
    files(d);
    d.key(Key::Num6);
    d.settle();
    assert_eq!(d.app.page, Page::Rhythm);
    let t = d.app.state.tracks.last().unwrap().clone();
    d.tap(d.named_like(&t.title).center());
    d.settle();
    assert_eq!(d.app.rhythm.charts.len(), 1);
    press(d, "Play", "Играть");
    assert!(d.app.game.is_some() && last(d).starts_with("show"));
    let view = vec2(d.size.0 as f32, d.size.1 as f32);
    let k = (view.x * 0.84 / WIDE).min((view.y - 170.).max(120.) / HIGH);
    let from = pos2(view.x * 0.5, view.y * 0.5 + 6.) - vec2(WIDE, HIGH) * k * 0.5;
    let hits = d.app.rhythm.charts[0].hits.clone();
    let circles = ghoulcloud::rhythm::lay(&hits, Level::Normal, 7);
    assert!(circles.len() > 60);
    let began = d.time();
    let mut paused = false;
    for (i, c) in circles.iter().enumerate().take(40) {
        let due = began + (2200. + c.ms as f64) / 1000.;
        while d.time() < due - 0.0001 {
            let step = (due - d.time()).min(0.05);
            d.tick(step, vec![]);
            // The sound goes on as time does.
            let at = (d.time() - began - 2.2).max(0.) + 0.03;
            d.app.engine.deck.borrow_mut().at = Duration::from_secs_f64(at);
        }
        let at = from + vec2(c.x, c.y) * k;
        d.tick(0., vec![Input::PointerMoved(at)]);
        if i % 2 == 0 {
            d.tick(0., vec![pointer(at, true)]);
            d.tick(0., vec![pointer(at, false)]);
        } else {
            d.tick(0., keyevent(Key::Z, egui::Modifiers::NONE));
        }
        paused = i == 39;
    }
    assert!(paused);
    let knocks = log(d).iter().filter(|x| *x == "knock 0").count();
    assert!(knocks >= 38, "{knocks} of 40 right on the beat");
    d.key(Key::Escape);
    d.settle();
    assert_eq!(last(d), "pause");
    press(d, "Go on", "Продолжить");
    assert_eq!(last(d), "play");
    d.app.engine.deck.borrow_mut().playing = false;
    d.tick(0.02, vec![]);
    assert!(
        d.app.game.is_some(),
        "the sound needs a moment to come back"
    );
    d.app.engine.deck.borrow_mut().playing = true;
    d.key(Key::Escape);
    d.settle();
    press(d, "Leave", "Выйти");
    assert!(d.app.game.is_none() && d.app.page == Page::Rhythm);
    assert!(
        d.app.rhythm.ghosts.is_empty(),
        "a round that was left leaves no ghost"
    );
    // A whole round, then against its ghost.
    let (title, level) = (t.title.clone(), d.app.state.game.level);
    press(d, "Play", "Играть");
    let mut score = [0, 0];
    for (turn, score) in score.iter_mut().enumerate() {
        d.app.engine.deck.borrow_mut().playing = false;
        (0..40).for_each(|_| d.tick(0.1, vec![]));
        let circles = d.app.game.as_ref().unwrap().round.circles.clone();
        let end = circles.last().unwrap().ms as f64 / 1000. + 2.;
        let count = if turn == 0 { 9 } else { circles.len() };
        let (mut at, mut next) = (0., 0);
        while at < end {
            d.app.engine.deck.borrow_mut().at = Duration::from_secs_f64(at);
            let g = d.app.game.as_ref().unwrap();
            let due = circles
                .get(next)
                .filter(|c| next < count && c.ms as f64 <= g.ms);
            let mut events = vec![];
            if let Some(c) = due {
                let view = d.ctx.screen_rect();
                let k = (view.width() * 0.84 / WIDE).min((view.height() - 170.).max(120.) / HIGH);
                let from = view.center() + vec2(0., 6.) - vec2(WIDE, HIGH) * k * 0.5;
                events.push(Input::PointerMoved(from + vec2(c.x, c.y) * k));
                events.extend(keyevent(Key::Z, egui::Modifiers::NONE));
                next += 1;
            }
            d.tick(0.02, events);
            at += 0.02;
        }
        d.settle();
        let g = d.app.game.as_ref().unwrap();
        *score = g.round.score;
        assert_eq!(g.shade.is_some(), turn == 1, "{title}");
        if turn == 0 {
            press(d, "Again", "Заново");
        }
    }
    assert!(score[1] > score[0] && score[0] > 0, "{score:?}");
    press(d, "Leave", "Выйти");
    let mine: Vec<_> = d
        .app
        .rhythm
        .ghosts
        .iter()
        .map(|g| (g.level, g.score))
        .collect();
    assert_eq!(mine, [(level, score[1])], "the better one stays");
    let bob = ghoulcloud::club::Talk {
        with: ghoulcloud::club::Person {
            id: "bobbobbob".into(),
            name: "Bob".into(),
            ..Default::default()
        },
        ..Default::default()
    };
    d.app.club.talks = vec![bob];
    press(d, "Challenge a friend", "Бросить вызов другу");
    press(d, "As a file", "Файлом");
    assert_eq!(last(d), format!("challenge {}", score[1]));
    press(d, "Challenge a friend", "Бросить вызов другу");
    press(d, "Bob", "Bob");
    let sent = log(d)
        .into_iter()
        .rfind(|x| x.contains(r#""op":"write""#))
        .unwrap();
    assert!(sent.contains(&format!("round of {}", score[1])), "{sent}");
    assert_eq!(d.app.page, Page::Talk("bobbobbob".into()));
    d.key(Key::Num6);
    d.settle();
    // Eight taps on the beat.
    press(d, "Tap the tempo", "Настучать темп");
    for _ in 0..30 {
        d.tick(0.1, vec![]);
    }
    let run = |d: &mut Desk, at: f64, events: Vec<Input>| {
        d.app.engine.deck.borrow_mut().at = Duration::from_secs_f64(at);
        d.tick(0.05, events);
    };
    for i in 0..100 {
        run(d, 1. + i as f64 * 0.05, vec![]);
    }
    for i in 0..80 {
        let press = if i % 10 == 0 {
            keyevent(Key::X, egui::Modifiers::NONE)
        } else {
            vec![]
        };
        run(d, 6.04 + i as f64 * 0.05, press);
    }
    d.settle();
    assert!(d.app.game.is_none());
    let made = d.app.rhythm.charts.last().unwrap();
    assert_eq!(made.maker, Maker::Tempo, "{}", d.app.rhythm.trouble);
    assert!((made.bpm - 120.).abs() < 1., "{}", made.bpm);
    let _ = l;
}
/// A track of SoundCloud from its three dots: a note, a switch, a tempo by hand, a round.
fn cloud_rhythm(d: &mut Desk) {
    use ghoulcloud::rhythm::Maker;
    let l = d.app.state.lang;
    let mut t = Track::local("C:/none/Night Bus.mp3".into());
    t.id = "soundcloud:tracks:77".into();
    t.source = Source::SoundCloud("https://soundcloud.com/a/b".into());
    t.seconds = Some(90);
    d.app.round_for(&t);
    d.settle();
    assert_eq!(d.app.page, Page::Rhythm);
    press(d, "Turn it on", "Включить");
    assert!(d.app.state.game.cloud);
    press(d, "Tap the tempo", "Настучать темп");
    assert!(
        log(d).iter().any(|x| *x == format!("show {}", t.title)),
        "{:?}",
        log(d)
    );
    for i in 0..60 {
        d.tick(0.1, vec![]);
        if d.app.engine.deck.borrow().playing || i > 40 {
            break;
        }
    }
    for i in 0..80 {
        d.app.engine.deck.borrow_mut().at = Duration::from_millis(400 + i * 50);
        let tap = i % 10 == 5;
        let tap = tap.then(|| keyevent(Key::Z, egui::Modifiers::NONE));
        d.tick(0.05, tap.unwrap_or_default());
    }
    d.settle();
    assert!(d.app.game.is_none());
    let c = d
        .app
        .rhythm
        .charts
        .iter()
        .rfind(|c| c.maker == Maker::Tempo)
        .unwrap();
    assert!(
        c.of.is_some() && c.hits.len() > 20 && c.track == t.id,
        "{} {}",
        c.bpm,
        c.hits.len()
    );
    assert!(
        d.names_with(tr(l, "Share", "Поделиться")).is_empty(),
        "stays on this PC"
    );
    // The owner has switched it off for everybody.
    d.app.club.off = vec!["rhythm".into()];
    d.settle();
    assert!(d
        .names_with(tr(l, "Tap the tempo", "Настучать темп"))
        .is_empty());
}
/// Circles from one skin, sounds from another, and a skin without digits.
fn game_skins(d: &mut Desk) {
    let l = d.app.state.lang;
    d.key(Key::Num6);
    d.settle();
    press(d, "Skins", "Скины");
    press(d, "Add a skin (.osk)", "Добавить скин (.osk)");
    assert_eq!(last(d), "pick a skin");
    for (id, has) in [("one", [true, false, true, true]), ("two", [true; 4])] {
        d.app.skins.list.push(dress::Entry {
            id: id.into(),
            name: format!("Skin {id}"),
            author: "Fixture".into(),
            has,
            view: None,
        });
        let look = dress::Look {
            pics: Default::default(),
            ini: Default::default(),
            hit: Some(Arc::new(player::Sound)),
            miss: None,
        };
        d.app.skins.looks.insert(id.into(), Arc::new(look));
    }
    d.settle();
    let all = tr(l, "Everything", "Всё");
    d.tap(d.uv_of(all, 1).center());
    d.settle();
    assert_eq!(
        d.app.state.game.skins,
        ["one", "nc-minimalist", "one", "one"]
    );
    assert!(
        log(d).iter().any(|x| x == "sound of a skin"),
        "it is heard at once"
    );
    d.wheel(400.);
    d.settle();
    let digits = tr(l, "Digits", "Цифры");
    d.tap(d.uv_of(digits, 1).center());
    d.settle();
    assert_eq!(d.app.state.game.skins, ["one", "two", "one", "one"]);
    d.wheel(-400.);
    d.settle();
    d.tap(d.uv_of(all, 0).center());
    d.settle();
    assert_eq!(d.app.state.game.skins, ["glass"; 4]);
    // The first choice: seen only until it is answered.
    d.app.state.game.skins = Default::default();
    for e in &mut d.app.skins.list {
        e.id = format!("nc-{}", e.id);
    }
    d.wheel(4000.);
    d.settle();
    press(
        d,
        "My tracks",
        "\u{41c}\u{43e}\u{438} \u{442}\u{440}\u{435}\u{43a}\u{438}",
    );
    d.tap(d.uv_of("Skin two", 0).center());
    d.settle();
    assert_eq!(d.app.state.game.skins, ["nc-two"; 4]);
    press(d, "Done", "\u{413}\u{43e}\u{442}\u{43e}\u{432}\u{43e}");
    assert!(d.app.state.game.styled && d.names_with("Skin two").is_empty());
}
/// Lists from another service: searched, looked at, put where they belong.
fn moving_music(d: &mut Desk) {
    use ghoulcloud::transfer::{self, Got};
    let l = d.app.state.lang;
    sign_in(&mut d.app);
    let text = "Track Name,Artist Name(s),Playlist Name\nNight Bus,Fixture,Road\nTram,Fixture,Road\nOdd,Nobody,Road\nLoved,Fixture,Loved\n";
    d.app.lists_came(transfer::read(text, "x"));
    d.settle();
    assert_eq!(d.app.page, Page::Transfer);
    press(d, "Look for the tracks", "Искать треки");
    assert!(log(d).iter().any(|x| x == "look for tracks"));
    let song = |title: &str| {
        let mut t = Track::local(format!("C:/none/{title}.mp3").into());
        t.id = format!("sc:soundcloud:tracks:{}", title.len());
        t.artist = "Fixture".into();
        t.source = Source::SoundCloud("https://soundcloud.com/a/b".into());
        Box::new(t)
    };
    d.app
        .row_came((0, 0), "Night Bus", Ok(Got::Found(song("Night Bus"), true)));
    d.app
        .row_came((0, 1), "Tram", Ok(Got::Found(song("Tram"), false)));
    d.app.row_came((0, 2), "Odd", Ok(Got::Missing));
    d.app.row_came((0, 2), "Another", Ok(Got::Waiting));
    d.app
        .row_came((1, 0), "Loved", Ok(Got::Found(song("Loved"), true)));
    d.settle();
    assert!(d.app.transfer.going.is_none(), "all were looked for");
    // One by one: the second list goes into the favorites, an unsure track is accepted.
    d.tap(d.uv_of(tr(l, "Into favorites", "В избранное"), 1).center());
    d.settle();
    press(d, "Have a look: 1", "Проверить: 1");
    d.wheel(400.);
    d.settle();
    press(d, "This is it", "Это он");
    d.wheel(-400.);
    d.settle();
    press(d, "Add: 3", "Добавить: 3");
    let s = &d.app.state;
    let road = s.playlists.iter().find(|q| q.name == "Road").unwrap();
    assert_eq!(road.tracks.len(), 2);
    assert!(s.liked.contains("sc:soundcloud:tracks:5") && s.liked.len() == 1);
    assert_eq!(
        (d.app.page.clone(), d.app.transfer.lists.len()),
        (Page::Likes, 1)
    );
    assert_eq!(
        d.app.transfer.lists[0].rows[0].title, "Odd",
        "what was not found is still there"
    );
}
/// The chosen piece of the menu is dragged to another entry.
fn menu_drop(d: &mut Desk) {
    let from = d.plan().slot(0.).center();
    let to = d.plan().slot(3.).center();
    d.key(Key::Num1);
    d.settle();
    let was = d.app.page.clone();
    d.tick(0.05, vec![Input::PointerMoved(from)]);
    d.tick(0.05, vec![pointer(from, true)]);
    for i in 1..=10 {
        d.tick(
            0.05,
            vec![Input::PointerMoved(from + (to - from) * (i as f32 / 10.))],
        );
    }
    (0..12).for_each(|_| d.tick(0.05, vec![]));
    assert_eq!(d.app.page, was, "nothing opens while it is held");
    d.tick(0.05, vec![pointer(to, false)]);
    d.settle();
    assert_eq!(d.app.page, Page::Library);
}
/// The list of places: others see a name until one chooses more.
fn places(d: &mut Desk) {
    use serde_json::json;
    let l = d.app.state.lang;
    sign_in(&mut d.app);
    d.app.account = Some(api::Session {
        by_server: true,
        ..Default::default()
    });
    let top = json!({
        "rank": { "pp": 123, "place": 2, "plays": 5, "level": 4, "people": 2 }, "show": "name", "discord": "",
        "top": [
            { "place": 1, "pp": 200, "level": 5, "plays": 9, "with": { "id": "a", "name": "Ann" }, "discord": "ann.a" },
            { "place": 2, "pp": 123, "level": 4, "plays": 5, "with": { "id": "b", "name": "Me" }, "mine": true },
        ],
    });
    d.app
        .club
        .raw
        .insert("top".into(), top.to_string().into_bytes());
    d.key(Key::Num6);
    d.settle();
    press(d, "Top", "Топ");
    assert_eq!(
        d.app.club.rank.as_ref().unwrap().line(),
        "123pp · #2 worldwide"
    );
    assert!(!d.names_with("#1  Ann").is_empty() && !d.names_with("Discord: ann.a").is_empty());
    press(d, "Discord", "Discord");
    assert!(!last(d).contains("profile"), "a name is needed first");
    d.tap(
        d.named(tr(l, "Your name on Discord", "Твой ник в Discord"))
            .center(),
    );
    d.settle();
    d.tick(0.05, vec![Input::Text("me.me".into())]);
    press(d, "Discord", "Discord");
    let sent = log(d).into_iter().rfind(|x| x.contains("profile")).unwrap();
    assert!(
        sent.contains(r#""discord":"me.me""#) && sent.contains(r#""show":"discord""#),
        "{sent}"
    );
}
/// A map of OSU for a file: chosen by hand, shifted, played on its own level, shared by its name.
fn osu_maps(d: &mut Desk) {
    use ghoulcloud::osu::Head;
    let l = d.app.state.lang;
    let rows: String = (0..30)
        .map(|i| format!("{},{},{},1,0\n", 60 + i * 13, 50 + i * 9, 600 + i * 500))
        .collect();
    let map = format!("osu file format v14\nMode: 0\nTitle:Tram\nArtist:Fixture\nCreator:Mapper\nVersion:Hardest\nBeatmapID:70\nBeatmapSetID:7\n[HitObjects]\n{rows}");
    let head = Head::read(&map);
    let easy = map.replace("Hardest", "Calm").replace("ID:70", "ID:71");
    let easy = atlas::Row {
        head: Head::read(&easy),
        path: easy.into(),
    };
    let hardest = atlas::Row {
        path: map.into(),
        head,
    };
    d.app.atlas.rows = Arc::new(vec![hardest]);
    d.app.atlas.ready = true;
    sign_in(&mut d.app);
    d.app.account = Some(api::Session {
        by_server: true,
        ..Default::default()
    });
    files(d);
    d.key(Key::Num6);
    d.settle();
    let t = d.app.state.tracks.last().unwrap().clone();
    d.tap(d.named_like(&t.title).center());
    d.settle();
    press(d, "Choose by hand", "Выбрать вручную");
    d.app.atlas.query = "mapper tram".into();
    d.wheel(250.);
    d.settle();
    d.tap(d.named_like("Hardest").center());
    d.settle();
    let c = d.app.rhythm.charts.last().unwrap().clone();
    let o = c.osu.as_ref().unwrap();
    assert_eq!(
        (o.map, o.shift, c.hits.len(), &c.track),
        (70, 120, 30, &t.id)
    );
    assert_eq!(c.round(Default::default()).circles[0].ms, 720);
    d.wheel(-250.);
    d.settle();
    d.tap(d.named("+10").center());
    d.settle();
    assert_eq!(
        d.app
            .rhythm
            .charts
            .last()
            .unwrap()
            .osu
            .as_ref()
            .unwrap()
            .shift,
        130
    );
    press(d, "On OSU", "В OSU");
    assert_eq!(last(d), "page of map 7");
    // Another level of the same map: one press, the shift stays, one button for both.
    let mut rows = (*d.app.atlas.rows).clone();
    rows.push(easy);
    d.app.atlas.rows = Arc::new(rows);
    d.settle();
    d.tap(d.named_like("Calm  ★").center());
    d.settle();
    let now = d.app.rhythm.charts.last().unwrap().osu.as_ref().unwrap();
    assert_eq!((now.map, now.shift), (71, 130));
    assert_eq!(d.names_with("OSU: Mapper").len(), 1);
    d.tap(d.named_like("Hardest  ★").center());
    d.settle();
    assert!(
        d.names_with(tr(l, "Insane", "Жесть")).is_empty(),
        "it is one level"
    );
    press(d, "Share", "Поделиться");
    let sent = log(d).into_iter().rfind(|x| x.contains("publish")).unwrap();
    assert!(
        sent.contains(r#""creator":"Mapper""#) && !sent.contains("hits"),
        "{sent}"
    );
    press(d, "Maps of OSU", "Карты OSU");
    d.tap(d.named_like("Tram").center());
    d.settle();
    assert_eq!(
        (&d.app.page, d.app.query.as_str()),
        (&Page::Search, "Fixture Tram")
    );
}
/// Shared rhythms with marks and comments, stickers, messages. The server's answers are laid out here.
fn shared_things(d: &mut Desk) {
    use serde_json::json;
    let l = d.app.state.lang;
    let put = |d: &mut Desk, op: &str, v: serde_json::Value| {
        d.app.club.raw.insert(op.into(), v.to_string().into_bytes());
    };
    sign_in(&mut d.app);
    d.app.account = Some(api::Session {
        by_server: true,
        ..Default::default()
    });
    let bob = json!({ "id": "bobbobbob", "name": "Bob", "urn": "soundcloud:users:5" });
    let map = |like: i32, stars: f32| {
        json!({
            "id": "mapmapmap", "song": "songsong", "title": "Night Bus", "artist": "Fixture", "seconds": 120,
            "maker": "Own", "count": 50, "plays": 3, "says": 2, "by": bob, "likes": 1, "stars": 4.5, "marks": 2,
            "my": { "like": like, "stars": stars }, "mine": false,
        })
    };
    let says = json!([
        { "id": "say-one-1", "text": "half a star for this", "made": 1, "by": null },
        { "id": "say-two-2", "to": "say-one-1", "text": "", "sticker": "pic", "made": 2, "by": bob },
    ]);
    let song = json!({ "song": "songsong", "title": "Night Bus", "artist": "Fixture", "seconds": 120, "maps": 1, "plays": 3 });
    put(d, "songs", json!({ "songs": [song] }));
    put(d, "maps", json!({ "maps": [map(0, 0.)] }));
    put(
        d,
        "map",
        json!({ "map": map(0, 0.), "hits": [[100, 50, 1]] }),
    );
    put(d, "vote", json!({ "map": map(1, 3.5) }));
    put(d, "says", json!({ "says": says }));
    put(d, "say", json!({ "says": says }));
    let letters = json!({ "with": bob, "lines": [{ "id": "line-one", "text": "hi there", "ghost": true, "made": 5, "mine": false }] });
    put(d, "talk", letters.clone());
    put(d, "write", letters);
    put(
        d,
        "talks",
        json!({ "talks": [{ "with": bob, "last": "hi there", "at": 5, "unread": 1 }] }),
    );
    files(d);
    d.key(Key::Num6);
    d.settle();
    press(d, "Popular", "Популярное");
    d.tap(d.named_like("Night Bus").center());
    d.settle();
    d.tap(d.named_like("Bob").center());
    d.settle();
    assert_eq!(d.app.page, Page::Map("mapmapmap".into()));
    assert!(!d.texts("half a star for this").is_empty());
    // Half stars: the left side of the fourth one.
    let r = d.named(&format!("{} 3.5", tr(l, "Stars:", "Звёзд:")));
    d.tap(r.center());
    assert!(last(d).contains(r#""stars":3.5"#), "{}", last(d));
    d.settle();
    assert_eq!(d.app.club.open["mapmapmap"].my.stars, 3.5);
    press(d, "Without my name", "Анонимно");
    d.tap(
        d.named(tr(l, "Write a comment", "Написать комментарий"))
            .center(),
    );
    d.settle();
    d.tick(0.05, vec![Input::Text("nice one".into())]);
    press(d, "Send", "Отправить");
    let sent = last(d);
    assert!(
        sent.contains("nice one") && sent.contains(r#""anon":true"#),
        "{sent}"
    );
    // A sticker of somebody else is kept with one press and then sent.
    let keep = tr(
        l,
        "Press to add to favorites",
        "Нажми, чтобы добавить в избранные",
    );
    d.wheel(260.);
    d.tap(d.named(keep).center());
    d.settle();
    assert_eq!(d.app.club.shelf.fav, ["pic"]);
    d.wheel(-900.);
    press(d, "Stickers", "Стикеры");
    d.app.club.sent.insert("pic".into());
    d.wheel(230.);
    d.tap(
        d.named(tr(l, "Send this sticker", "Отправить стикер"))
            .center(),
    );
    d.settle();
    let log = log(d);
    let sent = log.iter().rfind(|x| x.contains(r#""op":"say""#)).unwrap();
    assert!(sent.contains(r#""sticker":"pic""#), "{sent}");
    assert_eq!(d.app.club.shelf.recent, ["pic"]);
    d.wheel(-900.);
    press(d, "Stickers", "Стикеры");
    // A letter waits: the button in the head leads there.
    d.app.follow_club(1000., &d.ctx.clone());
    d.settle();
    assert_eq!(d.app.club.unread, 1);
    d.tap(
        d.named_like(tr(l, "New messages", "Новые сообщения"))
            .center(),
    );
    d.settle();
    assert_eq!(d.app.page, Page::Talks);
    d.tap(d.named_like("Bob").center());
    d.settle();
    assert_eq!(d.app.page, Page::Talk("bobbobbob".into()));
    d.settle();
    assert!(!d.texts("hi there").is_empty() || !d.names_with("hi there").is_empty());
    assert_eq!(d.app.club.unread, 0);
    put(d, "ghost", json!({ "ghost": "a round" }));
    press(d, "Accept the challenge", "Принять вызов");
    assert_eq!(last(d), "accept a round");
}
fn cover_colors(d: &mut Desk) {
    let l = d.app.state.lang;
    files(d);
    let rows = d.app.state.tracks.clone();
    d.app
        .tints
        .insert(rows[0].id.clone(), [[226, 38, 20], [240, 200, 60]]);
    d.app
        .tints
        .insert(rows[1].id.clone(), [[40, 90, 230], [40, 200, 220]]);
    d.key(Key::Num8);
    d.settle();
    let own = d.app.palette(d.time());
    d.tap(row_of(d, tr(l, "From the cover", "По обложке")).center());
    d.settle();
    assert!(d.app.state.adapt.on);
    assert!(d.app.tinted.is_none(), "nothing plays: the own colors stay");
    d.app.start(&rows, 0);
    let red = |d: &Desk| {
        let c = d.app.tinted.unwrap().0[8];
        c[0] > c[2]
    };
    d.settle();
    assert!(red(d));
    // The next cover flows in and then the window rests.
    d.app.start(&rows, 1);
    d.tick(0.02, vec![]);
    assert!(d.app.recoloring);
    for _ in 0..60 {
        d.tick(0.1, vec![]);
    }
    assert!(!red(d) && !d.app.recoloring);
    d.app.state.adapt.paws = false;
    d.app.state.adapt.accent = false;
    d.tick(0.1, vec![]);
    for _ in 0..60 {
        d.tick(0.1, vec![]);
    }
    let shown = d.app.tinted.unwrap().0;
    let base = d.app.state.paint.glass(d.time(), false);
    assert_eq!(shown[11], base[11]);
    d.app.state.adapt = Default::default();
    d.settle();
    assert!(d.app.palette(d.time()) == own, "back to what was there");
}
fn own_mark(d: &mut Desk) {
    use ghoulcloud::mark::{Hand, Kind};
    let l = d.app.state.lang;
    d.key(Key::Num8);
    d.settle();
    // The first of the two rows is for the prints, the second one for the icon.
    let row = |d: &mut Desk, icon: bool, en: &'static str, ru: &'static str| {
        let word = tr(l, en, ru);
        let r = d.named_in(word, icon);
        d.tap(r.center());
        d.settle();
    };
    row(d, false, "My picture", "Своя картинка");
    assert_eq!(last(d), "pick false");
    row(d, true, "My picture", "Своя картинка");
    assert_eq!(last(d), "pick true");
    row(d, true, "Cloud", "Облако");
    assert_eq!(
        (d.app.state.icon.kind, d.app.state.mark.kind),
        (Kind::Cloud, Kind::Paw)
    );
    row(d, true, "Shortcut on the desktop", "Ярлык на рабочий стол");
    assert_eq!(last(d), "shortcut");
    assert_eq!(d.app.state.mark.kind, Kind::Paw, "nothing was picked yet");
    row(d, false, "Letters", "Буквы");
    assert_eq!(d.app.state.mark.kind, Kind::Letters);
    press(d, "Poster", "Плакат");
    press(d, "Only the edge", "Только контур");
    assert!(d.app.state.mark.hollow && d.app.state.mark.hand == Hand::Poster);
    d.tap(d.text_bounds("Z").center());
    d.settle();
    d.tick(0.05, vec![Input::Text("12345".into())]);
    d.settle();
    assert_eq!(
        d.app.state.mark.letters.len(),
        3,
        "{}",
        d.app.state.mark.letters
    );
    d.key(Key::Escape);
    d.settle();
    row(d, false, "Paw", "Лапа");
    d.app.state.icon = Default::default();
    d.app.state.mark = Default::default();
    // The word for Discord is told to friends when it is finished.
    d.app.state.discord.enabled = true;
    d.settle();
    let word = |d: &mut Desk, text: &str| {
        d.app.word = Some(text.into());
        d.settle();
        press(d, "Save", "Сохранить");
        d.app.state.discord.word.clone()
    };
    assert_eq!(word(d, "Sound Cloud"), "");
    assert!(d.app.word.is_some());
    assert_eq!(word(d, "Sound"), "", "together with Cloud it is theirs");
    assert_eq!(word(d, " Zzz "), "Zzz");
    assert!(
        !d.texts("ZzzCloud").is_empty(),
        "the head of the window follows"
    );
    assert!(d.app.word.is_none());
    d.app.state.discord = Default::default();
    let _ = l;
}
fn discord_question(d: &mut Desk) {
    let l = d.app.state.lang;
    files(d);
    let rows = d.app.state.tracks.clone();
    assert!(d.texts(tr(l, "No, thanks", "Не надо")).is_empty());
    d.app.start(&rows, 0);
    d.settle();
    let no = d.text_bounds(tr(l, "No, thanks", "Не надо"));
    d.tap(no.center());
    d.settle();
    assert!(d.app.state.discord.asked && !d.app.state.discord.enabled);
    assert!(
        d.texts(tr(l, "No, thanks", "Не надо")).is_empty(),
        "asked once"
    );
    d.app.state.discord.asked = false;
    d.settle();
    d.tap(d.text_bounds(tr(l, "Show", "Показывать")).center());
    assert!(d.app.state.discord.enabled);
}
/// Presses a button of the middle page by its words.
fn press(d: &mut Desk, en: &'static str, ru: &'static str) {
    let l = d.app.state.lang;
    // In a small window the lower buttons need the wheel first, the upper ones the way back.
    for turn in 0..28 {
        let area = d.plan().content;
        if d.texts(tr(l, en, ru))
            .iter()
            .any(|r| area.contains(r.center()))
        {
            break;
        }
        d.tick(
            0.1,
            vec![
                Input::PointerMoved(area.center()),
                Input::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0., if turn < 14 { -80. } else { 160. }),
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        d.settle();
    }
    d.tap(row_of(d, tr(l, en, ru)).center());
    d.settle();
}
fn updates(d: &mut Desk) {
    d.app.state.discord.asked = true;
    d.key(Key::Num8);
    d.settle();
    press(d, "Check now", "Проверить");
    assert_eq!(last(d), "check update");
    press(d, "Update automatically", "Обновлять автоматически");
    assert!(d.app.state.updates_off);
    let ready = Event::Update(Ok(Some("9.9.9".into())), true);
    d.app.sender.send(ready).unwrap();
    d.settle();
    assert!(d.app.toast.0.contains("9.9.9"));
    d.tick(7., vec![]);
    d.settle();
    press(d, "Restart now", "Перезапустить сейчас");
    assert_eq!(last(d), "restart");
}
fn together(d: &mut Desk) {
    use ghoulcloud::together::{Op, View};
    let l = d.app.state.lang;
    d.app.state.discord.asked = true;
    files(d);
    d.key(Key::Num5);
    d.settle();
    assert_eq!(d.app.page, Page::Together);
    assert!(
        d.texts(tr(l, "Start a session", "Начать сеанс")).is_empty(),
        "sign in first"
    );
    sign_in(&mut d.app);
    d.settle();
    let asked = |d: &Desk| d.app.party.asked.borrow().last().cloned();
    press(d, "Show me", "Показывать");
    assert_eq!(d.app.state.visible, Some(true));
    press(d, "Start a session", "Начать сеанс");
    assert_eq!(asked(d), Some(Op::Open));
    // Somebody calls while another page is open.
    let call = r#"{"now":1,"id":"me","people":[],"calls":[{"id":"b","name":"friend","code":"ABCDEFGH"}],"room":null}"#;
    let call: View = serde_json::from_str(call).unwrap();
    *d.app.party.view.borrow_mut() = Arc::new(call);
    d.app.page = Page::Library;
    d.settle();
    d.settle();
    let at = d.text_bounds(tr(l, "Join", "Подключиться")).center();
    d.tap(at);
    d.settle();
    assert_eq!(
        asked(d),
        Some(Op::Join {
            code: "ABCDEFGH".into()
        })
    );
    assert_eq!(d.app.page, Page::Together);
    // Alone in a session of one's own nothing changes: the own list, the own buttons.
    let mut alone = sample_room();
    let me = alone.id.clone();
    if let Some(r) = &mut alone.room {
        (r.turn, r.now, r.queue) = (0, None, Some(vec![]));
        r.members.retain(|m| m.id == me);
        assert_eq!(r.members.len(), 1);
    }
    *d.app.party.view.borrow_mut() = Arc::new(alone);
    d.settle();
    let many = d.app.party.asked.borrow().len();
    let own = d.app.state.tracks.clone();
    d.app.start(&own, 0);
    d.app.next();
    d.settle();
    assert!(!d.app.in_room() && d.app.party.asked.borrow().len() == many);
    assert!(log(d).iter().any(|x| x.starts_with("load ")));
    press(d, "Leave", "Выйти");
    assert_eq!(asked(d), Some(Op::Leave));
    // In the session: the buttons and the rows speak to everybody, the own queue stays as it was.
    *d.app.party.view.borrow_mut() = Arc::new(sample_room());
    d.settle();
    press(d, "Copy the link", "Скопировать ссылку");
    assert!(d
        .app
        .toast
        .0
        .contains(tr(l, "Link copied", "Ссылка скопирована")));
    press(d, "Call", "Позвать");
    assert_eq!(asked(d), Some(Op::Call { id: "c".into() }));
    d.app.next();
    assert_eq!(asked(d), Some(Op::Next { turn: 2 }));
    d.app.previous();
    assert_eq!(asked(d), Some(Op::Back { turn: 2 }));
    let before = log(d).len();
    let rows = [cloud(4), cloud(5)];
    d.app.start(&rows, 1);
    assert!(
        matches!(asked(d), Some(Op::Add { play: true, ref items, after: Some(ref after) }) if items.len() == 1 && after.is_empty())
    );
    d.app.start(&rows, 0);
    assert!(
        matches!(asked(d), Some(Op::Add { after: Some(ref after), .. }) if after.len() == 1),
        "the list goes on for everybody"
    );
    d.app.queue_add(&rows[0]);
    assert!(matches!(asked(d), Some(Op::Add { play: false, .. })));
    d.app.share_list("List", &rows);
    assert!(
        matches!(asked(d), Some(Op::Add { ref items, .. }) if matches!(&items[0], ghoulcloud::together::Add::List { tracks, .. } if tracks.len() == 2))
    );
    let many = d.app.party.asked.borrow().len();
    let own = d.app.state.tracks.clone();
    d.app.start(&own, 0);
    assert_eq!(d.app.party.asked.borrow().len(), many, "files stay here");
    assert_eq!(log(d).len(), before, "the deck is led by the session");
    assert!(d.app.state.queue.is_empty());
    d.tick(7., vec![]);
    d.settle();
    // The playlist is one row. Its name plays it, the page can be left.
    press(d, "Late bus", "Late bus");
    assert_eq!(asked(d), Some(Op::Jump { key: 2 }));
    for _ in 0..12 {
        d.tick(
            0.1,
            vec![Input::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., 200.),
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }
    d.settle();
    press(d, "Leave", "Выйти");
    assert_eq!(asked(d), Some(Op::Leave));
}
fn profiles(d: &mut Desk) {
    use ghoulcloud::{catalog::Shelf, together::Op};
    d.app.state.discord.asked = true;
    sign_in(&mut d.app);
    d.key(Key::Num7);
    d.settle();
    press(d, "My profile", "Мой профиль");
    let me = "soundcloud:users:1".to_owned();
    assert_eq!(d.app.page, Page::Profile(me.clone()));
    assert_eq!(last(d), format!("profile {me} Some(Tracks)"));
    d.app.busy.profile = false;
    *d.app.party.view.borrow_mut() = Arc::new(sample_room());
    let friend = sample_visit(&mut d.app);
    d.settle();
    d.settle();
    press(d, "Call to listen together", "Позвать слушать вместе");
    assert_eq!(
        d.app.party.asked.borrow().last(),
        Some(&Op::Call { id: "c".into() })
    );
    press(d, "Followers: 12", "Подписчики: 12");
    assert_eq!(d.app.shelf, Shelf::Followers);
    press(d, "Пример друга", "Пример друга");
    assert_eq!(d.app.page, Page::Profile("soundcloud:users:6".into()));
    press(d, "Back", "Назад");
    assert_eq!(d.app.page, Page::Profile(friend));
    press(d, "Back", "Назад");
    assert_eq!(d.app.page, Page::Profile(me));
    // Trouble is shown and asked again only by a press.
    d.app.busy.profile = false;
    let s = d.app.account.clone().unwrap();
    let urn = "soundcloud:users:1".to_owned();
    d.app
        .visited(urn, None, Err("Could not reach SoundCloud".into()), s);
    let before = log(d).len();
    d.settle();
    d.settle();
    assert_eq!(log(d).len(), before);
    press(d, "Try again", "Повторить");
    assert!(log(d).len() > before);
}
fn stations(d: &mut Desk) {
    d.app.state.discord.asked = true;
    sign_in(&mut d.app);
    d.key(Key::Num3);
    d.settle();
    // A row's station: plays when it comes.
    let name = tr(
        d.app.state.lang,
        "Station: similar tracks",
        "Станция: похожие треки",
    );
    d.tap(d.first_named(name).center());
    d.settle();
    let Page::Station(urn) = d.app.page.clone() else {
        panic!("{:?}", d.app.page)
    };
    assert_eq!(last(d), format!("station {urn}"));
    let kind = urn
        .strip_prefix("soundcloud:system-playlists:")
        .unwrap()
        .to_owned();
    let s = d.app.account.clone().unwrap();
    d.app.station_came(
        urn.clone(),
        Ok(sample_station(&kind, "Similar", 20)),
        s.clone(),
    );
    assert_eq!(last(d), "load Night drive (sample) 20");
    assert_eq!(d.app.engine.plan.borrow().len(), 8);
    d.settle();
    // From a track that plays: it goes on, the station comes after it.
    let playing = d.app.deck.track.clone().unwrap();
    let before = log(d).len();
    d.app.play_station(&playing);
    let own = ghoulcloud::catalog::track_station(&playing.id).unwrap();
    let kind = own
        .strip_prefix("soundcloud:system-playlists:")
        .unwrap()
        .to_owned();
    d.app.station_came(
        own.clone(),
        Ok(sample_station(&kind, "Similar", 30)),
        s.clone(),
    );
    assert!(!log(d)[before..].iter().any(|x| x.starts_with("load")));
    assert_eq!(d.app.engine.plan.borrow().len(), 9);
    d.settle();
    // The heart, and the list of liked ones in Favorites.
    let like = tr(
        d.app.state.lang,
        "Like this on SoundCloud",
        "Лайкнуть на SoundCloud",
    );
    d.tap(d.named(like).center());
    d.settle();
    assert_eq!(last(d), format!("like true {own}"));
    d.app.station_liked(&own, true, Ok(()));
    d.key(Key::Num3);
    d.settle();
    press(d, "Stations", "Станции");
    press(d, "Similar", "Similar");
    assert_eq!(d.app.page, Page::Station(own));
    press(d, "Back", "Назад");
    assert_eq!(d.app.page, Page::Likes);
    // Selections on Home are asked for once.
    d.key(Key::Num1);
    d.settle();
    d.settle();
    let asked = log(d).iter().filter(|x| *x == "picks").count();
    assert_eq!(asked, 1);
    d.app.picks = sample_picks();
    d.settle();
    press(d, "Weekly Wave", "Weekly Wave");
    assert_eq!(
        d.app.page,
        Page::Station("soundcloud:system-playlists:weekly:1".into())
    );
    press(d, "Play", "Играть");
    assert_eq!(last(d), "load Slow signal, a sample title that is deliberately far too long for its row and must end with dots 30");
}
fn person(n: u32) -> ghoulcloud::catalog::Profile {
    sample_profile(n, "sample writer")
}
fn social(d: &mut Desk) {
    use ghoulcloud::catalog::{Comment, Deed, Place, TrackPage};
    let l = d.app.state.lang;
    d.app.state.discord.asked = true;
    sign_in(&mut d.app);
    // The feed is asked for when it is opened, once.
    d.key(Key::Num2);
    d.settle();
    d.settle();
    assert_eq!(log(d).iter().filter(|x| *x == "feed false").count(), 1);
    let mut t = cloud(70);
    t.facts.author = Some("soundcloud:users:9".into());
    t.facts.comments = Some(1);
    let page = TrackPage {
        tracks: vec![t.clone(), cloud(71)],
        next: None,
    };
    d.app.feed_came(Ok(page), false);
    d.settle();
    d.tap(row_of(d, &t.title).center());
    assert_eq!(last(d), format!("load {}", t.title));
    d.settle();
    // A heart is a like on SoundCloud. It shows at once and goes away when SoundCloud refuses.
    let urn = "soundcloud:tracks:70".to_owned();
    let deed = Deed::Like(urn.clone());
    assert!(!d.app.loved_there(&t));
    let heart = tr(l, "Like on SoundCloud", "Лайкнуть на SoundCloud");
    d.tap(d.named(heart).center());
    assert_eq!(last(d), format!("deed {deed:?} true"));
    assert!(d.app.loved_there(&t));
    assert_eq!(d.app.account_data.as_ref().unwrap().likes[0].id, t.id);
    d.app.deed_done(
        deed,
        true,
        Some(t.clone()),
        Err("Could not reach SoundCloud".into()),
    );
    assert!(!d.app.loved_there(&t));
    assert_ne!(d.app.account_data.as_ref().unwrap().likes[0].id, t.id);
    assert!(
        d.app.state.tracks.is_empty(),
        "nothing goes into the library"
    );
    d.tick(7., vec![]);
    d.settle();
    // The page of the track: its comments, one of our own, a jump to a moment.
    d.app.open_track(&t.id);
    d.settle();
    d.settle();
    let asked = format!("talk {} false", t.id);
    assert_eq!(log(d).iter().filter(|x| **x == asked).count(), 1);
    let line = |n: u32, at: u64| Comment {
        urn: format!("soundcloud:comments:{n}"),
        text: format!("sample words {n}"),
        at: Some(at),
        day: "25.12.2026".into(),
        by: person(n),
    };
    d.app.talk_came(
        t.id.clone(),
        Ok((vec![line(1, 65_000), line(2, 1_000)], None)),
    );
    d.settle();
    d.tap(d.named("1:05").center());
    assert!(log(d).contains(&"seek 65".to_owned()));
    d.tap(d.named(tr(l, "Pause (Space)", "Пауза (пробел)")).center());
    d.settle();
    let field = d.ctx.read_response(egui::Id::new("comment")).unwrap().rect;
    d.tap(field.center());
    d.tick(0.02, vec![]);
    d.tick(0.04, vec![Input::Text("so good 7".into())]);
    assert!(
        matches!(d.app.page, Page::Track(_)),
        "digits are words here"
    );
    press(d, "Send", "Отправить");
    assert_eq!(last(d), format!("comment {} Some(65000) so good 7", t.id));
    d.app.comment_sent(t.id.clone(), Ok(line(3, 65_000)));
    assert!(d.app.social.draft.is_empty());
    assert_eq!(d.app.social.talks[&t.id].rows[0].text, "sample words 3");
    d.settle();
    // To the author and back. A follow is one press.
    press(d, "Sample artist", "Sample artist");
    assert_eq!(d.app.page, Page::Profile("soundcloud:users:9".into()));
    let x = person(9);
    let s = d.app.account.clone().unwrap();
    let sheet = ghoulcloud::catalog::Sheet {
        people: vec![x.clone()],
        ..Default::default()
    };
    d.app.visited(x.urn.clone(), None, Ok(sheet), s);
    d.settle();
    press(d, "Follow", "Подписаться");
    let follow = Deed::Follow(x.urn.clone());
    assert!(log(d).contains(&format!("deed {follow:?} true")));
    d.settle();
    press(d, "Following", "Ты подписан");
    assert!(log(d).contains(&format!("deed {follow:?} false")));
    press(d, "Back", "Назад");
    assert_eq!(d.app.page, Page::Track(t.id.clone()));
    // People and playlists for the same words, asked for only when their tab is opened.
    d.app.token = Some(api::Session::default());
    d.app.query = "night".into();
    d.app.remote_query = "night".into();
    d.app.jump(Page::Search);
    d.settle();
    assert!(!log(d).iter().any(|x| x.starts_with("find")));
    press(d, "People", "Люди");
    d.settle();
    assert_eq!(last(d), "find People night");
    d.app.social.waiting = 0;
    d.app.social.people = ("night".into(), Arc::new(vec![x.clone()]));
    d.settle();
    press(d, "sample writer", "sample writer");
    assert_eq!(d.app.page, Page::Profile(x.urn));
    // A link in the search field opens its page.
    d.app.query = "https://soundcloud.com/a/sets/b?si=1".into();
    d.app.jump(Page::Search);
    d.tick(0.6, vec![]);
    assert_eq!(last(d), "link https://soundcloud.com/a/sets/b");
    assert!(d.app.query.is_empty());
    let list = "soundcloud:playlists:5".to_owned();
    d.app.place_came(Ok(Place::List(list.clone())));
    d.settle();
    assert_eq!(d.app.page, Page::List(list.clone()));
    assert!(log(d).contains(&format!("list {list} false")));
    let about = serde_json::from_value(
        serde_json::json!({"title": "Found list", "urn": list, "track_count": 2}),
    )
    .unwrap();
    let page = TrackPage {
        tracks: vec![cloud(80), cloud(81)],
        next: None,
    };
    d.app.list_came(list, Ok((Some(about), page)));
    d.settle();
    press(d, "Play", "Играть");
    assert_eq!(last(d), format!("load {}", cloud(80).title));
    // Signing out leaves nothing of it.
    d.app.silence_cloud();
    assert!(d.app.social.feed.is_empty() && d.app.social.talks.is_empty());
}
fn restart(d: &mut Desk) {
    files(d);
    sign_in(&mut d.app);
    let likes = d.app.account_data.as_ref().unwrap().likes.clone();
    d.app.start(&likes, 3);
    d.app.queue_add(&likes[9]);
    d.key(Key::Num3);
    d.settle();
    let area = d.plan().content;
    for _ in 0..5 {
        d.tick(
            0.1,
            vec![
                Input::PointerMoved(area.center()),
                Input::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0., -120.),
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    d.settle();
    d.settle();
    let mut r = d.app.trace.lock().unwrap().clone();
    assert!(r.quiet && r.scroll > 300., "{}", r.scroll);
    assert_eq!(r.page, Page::Likes);
    r.track = Some(likes[3].clone());
    r.from = "0.0.1".into();
    let json = serde_json::to_string(&r).unwrap();
    // A new copy: nothing known but the file of the library and what came through the pipe.
    let mut new = Desk::new(d.size, Theme::Pink, d.app.state.lang, None);
    new.app.state.discord.asked = true;
    new.app.go_on_from(&serde_json::from_str(&json).unwrap());
    let planned = |d: &Desk| d.app.engine.plan.borrow().clone();
    assert_eq!(planned(&new), planned(d));
    assert_eq!(new.app.state.queue, d.app.state.queue);
    new.tick(0.1, vec![]);
    sign_in(&mut new.app);
    new.settle();
    new.settle();
    assert_eq!(new.app.page, Page::Likes);
    let there = new.app.trace.lock().unwrap().scroll;
    assert!((there - r.scroll).abs() < 2., "{there} {}", r.scroll);
    let story = new.named_like("0.0.1");
    new.tap(story.center());
    new.settle();
    assert!(new.app.updated_from.is_none());
    // Something half typed: not now.
    new.app.room_code = "AB".into();
    new.settle();
    assert!(!new.app.trace.lock().unwrap().quiet);
}
fn invitations(d: &mut Desk) {
    let l = d.app.state.lang;
    d.app.server = Some(api::Server);
    sign_in(&mut d.app);
    d.key(Key::Num7);
    d.settle();
    let word = tr(l, "Invitations", "Приглашения");
    assert!(d.texts(word).is_empty(), "friends do not see the page");
    d.app.page = Page::Invites;
    d.settle();
    assert_eq!(d.app.page, Page::CloudLibrary);
    d.app.account = Some(api::Session {
        by_server: true,
        owner: true,
    });
    d.settle();
    d.tap(row_of(d, word).center());
    d.settle();
    assert_eq!(
        (d.app.page.clone(), last(d)),
        (Page::Invites, "List".into())
    );
    d.app.invites = Some(sample_invites());
    d.settle();
    // A term of 30 days, three people.
    d.tap(row_of(d, "3").center());
    d.settle();
    press(d, "30 days", "30 дн.");
    press(d, "Create code", "Создать код");
    assert_eq!(last(d), "Create { label: \"\", uses: 3, days: 30 }");
    press(d, "Copy", "Копировать");
    assert!(d.app.toast.0.contains(tr(l, "copied", "скопирован")));
    press(d, "Change", "Изменить");
    let id = d.app.invite_edit.as_ref().unwrap().id.clone();
    d.tap(row_of(d, "+").center());
    d.settle();
    press(d, "Save", "Сохранить");
    assert!(
        last(d).starts_with(&format!("Edit {{ id: \"{id}\""))
            && last(d).ends_with("left: 2, days: None }")
    );
    press(d, "Change", "Изменить");
    press(d, "Delete…", "Удалить…");
    let before = log(d).len();
    press(d, "Keep", "Оставить");
    assert_eq!(log(d).len(), before);
    press(d, "Delete…", "Удалить…");
    press(d, "Only the code", "Только код");
    assert!(last(d).ends_with("people: false }"));
}
/// Nothing may leave its place or be drawn over the player at any size.
fn layout() {
    for (w, h) in [
        (940, 600),
        (1000, 640),
        (1180, 700),
        (1280, 780),
        (1366, 768),
        (1920, 1080),
        (2560, 1440),
    ] {
        for lang in [Language::English, Language::Russian] {
            let mut d = Desk::new((w, h), Theme::Pink, lang, None);
            populate(&mut d.app);
            put_on(&mut d.app);
            d.settle();
            let p = d.plan();
            let rects = [
                Some(p.menu),
                Some(p.lists),
                Some(p.content),
                p.side,
                Some(p.player),
                Some(p.search),
                Some(p.queue),
            ];
            let all: Vec<Rect> = rects.into_iter().flatten().collect();
            for (i, a) in all.iter().enumerate() {
                assert!(
                    p.board.contains_rect(*a) && a.width() > 90. && a.height() > 30.,
                    "{w}x{h} {i} {a:?}"
                );
                for b in &all[i + 1..] {
                    assert!(!a.intersects(*b), "{w}x{h}: {a:?} over {b:?}");
                }
            }
            assert!(p.content.width() >= 480., "{w}: rows need room");
            sign_in(&mut d.app);
            for page in [
                Page::Home,
                Page::Search,
                Page::Library,
                Page::Likes,
                Page::CloudLibrary,
                Page::Invites,
                Page::Together,
                Page::Station("soundcloud:system-playlists:weekly:1".into()),
                Page::Feed,
                Page::Track("sc:soundcloud:tracks:1".into()),
                Page::List("soundcloud:playlists:1".into()),
                Page::Settings,
                Page::Playlist(0),
                Page::CloudPlaylist(0),
                Page::Queue,
            ] {
                d.app.page = page;
                d.settle();
            }
            let name = d.text_bounds("NullCloud");
            assert!(p.board.contains_rect(name) && !name.intersects(p.search));
        }
    }
}
pub(super) fn run() {
    layout();
    println!("PASS layout: 7 window sizes x EN/RU, 15 pages, no overlaps");
    for size in [(940, 600), (1280, 780)] {
        for lang in [Language::English, Language::Russian] {
            let new = || {
                let mut d = Desk::new(size, Theme::Pink, lang, None);
                d.tick(0., vec![]);
                d.settle();
                d.settle();
                d
            };
            listening(&mut new());
            queue(&mut new());
            favorites(&mut new());
            menu(&mut new());
            search(&mut new());
            account(&mut new());
            colors(&mut new());
            own_mark(&mut new());
            cover_colors(&mut new());
            rhythm_game(&mut new());
            cloud_rhythm(&mut new());
            game_skins(&mut new());
            osu_maps(&mut new());
            places(&mut new());
            menu_drop(&mut new());
            moving_music(&mut new());
            shared_things(&mut new());
            discord_question(&mut new());
            updates(&mut new());
            together(&mut new());
            profiles(&mut new());
            stations(&mut new());
            social(&mut new());
            restart(&mut new());
            invitations(&mut new());
            println!("PASS use {}x{} {lang:?}: title and cover play, pause on the current one, next, back, seek on release, volume, mute, skip note, missing file, queue, likes merged without doubles, paging, catalog track plays here, official link on request, sign-out, menu drag + keys + reset, search while typing, invitation, refusal, lost connection, expired sign-in, two accounts apart, confirm sign-out, own colors and flow, one Discord question, updates, listening together, profiles, stations and selections, feed, likes, comments, follows, people, links, the same place after a restart, invitations for the owner only", size.0, size.1);
        }
    }
}
