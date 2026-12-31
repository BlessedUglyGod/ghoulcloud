//! Sign-in through the NullCloud server, without IO: its address, the browser's return to this PC,
//! and the server's short error codes. The server is in server/core.mjs.
use serde::Deserialize;
use url::Url;

/// service.json next to the program. Only a public address, never a secret.
#[derive(Deserialize)]
struct Config {
    server: String,
}
/// `test` allows a server on this PC without https. Only a test profile may ask for it.
pub fn server_address(json: &str, test: bool) -> Option<Url> {
    let c: Config = serde_json::from_str(json).ok()?;
    let u = Url::parse(c.server.trim()).ok()?;
    let here = u.scheme() == "http" && u.host_str() == Some("127.0.0.1");
    let safe = u.scheme() == "https" && u.host_str().is_some_and(|h| h.contains('.'));
    (u.username().is_empty()
        && u.password().is_none()
        && u.query().is_none()
        && u.fragment().is_none()
        && u.path() == "/"
        && (safe || here && test))
        .then_some(u)
}
/// Invitations are pasted from messengers: forgive spaces, quotes and line breaks around them.
pub fn invite(raw: &str) -> Option<String> {
    let s: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '"' | '«' | '»' | '`' | '\'' | '\u{200b}'))
        .collect();
    ((8..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    .then_some(s)
}

/// One invitation as the owner sees it. Times are Unix milliseconds of the server's clock.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Invite {
    pub id: String,
    pub code: Option<String>,
    pub label: String,
    pub left: u32,
    pub until: u64,
    pub joined: u32,
    pub owner: bool,
}
impl Invite {
    pub fn ended(&self, now: u64) -> bool {
        self.left == 0 || self.until <= now
    }
    /// Whole days, a started one counts.
    pub fn days_left(&self, now: u64) -> u32 {
        self.until.saturating_sub(now).div_ceil(86_400_000) as u32
    }
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Invites {
    pub users: u32,
    pub max_users: u32,
    pub now: u64,
    pub invites: Vec<Invite>,
    /// Only in the answer to a new one.
    pub invite: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    List,
    Create {
        label: String,
        uses: u32,
        days: u32,
    },
    Edit {
        id: String,
        label: String,
        left: u32,
        days: Option<u32>,
    },
    Remove {
        id: String,
        people: bool,
    },
}
#[derive(Debug, PartialEq, Eq)]
pub enum Return {
    Ticket(String),
    Refused(String),
}
/// The browser comes back to a port that only this sign-in listens on. Accept exactly one shape.
pub fn browser_return(header: &str, port: u16, login: &str) -> Option<Return> {
    if header.len() > 16384 || !header.ends_with("\r\n\r\n") {
        return None;
    }
    let mut lines = header.split("\r\n");
    let mut first = lines.next()?.split_ascii_whitespace();
    let (method, target, version) = (first.next()?, first.next()?, first.next()?);
    if method != "GET"
        || !target.starts_with("/callback?")
        || !matches!(version, "HTTP/1.1" | "HTTP/1.0")
        || first.next().is_some()
    {
        return None;
    }
    let mut hosts = lines.filter_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.eq_ignore_ascii_case("host").then(|| v.trim().to_owned())
    });
    let own = format!("127.0.0.1:{port}");
    if hosts.next()? != own || hosts.next().is_some() {
        return None;
    }
    let url = Url::parse(&format!("http://{own}{target}")).ok()?;
    let one = |name: &str| {
        let mut all = url.query_pairs().filter(|(k, _)| k == name);
        let v = all.next()?.1.into_owned();
        all.next().is_none().then_some(v)
    };
    if one("login")? != login {
        return None;
    }
    let word = |s: &String| {
        (1..=128).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    if let Some(t) = one("ticket").filter(word) {
        return Some(Return::Ticket(t));
    }
    Some(Return::Refused(one("error").filter(word)?))
}

