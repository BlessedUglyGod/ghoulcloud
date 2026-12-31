//! Discord Rich Presence without IO: what to show, how to frame it, how often it may be sent.
//! Source: docs.discord.com/developers/topics/rpc and /events/gateway-events (activity object).
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const HANDSHAKE: u32 = 0;
pub const FRAME: u32 = 1;
pub const CLOSE: u32 = 2;
pub const PING: u32 = 3;
pub const PONG: u32 = 4;
pub const MAX_FRAME: usize = 64 * 1024;
/// Your application from the Discord Developer Portal, set while building: GHOULCLOUD_DISCORD_APP.
/// Without it the app never offers the card.
pub const APP_ID: &str = match option_env!("GHOULCLOUD_DISCORD_APP") {
    Some(id) => id,
    None => "",
};

/// Where the button of every card leads: the page people get the app from.
pub const PAGE: &str = "https://blesseduglygod.github.io/ghoul-bus-wiki/#ghoulcloud";

/// Where the cover leads.
pub const SOURCE: &str = "https://github.com/BlessedUglyGod/ghoulcloud";

/// The picture of the app, by address: nothing has to be uploaded to Discord for it.
pub const ICON: &str = "https://blesseduglygod.github.io/ghoul-bus-wiki/assets/nullcloud-cover.png";

/// Off until the listener turns it on. No Discord account data or token is ever stored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub enabled: bool,
    /// Off: friends see that NullCloud plays, without the title and artist.
    pub share_track: bool,
    /// The one question, whether to show the card, was answered.
    pub asked: bool,
    /// The first word of the app's name, "Cloud" comes by itself. Empty: nobody chose one yet.
    /// It stands here because the card on Discord has to know it as well.
    pub word: String,
}
/// Null: the app has no name until the listener gives it one.
pub const NAME: &str = "NullCloud";
pub const WORD_MOST: usize = 20;
/// The card must not look like it came from SoundCloud, however the name is spelled.
pub fn borrowed(word: &str) -> bool {
    let plain = |c: char| {
        let c = match c as u32 {
            n @ 0xFF01..=0xFF5E => char::from_u32(n - 0xFEE0).unwrap_or(c),
            _ => c,
        };
        match c.to_lowercase().next().unwrap_or(c) {
            '0' | 'о' | 'ο' | 'ö' | 'ó' | 'ò' | 'ô' | 'õ' | 'ø' | 'ő' => 'o',
            '5' | '$' | 'ѕ' | 'ś' | 'š' | 'ş' => 's',
            '1' | '|' | '!' | 'і' | 'ӏ' | 'ı' | 'i' | 'ł' => 'l',
            'с' | 'ϲ' | '(' | 'ç' | 'ć' | 'č' => 'c',
            'ü' | 'ú' | 'ù' | 'û' | 'υ' | 'ս' | 'v' => 'u',
            'ñ' | 'ń' | 'ո' | 'п' => 'n',
            'ԁ' | 'ď' | 'đ' => 'd',
            c => c,
        }
    };
    let latin: String = word
        .chars()
        .map(plain)
        .filter(|c| c.is_alphanumeric())
        .collect();
    let mut once: Vec<char> = latin.chars().collect();
    once.dedup();
    let once: String = once.into_iter().collect();
    let low = word.to_lowercase();
    let mut russian: Vec<char> = low.chars().filter(|c| c.is_alphabetic()).collect();
    russian.dedup();
    let mut russian: String = russian.into_iter().collect();
    for (said, meant) in [
        ("саунд", "sound"),
        ("саун", "sound"),
        ("соунд", "sound"),
        ("клауд", "cloud"),
        ("клоуд", "cloud"),
        ("клаут", "cloud"),
    ] {
        russian = russian.replace(said, meant);
    }
    russian.contains("soundcloud")
        || ["soundcloud", "soundcld", "sndcld", "sndcloud"]
            .iter()
            .any(|w| once.contains(w))
}
/// "Night" and "Night cloud" are both NightCloud.
pub fn named(word: &str) -> String {
    let word: String = word.chars().filter(|c| !c.is_control()).collect();
    let mut word = word.trim();
    for end in ["cloud", "клауд"] {
        let from = word.char_indices().rev().nth(4).map(|(i, _)| i);
        if let Some(i) = from.filter(|i| word[*i..].to_lowercase() == end) {
            word = word[..i].trim_end();
        }
    }
    let word: String = word.chars().take(WORD_MOST).collect();
    let word = word.trim();
    // Signs without a shape would leave an empty place.
    if !word
        .chars()
        .any(|c| c.is_alphanumeric() || c as u32 > 0x2190)
    {
        return NAME.into();
    }
    let gap = if word.contains(' ') { " " } else { "" };
    format!("{word}{gap}Cloud")
}
impl Prefs {
    /// What the app is called on this PC and on the card.
    pub fn name(&self) -> String {
        let name = named(&self.word);
        if borrowed(&name) {
            NAME.into()
        } else {
            name
        }
    }
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            enabled: false,
            share_track: true,
            asked: false,
            word: String::new(),
        }
    }
}
/// What the deck is really playing. Paused or stopped is `None` for the service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playing {
    pub title: String,
    pub artist: String,
    /// Only a public https picture can be shown. Pictures inside local files stay on this PC.
    pub cover_url: Option<String>,
    /// The page of the track on SoundCloud.
    pub link: Option<String>,
    /// Unix milliseconds at which position zero would have been.
    pub started_ms: u64,
    pub length_ms: Option<u64>,
}

