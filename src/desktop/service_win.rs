//! Talking to the NullCloud sign-in server. No secret of ours is involved on this side.
use super::*;
use ghoulcloud::service::{self, Return};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone)]
pub struct Server(pub Url);
/// The address comes with the program. A test profile brings its own.
fn config() -> Option<String> {
    let place = match credentials::other_profile() {
        Some(p) => p,
        None => std::env::current_exe().ok()?.parent()?.to_path_buf(),
    };
    std::fs::read_to_string(place.join("service.json")).ok()
}
pub fn server() -> Option<Server> {
    let test = credentials::other_profile();
    service::server_address(&config()?, test.is_some()).map(Server)
}
#[derive(Deserialize)]
struct Problem {
    error: String,
}
#[derive(Deserialize)]
struct Login {
    login: String,
    url: String,
}
#[derive(Deserialize)]
struct Opened {
    session: String,
}
#[derive(Deserialize)]
struct Access {
    access_token: String,
    expires_in: u64,
    #[serde(default)]
    owner: bool,
}
fn unreachable() -> String {
    "Could not reach the sign-in server".into()
}
impl Server {
    fn at(&self, path: &str) -> Result<Url, String> {
        self.0.join(path).map_err(|_| unreachable())
    }
    pub fn page(&self, path: &str) -> Option<String> {
        self.at(path).ok().map(|u| u.to_string())
    }
    fn answer<T: serde::de::DeserializeOwned>(res: Response) -> Result<T, String> {
        if res.status().is_success() {
            return decode_json(res, "Sign-in server");
        }
        let wait = res
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok());
        let code = decode_json::<Problem>(res, "Sign-in server")
            .map(|p| p.error)
            .unwrap_or_default();
        Err(service::explain(&code, wait))
    }
    /// A fresh access token of the listener who owns this session.
    /// `refused` is one that SoundCloud took back before its time.
    pub fn token(
        &self,
        session: &str,
        refused: Option<&str>,
    ) -> Result<(String, u64, bool), String> {
        let res = client()?
            .post(self.at("/v1/token")?)
            .bearer_auth(session)
            .json(&serde_json::json!({ "refused": refused.map(ghoulcloud::oauth::pkce_challenge) }))
            .send()
            .map_err(|_| unreachable())?;
        let a: Access = Self::answer(res)?;
        Ok((a.access_token, a.expires_in, a.owner))
    }
    /// The server checks on every call that this session belongs to the owner.
    pub fn invites(
        &self,
        session: &str,
        change: &service::Change,
    ) -> Result<service::Invites, String> {
        use service::Change::*;
        let at = self.at("/v1/admin/invites")?;
        let http = client()?;
        let call = match change {
            List => http.get(self.at("/v1/admin")?),
            Create { label, uses, days } => http
                .post(at)
                .json(&serde_json::json!({ "label": label, "uses": uses, "days": days })),
            Edit {
                id,
                label,
                left,
                days,
            } => {
                let mut body = serde_json::json!({ "id": id, "label": label, "left": left });
                if let Some(d) = days {
                    body["days"] = serde_json::json!(d);
                }
                http.patch(at).json(&body)
            }
            Remove { id, people } => http.delete(at).query(&[
                ("id", id.as_str()),
                ("keep", if *people { "0" } else { "1" }),
            ]),
        };
        let res = call
            .bearer_auth(session)
            .send()
            .map_err(|_| unreachable())?;
        Self::answer(res)
    }
    pub fn together(
        &self,
        session: &str,
        body: &serde_json::Value,
        seconds: u64,
    ) -> Result<ghoulcloud::together::View, String> {
        let res = client()?
            .post(self.at("/v1/together")?)
            .timeout(Duration::from_secs(seconds))
            .bearer_auth(session)
            .json(body)
            .send()
            .map_err(|_| unreachable())?;
        Self::answer(res)
    }
    /// Rhythms, comments, stickers and messages.
    pub fn club(
        &self,
        session: &str,
        body: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let res = client()?
            .post(self.at("/v1/club")?)
            .bearer_auth(session)
            .json(body)
            .send()
            .map_err(|_| unreachable())?;
        Self::answer(res)
    }
    /// True when SoundCloud confirmed that the permission is gone.
    pub fn leave(&self, session: &str) -> Result<bool, String> {
        #[derive(Deserialize)]
        struct Left {
            revoked: bool,
        }
        let res = client()?
            .delete(self.at("/v1/session")?)
            .bearer_auth(session)
            .send()
            .map_err(|_| unreachable())?;
        if res.status().as_u16() == 401 {
            return Ok(true); // already gone
        }
        Self::answer::<Left>(res).map(|l| l.revoked)
    }
}

