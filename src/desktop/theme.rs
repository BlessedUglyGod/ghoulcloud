use super::*;
fn rgb(n: u32) -> C {
    C::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Palette {
    pub(super) bg: C,
    pub(super) sidebar: C,
    pub(super) card: C,
    pub(super) deep: C,
    pub(super) rim: C,
    pub(super) text: C,
    pub(super) soft: C,
    pub(super) accent: C,
    pub(super) hot: C,
    pub(super) on: C,
    pub(super) glow: C,
    pub(super) paws: C,
    /// Direction of the light on bright buttons: down, or along them for two colors.
    pub(super) tilt: f32,
}
pub(super) fn custom(paint: &ghoulcloud::paint::Paint, seconds: f64, calm: bool) -> Palette {
    let one = !paint.two && paint.motion == ghoulcloud::paint::Motion::Still;
    of_glass(paint.glass(seconds, calm), !one)
}
pub(super) fn of_glass(glass: ghoulcloud::paint::Glass, two: bool) -> Palette {
    let [bg, sidebar, card, deep, rim, text, soft, accent, hot, on, glow, paws] =
        glass.map(|[r, g, b]| C::from_rgb(r, g, b));
    Palette {
        bg,
        sidebar,
        card,
        deep,
        rim,
        text,
        soft,
        accent,
        hot,
        on,
        glow,
        paws,
        tilt: if two { 14. } else { 90. },
    }
}
pub(super) fn palette(theme: Theme) -> Palette {
    let v = match theme {
        Theme::Pink => [
            0x09050D, 0x160D18, 0x241925, 0x491530, 0x984969, 0xFFF1F8, 0xD9AFC9, 0xFFA8D0,
            0xF85A9D, 0x31051D, 0xF63D86,
        ],
        Theme::Blue => [
            0x030910, 0x08141C, 0x162937, 0x153C53, 0x417C9B, 0xEBF8FF, 0xA5CDD8, 0x95EFFF,
            0x3EC7E6, 0x061D24, 0x25B5E4,
        ],
        Theme::Amber => [
            0x100B08, 0x1D1510, 0x2B2018, 0x51351D, 0x986942, 0xFFF0DA, 0xD5B99D, 0xFFCC85,
            0xE6A34C, 0x321A0B, 0xE79348,
        ],
    };
    Palette {
        bg: rgb(v[0]),
        sidebar: rgb(v[1]),
        card: rgb(v[2]),
        deep: rgb(v[3]),
        rim: rgb(v[4]),
        text: rgb(v[5]),
        soft: rgb(v[6]),
        accent: rgb(v[7]),
        hot: rgb(v[8]),
        on: rgb(v[9]),
        glow: rgb(v[10]),
        paws: rgb(v[5]),
        tilt: 90.,
    }
}
pub(super) fn tr(lang: Language, en: &'static str, ru: &'static str) -> &'static str {
    if lang == Language::Russian {
        ru
    } else {
        en
    }
}
/// Messages from the workers are short English phrases. Say the known ones in Russian.
pub(super) fn words(lang: Language, s: &str) -> String {
    if lang != Language::Russian {
        return s.to_owned();
    }
    const KNOWN: [(&str, &str); 72] = [
        (
            "Others cannot hear a file from this PC, the session starts with your next SoundCloud track",
            "Файл с этого ПК другу не слышно, общий сеанс начнётся с твоего следующего трека SoundCloud.",
        ),
        (
            "This part is switched off for now",
            "Эта часть сейчас отключена.",
        ),
        ("This is not there any more", "Этого уже нет."),
        (
            "There is no room for more, delete something first",
            "Больше не помещается, сначала удали что-нибудь.",
        ),
        (
            "One's own rhythm cannot be marked",
            "Свой ритм оценить нельзя.",
        ),
        ("Only its author can do this", "Это может только автор."),
        (
            "Messages between you two are blocked",
            "Переписка с этим человеком заблокирована.",
        ),
        ("This sticker is not there any more", "Этого стикера уже нет."),
        ("This is too large to be sent", "Это слишком большое для отправки."),
        (
            "This file is too long for a round",
            "Этот файл слишком длинный для игры.",
        ),
        (
            "This person has no likes or reposts to show",
            "У этого человека нет открытых лайков и репостов, мешать не с чем.",
        ),
        (
            "Like or repost something first, the station is made from that",
            "Сначала лайкни или репостни что-нибудь, станция собирается из этого.",
        ),
        ("This link leads nowhere", "Эта ссылка никуда не ведёт."),
        (
            "This track cannot be played here",
            "SoundCloud не даёт этот трек другим приложениям.",
        ),
        (
            "SoundCloud did not take this comment",
            "SoundCloud не принял этот комментарий.",
        ),
        (
            "Comments: invalid response",
            "Не удалось прочитать комментарии.",
        ),
        (
            "SoundCloud has no station for this",
            "Для этого у SoundCloud нет станции.",
        ),
        (
            "This session is over or the code is wrong",
            "Сеанс закончился или код неверный.",
        ),
        (
            "Eight people listen there already",
            "Там уже восемь человек, мест нет.",
        ),
        (
            "The common queue is full",
            "Общая очередь заполнена, сначала убери что-нибудь.",
        ),
        (
            "This person is not here any more",
            "Этого человека сейчас нет в сети.",
        ),
        (
            "This track does not play here, the others hear it",
            "Этот трек у тебя не играет, остальные его слышат.",
        ),
        (
            "Listening together needs the sign-in server",
            "Слушать вместе можно только со входом через сервер.",
        ),
        (
            "The file was moved or deleted",
            "файл переместили или удалили",
        ),
        ("Unrecognized audio file", "это не похоже на звуковой файл"),
        ("No sound in this file", "в файле нет звука"),
        ("No playable sound in this file", "в файле нет звука"),
        (
            "Unsupported audio codec",
            "этот формат звука не поддерживается",
        ),
        (
            "This file cannot be rewound.",
            "Этот файл нельзя перемотать.",
        ),
        ("Audio output unavailable", "Нет устройства для звука"),
        ("SoundCloud asks to wait", "SoundCloud просит подождать"),
        (
            "SoundCloud sign-in expired",
            "Вход в SoundCloud истёк, войди заново",
        ),
        ("Could not reach SoundCloud", "Нет связи с SoundCloud"),
        ("App authorization", "SoundCloud не принял ключ"),
        ("SoundCloud API", "Ответ SoundCloud"),
        (
            "SoundCloud does not let apps in from the country of this connection",
            "SoundCloud не пускает приложения из страны, через которую идёт соединение, хотя сам сайт там может работать.",
        ),
        (
            "SoundCloud does not let this network in",
            "SoundCloud не пускает эту сеть. Это не из-за аккаунта и не из-за кода.",
        ),
        ("Token refresh", "Обновление входа"),
        (
            "Token expired; reconnect your registered app.",
            "Вход истёк, подключи ключ заново.",
        ),
        ("Sign-in cancelled.", "Вход отменён."),
        ("Sign-in timed out.", "Время входа вышло, попробуй ещё раз."),
        (
            "SoundCloud authorization declined or rejected.",
            "SoundCloud не дал разрешение на вход.",
        ),
        ("Account authorization", "Вход в аккаунт"),
        (
            "Unable to open the official authorization page",
            "Не удалось открыть страницу входа",
        ),
        (
            "NullCloud local login port 42967 is busy",
            "Порт входа 42967 занят другой программой",
        ),
        (
            "Could not disconnect; revoke GhoulCloud in SoundCloud settings.",
            "Не удалось отозвать доступ, сделай это в настройках SoundCloud.",
        ),
        ("Disconnect returned", "Ответ на выход"),
        (
            "Could not reach the sign-in server",
            "Нет связи с сервером входа. Проверь интернет и попробуй ещё раз.",
        ),
        (
            "An invitation code is needed for the first sign-in",
            "Для первого входа нужен код приглашения.",
        ),
        (
            "This invitation code does not work any more",
            "Этот код приглашения не подходит: он с ошибкой, уже использован или устарел.",
        ),
        (
            "There are no free places on the sign-in server",
            "На сервере входа больше нет мест. Напиши тому, кто тебя пригласил.",
        ),
        (
            "This sign-in is out of date, start again",
            "Этот вход устарел, начни заново.",
        ),
        (
            "The sign-in server answered with an error",
            "Сервер входа ответил ошибкой. Попробуй позже.",
        ),
        ("Sign-in server", "Ответ сервера входа"),
        (
            "Windows did not let the app wait for the browser",
            "Windows не дала приложению дождаться браузера.",
        ),
        ("Profile", "Профиль SoundCloud"),
        (
            "Could not reach GitHub",
            "Нет связи с GitHub, обновление не проверено.",
        ),
        (
            "The update is damaged or not genuine",
            "Обновление повреждено или не от автора, оно не установлено.",
        ),
        (
            "The new version does not start on this PC",
            "Новая версия не запускается на этом ПК, осталась прежняя.",
        ),
        (
            "The program folder cannot be written",
            "Папка программы закрыта для записи, обновить не получилось.",
        ),
        (
            "This build does not update itself",
            "Эта сборка сама не обновляется.",
        ),
        ("Only the owner can do this", "Это может только владелец."),
        (
            "This invitation is gone already",
            "Этого приглашения уже нет.",
        ),
        (
            "Too many invitations, delete some first",
            "Приглашений слишком много, сначала удали лишние.",
        ),
        (
            "The author does not let other apps play this track",
            "автор не разрешил играть этот трек в других приложениях",
        ),
        (
            "SoundCloud gives only a preview of this track to other apps",
            "SoundCloud даёт приложениям только отрывок",
        ),
        (
            "This track is protected and plays only on SoundCloud",
            "трек защищён и играет только на SoundCloud",
        ),
        (
            "SoundCloud sent an unknown stream",
            "SoundCloud прислал звук в незнакомом виде",
        ),
        (
            "Sign in to play SoundCloud tracks",
            "Войди в SoundCloud, чтобы слушать его треки.",
        ),
        ("SoundCloud sound", "Звук SoundCloud"),
        (
            "Windows could not decrypt this profile's credentials.",
            "Windows не смогла расшифровать сохранённый ключ.",
        ),
        (
            "No protected SoundCloud app credentials found.",
            "Сохранённый ключ SoundCloud не найден.",
        ),
    ];
    // The longest match wins, details such as the HTTP code stay.
    KNOWN
        .iter()
        .filter(|(en, _)| s.starts_with(en))
        .max_by_key(|(en, _)| en.len())
        .map_or_else(
            || s.to_owned(),
            |(en, ru)| {
                let rest = &s[en.len()..];
                if rest.starts_with(':') {
                    format!(
                        "{ru}{}",
                        rest.replace("a few minutes", "несколько минут")
                            .replace(" s", " с")
                    )
                } else {
                    (*ru).to_owned()
                }
            },
        )
}
/// 64 by 64 points, made from the picture by scripts/icon.py.
pub(super) fn native_icon() -> egui::IconData {
    egui::IconData {
        rgba: include_bytes!("../../assets/icon/window.rgba").to_vec(),
        width: 64,
        height: 64,
    }
}
/// About an update that waits.
pub(super) fn ready_next(l: Language, version: &str) -> String {
    match l {
        Language::Russian => format!("Версия {version} готова. Включится сама, когда музыка не играет, а окно в фоне."),
        _ => format!("Version {version} is ready. It starts by itself when no music plays and the window is in the background."),
    }
}