/// Discord wants 2 to 128 characters.
fn line(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let mut out: String = s.chars().take(120).collect();
    if out.chars().count() < 2 {
        out.push('\u{200b}');
    }
    Some(out)
}

/// An open session: the card then carries an invitation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
    pub code: String,
    pub members: usize,
}
/// Places in a session, as the server has it.
const PLACES: usize = 8;
/// Discord refuses invitations and buttons on one card. While a session is open the invitation
/// goes first, and the link moves to the title and the cover.
pub fn room_activity(now: Option<&Playing>, room: &Room, prefs: &Prefs, russian: bool) -> Value {
    let mut a = match now {
        Some(n) => activity(n, prefs, russian),
        None => json!({
            "name": prefs.name(),
            "type": 2,
            "instance": false,
            "assets": { "large_image": ICON, "large_text": prefs.name() },
        }),
    };
    // The number of people stands behind the second line, so that one says what they do. Discord
    // itself writes "Playing" above, see below.
    let track = now.filter(|_| prefs.share_track).and_then(|n| {
        let by = n.artist.trim();
        let gap = if by.is_empty() { "" } else { " · " };
        line(&format!("{}{gap}{by}", n.title.trim()))
    });
    a["details"] = json!(track.unwrap_or_else(|| prefs.name()));
    a["state"] = json!(if russian {
        "Слушаем вместе"
    } else {
        "Listening together"
    });
    if let Some(all) = a.as_object_mut() {
        all.remove("buttons");
    }
    // Without a track the first line is the name of the app.
    if a.get("details_url").is_none() {
        a["details_url"] = json!(SOURCE);
    }
    a["assets"]["large_url"] = json!(SOURCE);
    // The label of the group must not give the code away.
    use sha2::Digest;
    let id: String = sha2::Sha256::digest(&room.code)[..12]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    // Discord offers invitations only for something that is played, not listened to.
    a["type"] = json!(0);
    // Privacy 1: friends may join from the profile as well, without asking first.
    let size = [room.members.clamp(1, PLACES), PLACES];
    a["party"] = json!({ "id": id, "size": size, "privacy": 1 });
    a["secrets"] = json!({ "join": room.code });
    // On a phone Discord then opens our page, which says what is needed.
    a["supported_platforms"] = json!(["desktop", "ios", "android"]);
    a
}
pub fn subscribe() -> Value {
    json!({ "cmd": "SUBSCRIBE", "evt": "ACTIVITY_JOIN", "args": {}, "nonce": "ghoulcloud-join" })
}
/// Somebody accepted an invitation in Discord. The inner value is the code, when it looks like one.
pub fn joining(op: u32, body: &[u8]) -> Option<Option<String>> {
    if op != FRAME {
        return None;
    }
    let v: Value = serde_json::from_slice(body).ok()?;
    (v["evt"] == "ACTIVITY_JOIN" && v["cmd"] == "DISPATCH").then(|| {
        v["data"]["secret"]
            .as_str()
            .filter(|s| s.len() == 8 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
            .map(str::to_owned)
    })
}
pub fn activity(now: &Playing, prefs: &Prefs, russian: bool) -> Value {
    let mut a = json!({
        "name": prefs.name(),
        "type": 2, // Listening
        "status_display_type": 0, // "Listening to NullCloud" in the member list
        "instance": false,
        "assets": { "large_image": ICON, "large_text": prefs.name() },
    });
    let mut time = json!({ "start": now.started_ms });
    if let Some(len) = now.length_ms.filter(|n| *n > 0) {
        time["end"] = json!(now.started_ms + len);
    }
    a["timestamps"] = time;
    if prefs.share_track {
        if let Some(t) = line(&now.title) {
            a["details"] = json!(t);
            let link = now.link.as_deref();
            let link = link.and_then(crate::catalog::official_track_url);
            a["details_url"] = json!(link.map_or(SOURCE.into(), |u| u.to_string()));
        }
        if let Some(t) = line(&now.artist) {
            a["state"] = json!(t);
        }
        if let Some(url) = now
            .cover_url
            .as_deref()
            .and_then(crate::catalog::official_artwork_url)
        {
            // The address in the answer is a small picture, the same place has a larger one.
            a["assets"]["large_image"] = json!(url.as_str().replace("-large.", "-t500x500."));
        }
    }
    a["assets"]["large_url"] = json!(SOURCE);
    let label = if russian {
        "Скачать NullCloud"
    } else {
        "Get NullCloud"
    };
    a["buttons"] = json!([{ "label": label, "url": PAGE }]);
    a
}
/// While the rhythm game is open, also in its pauses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Round {
    pub title: String,
    pub artist: String,
    pub cover_url: Option<String>,
    pub link: Option<String>,
    pub started_ms: u64,
    /// Points and the place in the world, when there are any.
    pub rank: Option<String>,
}
pub fn round_activity(r: &Round, prefs: &Prefs, russian: bool) -> Value {
    let song = Playing {
        title: r.title.clone(),
        artist: r.artist.clone(),
        cover_url: r.cover_url.clone(),
        link: r.link.clone(),
        started_ms: r.started_ms,
        length_ms: None,
    };
    let mut a = activity(&song, prefs, russian);
    a["type"] = json!(0);
    a["details"] = json!(if russian {
        "Тыкает лапкой по кружочкам"
    } else {
        "Tapping circles with a paw"
    });
    let title = r.title.trim();
    let parts = [prefs.share_track.then_some(title), r.rank.as_deref()];
    let parts: Vec<&str> = parts
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect();
    if let Some(all) = a.as_object_mut() {
        all.remove("state");
    }
    if let Some(text) = line(&parts.join(" · ")) {
        a["state"] = json!(text);
    }
    a
}
pub fn set_activity(pid: u32, nonce: u64, activity: Option<&Value>) -> Value {
    json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": pid, "activity": activity },
        "nonce": format!("ghoulcloud-{nonce}"),
    })
}
pub fn handshake(app_id: &str) -> Value {
    json!({ "v": 1, "client_id": app_id })
}
pub fn frame(op: u32, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    out
}
/// Operation and body length. A length above the limit is refused, not allocated.
pub fn header(raw: [u8; 8]) -> Option<(u32, usize)> {
    let op = u32::from_le_bytes(raw[..4].try_into().ok()?);
    let len = u32::from_le_bytes(raw[4..].try_into().ok()?) as usize;
    (op <= PONG && len <= MAX_FRAME).then_some((op, len))
}
/// An answer with evt ERROR, or a CLOSE body, carries the reason in plain words.
pub fn refusal(op: u32, body: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let from = if op == CLOSE {
        &v
    } else if v["evt"] == "ERROR" {
        &v["data"]
    } else {
        return None;
    };
    Some(format!(
        "{} ({})",
        from["message"].as_str().unwrap_or("refused"),
        from["code"]
    ))
}

