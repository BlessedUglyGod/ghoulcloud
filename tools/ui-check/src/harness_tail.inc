/// SCENE: empty (first start), library (files only), full (files, a playing track and an account).
/// All names are synthetic. No picture, sound or account behind them exists.
pub fn render_preview(
    page: &str,
    output: &std::path::Path,
    w: u32,
    h: u32,
    tint: &str,
    lang: &str,
    scene: &str,
) {
    let mut d = motion_check::Desk::new(
        (w, h),
        match tint {
            "blue" => Theme::Blue,
            "amber" => Theme::Amber,
            _ => Theme::Pink,
        },
        if lang == "ru" {
            Language::Russian
        } else {
            Language::English
        },
        None,
    );
    if scene != "empty" {
        populate(&mut d.app);
    }
    if scene == "full" {
        sign_in(&mut d.app);
        put_on(&mut d.app);
        d.app.state.discord.asked = true;
        d.app.engine.deck.borrow_mut().at = Duration::from_secs(74);
    }
    d.app.page = match page {
        "settings" => Page::Settings,
        "search" => Page::Search,
        "library" => Page::Library,
        "account" => Page::CloudLibrary,
        "favorites" => Page::Likes,
        "invites" => {
            d.app.account = Some(api::Session {
                by_server: true,
                owner: true,
            });
            d.app.invites = Some(sample_invites());
            Page::Invites
        }
        "together" => {
            d.app.state.visible = Some(true);
            *d.app.party.view.borrow_mut() = Arc::new(sample_room());
            Page::Together
        }
        "picks" => {
            d.app.picks = sample_picks();
            d.app.picks_at = Some(0.);
            Page::Home
        }
        "station" => {
            let s = sample_station("track-stations:3", "Night drive (sample) 3", 20);
            d.app.liked_stations.push(s.clone());
            let urn = s.urn.clone();
            d.app.stations.insert(urn.clone(), s);
            Page::Station(urn)
        }
        "profile" => {
            *d.app.party.view.borrow_mut() = Arc::new(sample_room());
            d.app.updated_from = Some("0.9.0".into());
            Page::Profile(sample_visit(&mut d.app))
        }
        "queue" => Page::Queue,
        "playlist" => Page::Playlist(0),
        "menu" => {
            d.app.menu_edit = true;
            Page::Home
        }
        _ => Page::Home,
    };
    match scene {
        "rgb" | "own" => {
            sign_in(&mut d.app);
            put_on(&mut d.app);
            d.app.state.discord.asked = true;
            d.app.state.paint.on = true;
            if scene == "rgb" {
                d.app.state.paint.motion = ghoulcloud::paint::Motion::Rainbow;
            }
        }
        // The first start of a copy that came with a sign-in server.
        "invited" => {
            d.app.state = State {
                theme: d.app.state.theme,
                lang: d.app.state.lang,
                ..State::default()
            };
            d.app.server = Some(api::Server);
        }
        "browser" => {
            d.app.server = Some(api::Server);
            d.app.login_page = Some("https://sign-in.example".into());
            d.app.login_cancel = Some(Arc::default());
        }
        "switch" => {
            d.app.server = Some(api::Server);
            sign_in(&mut d.app);
            d.app.leaving = Some(true);
        }
        _ => {}
    }
    if page == "search" {
        d.app.query = "night".into();
        if scene == "full" {
            d.app.token = Some(api::Session::default());
            d.app.remote = Arc::new((10..18).map(cloud).collect());
            d.app.remote_query = "night".into();
        }
    }
    for _ in 0..4 {
        d.tick(0.5, vec![]);
    }
    d.write(output);
}
fn sample_invites() -> ghoulcloud::service::Invites {
    serde_json::from_value(serde_json::json!({
        "users": 4, "maxUsers": 25, "now": 0, "invites": [
            {"id": "one", "label": "Sample friend", "left": 1, "until": 1_200_000_000u64, "joined": 0, "code": "sampleCode_00001"},
            {"id": "two", "label": "Пример команды", "left": 3, "until": 2_500_000_000u64, "joined": 2, "code": "sampleCode_00002"},
            {"id": "three", "label": "", "left": 1, "until": 90_000_000u64, "joined": 0, "code": "sampleCode_00003"},
            {"id": "four", "label": "", "left": 0, "until": 900_000_000u64, "joined": 1, "owner": true, "code": null}]
    }))
    .unwrap()
}
fn sample_profile(n: u32, name: &str) -> ghoulcloud::catalog::Profile {
    ghoulcloud::catalog::Profile {
        urn: format!("soundcloud:users:{n}"),
        name: name.into(),
        link: Some("https://soundcloud.com/sample".into()),
        place: "Testville".into(),
        about: "Made up for this picture. / Придумано для этой картинки.".into(),
        followers: Some(12),
        followings: Some(7),
        tracks: Some(3),
        ..Default::default()
    }
}
fn sample_station(kind: &str, title: &str, from: usize) -> ghoulcloud::catalog::Station {
    ghoulcloud::catalog::Station {
        urn: format!("soundcloud:system-playlists:{kind}"),
        title: title.into(),
        tracks: Arc::new((from..from + 9).map(cloud).collect()),
    }
}
fn sample_picks() -> Vec<ghoulcloud::catalog::Station> {
    vec![
        sample_station("new-for-you:1", "Daily Drops", 20),
        sample_station("weekly:1", "Weekly Wave", 30),
        sample_station("your-moods:1:1", "Your Mix 1", 40),
        sample_station("your-moods:1:2", "Your Mix 2", 50),
    ]
}
fn sample_visit(app: &mut App) -> String {
    let x = sample_profile(5, "sample friend");
    app.visit(&x);
    let session = app.account.clone().unwrap();
    let sheet = ghoulcloud::catalog::Sheet {
        tracks: (20..23).map(cloud).collect(),
        ..Default::default()
    };
    let shelf = ghoulcloud::catalog::Shelf::Tracks;
    app.visited(x.urn.clone(), Some((shelf, false)), Ok(sheet), session.clone());
    let sheet = ghoulcloud::catalog::Sheet {
        people: vec![sample_profile(1, "sample listener"), sample_profile(6, "Пример друга")],
        ..Default::default()
    };
    let shelf = ghoulcloud::catalog::Shelf::Followers;
    app.visited(x.urn.clone(), Some((shelf, false)), Ok(sheet), session);
    x.urn
}
fn sample_room() -> ghoulcloud::together::View {
    let song = |i: usize| serde_json::to_value(ghoulcloud::together::Song::of(&cloud(i))).unwrap();
    serde_json::from_value(serde_json::json!({
        "now": 90_000, "id": "me", "calls": [],
        "people": [{"id": "c", "name": "sample friend", "urn": "soundcloud:users:5"}, {"id": "d", "name": "Пример друга", "busy": true}],
        "room": {"code": "ABCDEFGH", "rev": 3, "turn": 2, "jump": 0,
            "members": [{"id": "me", "name": "sample listener"}, {"id": "b", "name": "second listener"}],
            "now": {"track": song(0), "playing": true, "at": 0, "since": 1000},
            "queue": [{"key": 1, "track": song(1)}, {"key": 2, "title": "Late bus", "left": 12, "cover": null}, {"key": 3, "track": song(3)}]}
    }))
    .unwrap()
}
fn cloud(i: usize) -> Track {
    let names = [
        "Night drive (sample)",
        "Осенний свет (пример)",
        "Slow signal, a sample title that is deliberately far too long for its row and must end with dots",
        "Paper boats (sample)",
    ];
    Track {
        id: format!("sc:soundcloud:tracks:{i}"),
        title: format!("{} {i}", names[i % 4]),
        artist: ["Sample artist", "Пример артиста"][i % 2].into(),
        seconds: Some(95 + i as u64 * 17),
        cover_url: None,
        source: Source::SoundCloud(format!("https://soundcloud.com/sample/{i}")),
    }
}
fn sign_in(app: &mut App) {
    app.account_data = Some(api::AccountData {
        key: "sample".into(),
        username: "sample listener".into(),
        me: Some(sample_profile(1, "sample listener")),
        likes: (0..60).map(cloud).collect(),
        playlists: ["Late bus", "Утро", "Focus"]
            .into_iter()
            .map(|n| {
                serde_json::from_value(serde_json::json!({"title": n, "track_count": 3})).unwrap()
            })
            .collect(),
        next_likes: None,
        next_playlists: None,
    });
    app.account = Some(api::Session::default());
    app.rev += 1;
}
fn populate(app: &mut App) {
    for (i, (title, by, seconds)) in [
        ("Tape one (sample)", "Sample artist", 207),
        ("Красный маршрут (пример)", "Пример артиста", 131),
        (
            "A title that deliberately runs on far beyond the width of any row to check the dots at the end of it",
            Track::NO_ARTIST,
            285,
        ),
        ("Tape four (sample)", "Sample artist", 62),
        ("Tape five (sample)", "Sample artist", 3725),
    ]
    .into_iter()
    .enumerate()
    {
        let mut t = Track::local(std::env::temp_dir().join(format!("sample-{i}.wav")));
        t.title = title.into();
        t.artist = by.into();
        t.seconds = Some(seconds);
        app.state.insert(t.clone());
        app.state.remember(&t.id);
        if i == 1 || i == 3 {
            app.state.toggle_like(&t.id);
        }
        if i == 4 {
            app.state.enqueue(&t.id);
        }
    }
    let i = app.state.create_playlist("Sample list").unwrap();
    for n in [0, 3] {
        let id = app.state.tracks[n].id.clone();
        app.state.add_to_playlist(i, &id);
    }
    app.rev += 1;
}
fn keyevent(k: egui::Key, modifiers: egui::Modifiers) -> Vec<egui::Event> {
    [true, false]
        .into_iter()
        .map(|pressed| egui::Event::Key {
            key: k,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        })
        .collect()
}
/// The first track on the deck without the check that its file exists.
fn put_on(app: &mut App) {
    let ids = app.state.tracks.iter().map(|t| t.id.clone()).collect();
    app.flow.start(ids, 0, None);
    app.send_plan();
    app.engine.load(app.state.tracks[0].clone());
}
/// The picture for the Discord application page, drawn with the shipping glass and cassette.
pub fn render_icon(output: &std::path::Path) {
    let ctx = egui::Context::default();
    fonts(&ctx);
    let mut textures = crate::raster::Textures::default();
    let all = Rect::from_min_size(Pos2::ZERO, Vec2::splat(1024.));
    let p = palette(Theme::Pink);
    for i in 0..2 {
        let raw = egui::RawInput {
            screen_rect: Some(all),
            ..Default::default()
        };
        let out = ctx.run(raw, |ctx| {
            let a = ctx.layer_painter(egui::LayerId::background());
            wallpaper(&a, all, p);
            surface(&a, all.shrink(60.), p, Surface::Board);
            cassette(&a, all.shrink(120.), p);
        });
        textures.apply(&out.textures_delta);
        if i == 1 {
            let meshes = ctx.tessellate(out.shapes, 1.);
            crate::raster::render(&textures, &meshes, 1024, 1024, output);
        }
    }
}