fn page(title: &str, text: &str) -> Vec<u8> {
    let html = format!("<!doctype html><meta charset=utf-8><title>NullCloud</title><style>body{{background:#160d18;color:#fff1f8;font:20px/1.5 system-ui;padding:4rem;max-width:40rem}}h1{{color:#ffa8d0}}</style><h1>{title}</h1><p>{text}</p>");
    format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{html}", html.len()).into_bytes()
}
fn header(stream: &mut std::net::TcpStream) -> Option<String> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .ok()?;
    let mut buf = Vec::new();
    let mut part = [0u8; 1024];
    while buf.len() < 16384 {
        let n = stream.read(&mut part).ok().filter(|n| *n > 0)?;
        buf.extend_from_slice(&part[..n]);
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            return String::from_utf8(buf[..end + 4].to_vec()).ok();
        }
    }
    None
}
/// The whole sign-in. `link` hands the page address to the window, in case no browser opens.
pub fn login(
    server: &Server,
    invite: Option<String>,
    russian: bool,
    cancelled: &AtomicBool,
    link: impl Fn(String),
) -> Result<(Session, AccountData), String> {
    let stop = || Err("Sign-in cancelled.".to_string());
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|_| "Windows did not let the app wait for the browser".to_string())?;
    let port = listener.local_addr().map_err(|_| unreachable())?.port();
    listener.set_nonblocking(true).map_err(|_| unreachable())?;
    let verifier = oauth_win::random_urlsafe()?;
    let res = client()?
        .post(server.at("/v1/login")?)
        .json(&serde_json::json!({
            "challenge": ghoulcloud::oauth::pkce_challenge(&verifier),
            "port": port,
            "invite": invite,
        }))
        .send()
        .map_err(|_| unreachable())?;
    let start: Login = Server::answer(res)?;
    if !official_page(&start.url) {
        return Err("The sign-in server answered with an error".into());
    }
    link(start.url.clone());
    let _ = credentials::open_page(&start.url);
    let deadline = Instant::now() + Duration::from_secs(570);
    let ticket = loop {
        if cancelled.load(Ordering::Acquire) {
            return stop();
        }
        if Instant::now() >= deadline {
            return Err("Sign-in timed out.".into());
        }
        let Ok((mut stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        let back =
            header(&mut stream).and_then(|h| service::browser_return(&h, port, &start.login));
        match back {
            Some(Return::Ticket(t)) => {
                let _ = stream.write_all(&if russian {
                    page("Готово", "Вернись в NullCloud. Эту страницу можно закрыть.")
                } else {
                    page("Done", "Go back to NullCloud. You can close this page.")
                });
                break t;
            }
            Some(Return::Refused(code)) => {
                let _ = stream.write_all(&if russian {
                    page(
                        "Вход не выполнен",
                        "Причина написана в NullCloud. Эту страницу можно закрыть.",
                    )
                } else {
                    page(
                        "Not signed in",
                        "NullCloud shows the reason. You can close this page.",
                    )
                });
                return Err(service::explain(&code, None));
            }
            // A favicon request or somebody else's program: not ours, keep waiting.
            None => {
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        }
    };
    let res = client()?
        .post(server.at("/v1/login/finish")?)
        .json(&serde_json::json!({
            "login": start.login, "ticket": ticket, "verifier": verifier,
        }))
        .send()
        .map_err(|_| unreachable())?;
    let opened: Opened = Server::answer(res)?;
    let mut session = Session::on_server(server.clone(), opened.session);
    let give_back = |s: &Session| {
        let _ = s.disconnect();
        forget_account();
    };
    if cancelled.load(Ordering::Acquire) {
        give_back(&session);
        return stop();
    }
    session.remember();
    let data = session.account_data()?;
    if cancelled.load(Ordering::Acquire) {
        give_back(&session);
        return stop();
    }
    Ok((session, data))
}
/// The server may only ever send people to SoundCloud's own page.
fn official_page(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str() == Some("secure.soundcloud.com")
            && u.path() == "/authorize"
            || test_origin().is_some_and(|o| u.origin() == o.origin())
    })
}