pub const EXPIRED: &str = "SoundCloud sign-in expired";
/// Server codes in the app's own words. The window translates them.
pub fn explain(code: &str, wait: Option<u64>) -> String {
    match code {
        "sign_in_again" => EXPIRED.into(),
        "invite_needed" => "An invitation code is needed for the first sign-in".into(),
        "invite_invalid" => "This invitation code does not work any more".into(),
        "full" => "There are no free places on the sign-in server".into(),
        "not_allowed" => "Only the owner can do this".into(),
        "not_found" => "This invitation is gone already".into(),
        "too_many" => "Too many invitations, delete some first".into(),
        "no_session" => "This session is over or the code is wrong".into(),
        "session_full" => "Eight people listen there already".into(),
        "queue_full" => "The common queue is full".into(),
        "not_here" => "This person is not here any more".into(),
        "gone" => "This is not there any more".into(),
        "club_full" => "There is no room for more, delete something first".into(),
        "own_map" => "One's own rhythm cannot be marked".into(),
        "not_your_own" => "Only its author can do this".into(),
        "switched_off" => "This part is switched off for now".into(),
        "blocked" => "Messages between you two are blocked".into(),
        "no_sticker" => "This sticker is not there any more".into(),
        "too_large" => "This is too large to be sent".into(),
        "declined" => "SoundCloud authorization declined or rejected.".into(),
        "unknown_sign_in" | "not_yours" => "This sign-in is out of date, start again".into(),
        "provider_unreachable" | "provider_error" => "Could not reach SoundCloud".into(),
        "slow_down" | "provider_busy" | "try_later" => match wait {
            Some(n) => format!("SoundCloud asks to wait: {n} s"),
            None => "SoundCloud asks to wait: a few minutes".into(),
        },
        _ => "The sign-in server answered with an error".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_plain_https_address() {
        let j = |s: &str| format!(r#"{{"server":"{s}"}}"#);
        assert!(server_address(&j("https://ghoulcloud.example.workers.dev"), false).is_some());
        for bad in [
            "http://ghoulcloud.example.com",
            "https://user:pass@a.example",
            "https://a.example/path",
            "https://a.example/?x=1",
            "https://localhost",
            "http://127.0.0.1:9000",
            "",
        ] {
            assert!(server_address(&j(bad), false).is_none(), "{bad}");
        }
        assert!(server_address(&j("http://127.0.0.1:9000"), true).is_some());
        assert!(server_address(&j("http://127.0.0.1.evil.test"), true).is_none());
        assert!(server_address("{}", true).is_none());
    }
    #[test]
    fn the_owner_list_reads_old_and_new_rows() {
        let v: Invites = serde_json::from_str(
            r#"{"users":2,"maxUsers":25,"sessions":1,"now":1000,"invites":[
            {"id":"a","label":"","left":1,"until":86401001,"made":0,"joined":0,"active":0,"owner":false,"code":null},
            {"id":"b","label":"x","left":0,"until":99999999,"made":5,"joined":1,"active":1,"owner":true,"code":"abc"}]}"#,
        )
        .unwrap();
        assert_eq!((v.max_users, v.invites.len(), v.invite), (25, 2, None));
        assert!(!v.invites[0].ended(v.now) && v.invites[1].ended(v.now));
        assert_eq!(v.invites[0].days_left(v.now), 2);
        assert_eq!(v.invites[0].days_left(99_999_999), 0);
    }
    #[test]
    fn invitations_from_a_messenger() {
        assert_eq!(invite(" «AbC-123_xyz»\n").as_deref(), Some("AbC-123_xyz"));
        assert!(invite("short").is_none());
        assert!(invite("two words are fine").is_some());
        assert!(invite("нет-такого-кода").is_none());
    }
    #[test]
    fn return_to_this_pc() {
        let ok = "GET /callback?login=L1&ticket=T-1 HTTP/1.1\r\nHost: 127.0.0.1:50123\r\n\r\n";
        assert_eq!(
            browser_return(ok, 50123, "L1"),
            Some(Return::Ticket("T-1".into()))
        );
        let no = ok.replace("ticket=T-1", "error=invite_needed");
        assert_eq!(
            browser_return(&no, 50123, "L1"),
            Some(Return::Refused("invite_needed".into()))
        );
        for bad in [
            ok.replace("GET", "POST"),
            ok.replace("login=L1", "login=L2"),
            ok.replace("login=L1", "login=L1&login=L1"),
            ok.replace("ticket=T-1", "ticket=T-1&ticket=T-2"),
            ok.replace("ticket=T-1", "ticket=%3Cb%3E"),
            ok.replace("127.0.0.1:50123", "evil.test"),
            ok.replace("Host:", "Host: evil.test\r\nHost:"),
            ok.replace("/callback?", "/other?"),
            ok.replace("\r\n\r\n", "\r\n"),
        ] {
            assert_eq!(browser_return(&bad, 50123, "L1"), None, "{bad}");
        }
        assert_eq!(browser_return(ok, 50124, "L1"), None);
    }
    #[test]
    fn unknown_codes_still_say_something() {
        assert_eq!(explain("sign_in_again", None), EXPIRED);
        assert!(explain("provider_busy", Some(17)).ends_with("17 s"));
        assert!(!explain("something_new", None).is_empty());
    }
}
