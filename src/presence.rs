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

/// Where the first button of every card leads: the page people get the app from.
pub const PAGE: &str = "https://blesseduglygod.github.io/ghoul-bus-wiki/#ghoulcloud";

/// Off until the listener turns it on. No Discord account data or token is ever stored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub enabled: bool,
    /// Off: friends see that GhoulCloud plays, without the title and artist.
    pub share_track: bool,
    /// The listener's own second button. Empty: only the first one. Discord takes no more than two.
    pub link: String,
    pub label: String,
    /// The one question, whether to show the card, was answered.
    pub asked: bool,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            enabled: false,
            share_track: true,
            link: String::new(),
            label: String::new(),
            asked: false,
        }
    }
}
impl Prefs {
    pub fn link(&self) -> Option<String> {
        let url = url::Url::parse(self.link.trim()).ok()?;
        (url.scheme() == "https"
            && url.host_str().is_some_and(|h| h.contains('.'))
            && url.username().is_empty()
            && url.password().is_none()
            && url.as_str().len() <= 512)
            .then(|| url.to_string())
    }
}

/// Characters on a button.
pub const LABEL: usize = 32;

/// What the deck is really playing. Paused or stopped is `None` for the service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playing {
    pub title: String,
    pub artist: String,
    /// Only a public https picture can be shown. Pictures inside local files stay on this PC.
    pub cover_url: Option<String>,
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
/// goes first, and the two links move to the lines and the cover.
pub fn room_activity(now: Option<&Playing>, room: &Room, prefs: &Prefs, russian: bool) -> Value {
    let mut a = match now {
        Some(n) => activity(n, prefs, russian),
        None => json!({
            "type": 2,
            "instance": false,
            "assets": { "large_image": "ghoulcloud", "large_text": "GhoulCloud" },
        }),
    };
    if a.get("details").is_none() {
        let word = if russian {
            "Слушаем вместе"
        } else {
            "Listening together"
        };
        a["details"] = json!(word);
    }
    if let Some(all) = a.as_object_mut() {
        all.remove("buttons");
    }
    a["details_url"] = json!(PAGE);
    a["assets"]["large_url"] = json!(PAGE);
    if let (Some(url), true) = (prefs.link(), a.get("state").is_some()) {
        a["state_url"] = json!(url);
    }
    // The label of the group must not give the code away.
    use sha2::Digest;
    let id: String = sha2::Sha256::digest(&room.code)[..12]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    a["party"] = json!({ "id": id, "size": [room.members.clamp(1, PLACES), PLACES] });
    a["secrets"] = json!({ "join": room.code });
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
        "type": 2, // Listening
        "status_display_type": 0, // "Listening to GhoulCloud" in the member list
        "instance": false,
        "assets": { "large_image": "ghoulcloud", "large_text": "GhoulCloud" },
    });
    let mut time = json!({ "start": now.started_ms });
    if let Some(len) = now.length_ms.filter(|n| *n > 0) {
        time["end"] = json!(now.started_ms + len);
    }
    a["timestamps"] = time;
    if prefs.share_track {
        if let Some(t) = line(&now.title) {
            a["details"] = json!(t);
        }
        if let Some(t) = line(&now.artist) {
            a["state"] = json!(t);
        }
        if let Some(url) = now
            .cover_url
            .as_deref()
            .and_then(crate::catalog::official_artwork_url)
        {
            a["assets"]["large_image"] = json!(url.as_str());
        }
    }
    let word = |ru: &str, en: &str| if russian { ru } else { en }.to_owned();
    let mut buttons =
        vec![json!({ "label": word("Скачать GhoulCloud", "Get GhoulCloud"), "url": PAGE })];
    if let Some(url) = prefs.link() {
        let own: String = prefs.label.trim().chars().take(LABEL).collect();
        let label = if own.is_empty() {
            word("Открыть ссылку", "Open link")
        } else {
            own
        };
        buttons.push(json!({ "label": label, "url": url }));
    }
    a["buttons"] = json!(buttons);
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
    fn a_session_invites_instead_of_buttons() {
        let room = Room {
            code: "ABCDEFGH".into(),
            members: 2,
        };
        let mut p = Prefs {
            link: "https://a.example/x".into(),
            ..Prefs::default()
        };
        let a = room_activity(Some(&song()), &room, &p, true);
        assert!(a.get("buttons").is_none(), "Discord refuses both");
        assert_eq!(a["secrets"]["join"], "ABCDEFGH");
        assert_eq!(a["party"]["size"], json!([2, 8]));
        assert!(!a["party"].to_string().contains("ABCDEFGH"));
        assert_eq!(
            (&a["details_url"], &a["state_url"]),
            (&json!(PAGE), &json!("https://a.example/x"))
        );
        p.share_track = false;
        let a = room_activity(Some(&song()), &room, &p, true);
        assert!(!a.to_string().contains("Night bus") && a.get("state_url").is_none());
        let a = room_activity(None, &room, &p, false);
        assert_eq!(a["details"], "Listening together");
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
        for secret in ["Night bus", "Fixture", "sndcdn"] {
            assert!(!text.contains(secret), "{secret}");
        }
    }
    #[test]
    fn only_official_https_artwork_and_links() {
        let mut now = song();
        now.cover_url = Some("file:///C:/me/cover.png".into());
        let a = activity(&now, &Prefs::default(), false);
        assert_eq!(a["assets"]["large_image"], "ghoulcloud");
        let mut p = Prefs::default();
        for bad in [
            "",
            "http://a.example/x",
            "javascript:1",
            "https://u:p@a.example/",
            "https://localhost/",
        ] {
            p.link = bad.into();
            assert!(p.link().is_none(), "{bad}");
        }
        p.link = "https://a.example/ghoulcloud".into();
        let a = activity(&now, &p, true);
        assert_eq!(a["buttons"][0]["url"], PAGE, "the first one never changes");
        assert_eq!(a["buttons"][1]["url"], "https://a.example/ghoulcloud");
        assert_eq!(a["buttons"][1]["label"], "Открыть ссылку");
        p.label = format!("  {}", "Ы".repeat(50));
        let a = activity(&now, &p, true);
        assert_eq!(a["buttons"][1]["label"], "Ы".repeat(LABEL));
        assert_eq!(a["buttons"].as_array().unwrap().len(), 2);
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
            serde_json::from_str(r#"{"enabled":true,"share_track":true,"app_id":"1","link":""}"#)
                .unwrap();
        assert!(
            old.enabled,
            "0.7.0 settings load, a typed number no longer matters"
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