/// Discord accepts five updates in twenty seconds. One every four seconds never reaches that.
#[derive(Default)]
pub struct Pace(Option<Instant>);
impl Pace {
    pub const GAP: Duration = Duration::from_secs(4);
    pub fn wait(&self, now: Instant) -> Duration {
        self.0.map_or(Duration::ZERO, |t| {
            (t + Self::GAP).saturating_duration_since(now)
        })
    }
    pub fn sent(&mut self, now: Instant) {
        self.0 = Some(now);
    }
}
/// 5, 10, 20, 40, then every 60 seconds while Discord is closed.
pub fn retry_after(failures: u32) -> Duration {
    Duration::from_secs((5u64 << failures.min(4)).min(60))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song() -> Playing {
        Playing {
            title: "Night bus".into(),
            artist: "Fixture".into(),
            cover_url: None,
            link: Some("https://soundcloud.com/fixture/night-bus".into()),
            started_ms: 1_000_000,
            length_ms: Some(90_000),
        }
    }
    #[test]
    fn listening_card_has_a_time_bar() {
        let a = activity(&song(), &Prefs::default(), false);
        assert_eq!(a["type"], 2);
        assert_eq!(a["details"], "Night bus");
        assert_eq!(a["state"], "Fixture");
        assert_eq!(a["timestamps"]["start"], 1_000_000);
        assert_eq!(a["timestamps"]["end"], 1_090_000);
        assert_eq!(a["buttons"].as_array().unwrap().len(), 1);
        assert_eq!(a["buttons"][0]["url"], PAGE);
    }
    #[test]
    fn the_game_has_a_card_of_its_own() {
        let mut r = Round {
            title: "Night bus".into(),
            artist: "Fixture".into(),
            cover_url: None,
            link: None,
            started_ms: 5,
            rank: None,
        };
        let mut p = Prefs::default();
        let a = round_activity(&r, &p, true);
        assert_eq!((&a["type"], &a["state"]), (&json!(0), &json!("Night bus")));
        assert_eq!(a["details"], "Тыкает лапкой по кружочкам");
        assert!(a["timestamps"].get("end").is_none());
        r.rank = Some("#3".into());
        assert_eq!(round_activity(&r, &p, true)["state"], "Night bus · #3");
        p.share_track = false;
        let a = round_activity(&r, &p, true).to_string();
        assert!(!a.contains("Night") && !a.contains("Fixture"), "{a}");
    }
    #[test]
    fn the_first_word_is_the_listeners_own() {
        let name = |w: &str| {
            let p = Prefs {
                word: w.into(),
                ..Prefs::default()
            };
            activity(&song(), &p, false)["name"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        assert_eq!(name(""), NAME);
        assert_eq!(name("  Night "), "NightCloud");
        assert_eq!(name("Night cloud"), "NightCloud");
        assert_eq!(name("My own"), "My own Cloud");
        assert_eq!(name("Ночь"), "НочьCloud");
        assert_eq!(name("cloud"), NAME);
        assert_eq!(name("7"), "7Cloud");
        for theirs in ["Sound", "Саунд", "s0und", "S o u n d", "snd"] {
            assert_eq!(name(theirs), NAME, "{theirs}");
        }
        assert_eq!(name("\u{200b}"), NAME);
        assert_eq!(name(&"x".repeat(99)).len(), WORD_MOST + 5);
        for bad in [
            "SoundCloud",
            "sound cloud",
            "S0UND-CL0UD",
            "Sоundсlоud",
            "my soundcloud!",
            "ｓｏｕｎｄｃｌｏｕｄ",
            "soundd cloudd",
            "$ound(loud",
            "S.o.u.n.d.C.l.o.u.d",
            "Саундклауд",
            "саунд клауд",
            "sound\u{200b}cloud",
            "SoundCIoud",
        ] {
            assert_eq!(name(bad), NAME, "{bad}");
        }
        let p = Prefs {
            word: "Z".into(),
            ..Prefs::default()
        };
        let room = Room {
            code: "ABCDEFGH".into(),
            members: 1,
        };
        assert_eq!(room_activity(None, &room, &p, false)["name"], "ZCloud");
    }
    #[test]
    fn a_session_invites_instead_of_buttons() {
        let room = Room {
            code: "ABCDEFGH".into(),
            members: 2,
        };
        let mut p = Prefs::default();
        let a = room_activity(Some(&song()), &room, &p, true);
        assert!(a.get("buttons").is_none(), "Discord refuses both");
        assert_eq!(a["secrets"]["join"], "ABCDEFGH");
        assert_eq!(a["party"]["size"], json!([2, 8]));
        assert!(!a["party"].to_string().contains("ABCDEFGH"));
        assert_eq!(a["details_url"], "https://soundcloud.com/fixture/night-bus");
        assert_eq!(a["assets"]["large_url"], SOURCE);
        let empty = room_activity(None, &room, &p, true);
        assert_eq!(empty["details_url"], SOURCE);
        let mut now = song();
        now.cover_url = Some("https://i1.sndcdn.com/art.jpg".into());
        let a = room_activity(Some(&now), &room, &p, true);
        // Discord keeps this picture on the invitation, whatever plays later.
        assert_eq!(a["assets"]["large_image"], "https://i1.sndcdn.com/art.jpg");
        p.share_track = false;
        let a = room_activity(Some(&song()), &room, &p, true);
        assert!(!a.to_string().contains("Night bus"));
        assert_eq!(a["details"], "NullCloud");
        p.share_track = true;
        let a = room_activity(Some(&song()), &room, &p, true);
        assert_eq!(
            (&a["details"], &a["state"]),
            (&json!("Night bus · Fixture"), &json!("Слушаем вместе"))
        );
        let a = room_activity(None, &room, &p, false);
        assert_eq!(
            (&a["details"], &a["state"]),
            (&json!("NullCloud"), &json!("Listening together"))
        );
        assert_eq!(
            (a["type"].as_i64(), a["party"]["privacy"].as_i64()),
            (Some(0), Some(1))
        );
    }
    #[test]
    fn an_accepted_invitation() {
        let ev = |s: &str| {
            format!(r#"{{"cmd":"DISPATCH","evt":"ACTIVITY_JOIN","data":{{"secret":"{s}"}}}}"#)
        };
        assert_eq!(
            joining(FRAME, ev("ABCDEFGH").as_bytes()),
            Some(Some("ABCDEFGH".into()))
        );
        assert_eq!(joining(FRAME, ev("../x").as_bytes()), Some(None));
        let answer = br#"{"cmd":"SUBSCRIBE","evt":null,"data":{"evt":"ACTIVITY_JOIN"}}"#;
        assert_eq!(joining(FRAME, answer), None);
    }
    #[test]
    fn private_mode_hides_the_track() {
        let mut now = song();
        now.cover_url = Some("https://i1.sndcdn.com/art.jpg".into());
        let p = Prefs {
            share_track: false,
            ..Prefs::default()
        };
        let text = activity(&now, &p, false).to_string();
        for secret in ["Night bus", "Fixture", "sndcdn", "night-bus"] {
            assert!(!text.contains(secret), "{secret}");
        }
    }
    #[test]
    fn only_official_https_artwork() {
        let mut now = song();
        now.cover_url = Some("file:///C:/me/cover.png".into());
        let a = activity(&now, &Prefs::default(), false);
        assert_eq!(a["assets"]["large_image"], ICON);
    }
    #[test]
    fn unknown_length_and_short_or_long_words() {
        let mut now = song();
        now.length_ms = None;
        now.title = "Ы".into();
        now.artist = "я".repeat(400);
        let a = activity(&now, &Prefs::default(), true);
        assert!(a["timestamps"].get("end").is_none());
        assert_eq!(a["details"].as_str().unwrap().chars().count(), 2);
        assert_eq!(a["state"].as_str().unwrap().chars().count(), 120);
    }
    #[test]
    fn frames_round_trip_and_reject_nonsense() {
        let body = handshake("123456789012345678").to_string();
        let raw = frame(HANDSHAKE, body.as_bytes());
        assert_eq!(header(raw[..8].try_into().unwrap()), Some((0, body.len())));
        assert_eq!(header([1, 0, 0, 0, 255, 255, 255, 255]), None);
        assert_eq!(header([9, 0, 0, 0, 1, 0, 0, 0]), None);
        let clear = set_activity(7, 1, None);
        assert!(clear["args"]["activity"].is_null());
        assert_eq!(clear["args"]["pid"], 7);
    }
    #[test]
    fn refusals_are_readable() {
        assert_eq!(
            refusal(CLOSE, br#"{"code":4000,"message":"Invalid Client ID"}"#).unwrap(),
            "Invalid Client ID (4000)"
        );
        let e = br#"{"evt":"ERROR","data":{"code":4002,"message":"bad"}}"#;
        assert_eq!(refusal(FRAME, e).unwrap(), "bad (4002)");
        assert!(refusal(FRAME, br#"{"evt":null,"data":{}}"#).is_none());
    }
    #[test]
    fn one_application_for_everybody() {
        let old: Prefs =
            serde_json::from_str(r#"{"enabled":true,"share_track":true,"app_id":"1","link":"https://a.example/","label":"x"}"#)
                .unwrap();
        assert!(
            old.enabled,
            "older settings load, a number or a button of one's own no longer matters"
        );
        assert!(!Prefs::default().enabled && !Prefs::default().asked);
    }
    #[test]
    fn pace() {
        let t = Instant::now();
        let mut pace = Pace::default();
        assert_eq!(pace.wait(t), Duration::ZERO);
        pace.sent(t);
        assert_eq!(
            pace.wait(t + Duration::from_secs(1)),
            Duration::from_secs(3)
        );
        assert_eq!(pace.wait(t + Duration::from_secs(9)), Duration::ZERO);
        assert_eq!(retry_after(0).as_secs(), 5);
        assert_eq!(retry_after(99).as_secs(), 60);
    }
}
