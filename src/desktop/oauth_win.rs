//! Loopback HTTP callback transport. No secrets or authorization codes on disk.
use super::*;
use ghoulcloud::oauth::{self, CallbackError};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::atomic::{AtomicBool, Ordering},
};
const CALLBACK_ADDR: &str = "127.0.0.1:42967";
// Browser GET requests stay on the loopback interface and are bounded.
// The page never contains a token, code or user data.
fn read_request(stream: &mut TcpStream) -> Option<String> {
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .ok()?;
    let mut buf = Vec::new();
    let mut part = [0u8; 1024];
    while buf.len() < 16384 {
        let n = stream.read(&mut part).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&part[..n]);
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            if end + 4 > 16384 {
                return None;
            }
            let text = std::str::from_utf8(&buf[..end + 4]).ok()?;
            return oauth::callback_request_target(text);
        }
    }
    None
}
fn answer(stream: &mut TcpStream, status: &str, message: &str) {
    let html = format!("<!doctype html><meta charset=utf-8><title>GhoulCloud</title><style>body{{background:#100b15;color:#f4ddf0;font:20px system-ui;padding:4rem;max-width:40rem}}h1{{color:#ffa8d0}}</style><h1>GhoulCloud</h1><p>{message}</p><p>Return to the desktop app.</p>");
    let response = format!("HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{html}", html.len());
    let _ = stream.write_all(response.as_bytes());
}
pub(super) fn random_urlsafe() -> Result<String, String> {
    use base64::Engine;
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| "Secure random source unavailable".to_string())?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}
pub fn login_account(
    app: Session,
    cancelled: &AtomicBool,
) -> Result<(Session, AccountData), String> {
    let Way::Key { id, secret } = app.way else {
        return Err("Sign-in cancelled.".into());
    };
    if cancelled.load(Ordering::Acquire) {
        return Err("Sign-in cancelled.".into());
    }
    let listener = TcpListener::bind(CALLBACK_ADDR).map_err(|_| {
        "GhoulCloud local login port 42967 is busy; close the other sign-in and try again"
            .to_string()
    })?;
    listener
        .set_nonblocking(true)
        .map_err(|_| "Cannot initialize login callback".to_string())?;
    let state = random_urlsafe()?;
    let verifier = random_urlsafe()?;
    let url = oauth::authorization_url(&id, &verifier, &state);
    credentials::open_page(url.as_str())
        .map_err(|_| "Unable to open the official authorization page".to_string())?;
    let deadline = Instant::now() + Duration::from_secs(180);
    let code = loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("Sign-in cancelled.".into());
        }
        if Instant::now() >= deadline {
            return Err("Sign-in timed out. Check your app redirect URI and try again.".into());
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                let Some(raw) = read_request(&mut stream) else {
                    answer(&mut stream, "400 Bad Request", "Invalid callback request.");
                    continue;
                };
                match oauth::validate_callback(&raw, &state) {
                    Ok(code) => {
                        answer(&mut stream,"200 OK","Authorization response received. Check GhoulCloud to finish connecting your account.");
                        break code;
                    }
                    Err(CallbackError::Denied) => {
                        answer(&mut stream, "200 OK", "Authorization was declined.");
                        return Err("SoundCloud authorization declined or rejected.".into());
                    }
                    Err(_) => {
                        answer(&mut stream,"400 Bad Request","This response does not match the current sign-in. Start a fresh sign-in from GhoulCloud.");
                        continue;
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100))
            }
            Err(_) => return Err("Local callback listener failed".into()),
        }
    };
    if cancelled.load(Ordering::Acquire) {
        return Err("Sign-in cancelled.".into());
    }
    let res = client()?
        .post("https://secure.soundcloud.com/oauth/token")
        .form(&[
            ("grant_type", "authorization_code"),
            ("client_id", id.as_str()),
            ("client_secret", secret.as_str()),
            ("redirect_uri", oauth::REDIRECT),
            ("code_verifier", verifier.as_str()),
            ("code", code.as_str()),
        ])
        .send()
        .map_err(|_| "Authorization code exchange failed".to_string())?;
    let token: Token = decode_json(
        response_ok(res, "Account authorization")?,
        "Account authorization",
    )?;
    let mut session = Session::from_token(id, secret, token);
    session.account = true;
    if cancelled.load(Ordering::Acquire) {
        return Err("Sign-in cancelled. Review app access in SoundCloud settings if you already authorized.".into());
    }
    let data = session.account_data()?;
    if cancelled.load(Ordering::Acquire) {
        return Err("Sign-in cancelled. Review app access in SoundCloud settings if you already authorized.".into());
    }
    session.remember();
    Ok((session, data))
}
