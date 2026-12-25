//! Pure, testable OAuth PKCE and loopback HTTP callback validation.
use base64::Engine;
use sha2::{Digest, Sha256};
use url::Url;
pub const REDIRECT: &str = "http://127.0.0.1:42967/callback";
#[derive(Debug, PartialEq, Eq)]
pub enum CallbackError {
    InvalidUri,
    Malformed,
    StateMismatch,
    Denied,
}
/// Validate the exact loopback URI and reject duplicate security fields; the
/// account transport invokes the token exchange only after a matching nonce.
pub fn callback_url(raw: &str) -> Option<Url> {
    if raw.len() > 8192 {
        return None;
    }
    let u = Url::parse(raw).ok()?;
    if u.scheme() == "http"
        && u.host_str() == Some("127.0.0.1")
        && u.path() == "/callback"
        && u.username().is_empty()
        && u.password().is_none()
        && u.port() == Some(42967)
        && u.fragment().is_none()
    {
        Some(u)
    } else {
        None
    }
}
pub fn validate_callback(raw: &str, expected_state: &str) -> Result<String, CallbackError> {
    let u = callback_url(raw).ok_or(CallbackError::InvalidUri)?;
    let mut code = None;
    let mut state = None;
    let mut error = None;
    for (k, v) in u.query_pairs() {
        let slot = match k.as_ref() {
            "code" => &mut code,
            "state" => &mut state,
            "error" => &mut error,
            _ => continue,
        };
        if slot.is_some() {
            return Err(CallbackError::Malformed);
        }
        *slot = Some(v.into_owned());
    }
    if expected_state.is_empty() || state.as_deref() != Some(expected_state) {
        return Err(CallbackError::StateMismatch);
    }
    if error.is_some() {
        return Err(CallbackError::Denied);
    }
    let code = code
        .filter(|s| !s.is_empty() && s.len() <= 4096 && !s.chars().any(char::is_control))
        .ok_or(CallbackError::Malformed)?;
    Ok(code)
}
/// Parse only origin-form GET requests to the fixed loopback callback. The state check
/// subsequently rejects cross-session requests. Never echo request data into HTML.
pub fn callback_request_target(header: &str) -> Option<String> {
    if header.len() > 16384 || !header.ends_with("\r\n\r\n") {
        return None;
    }
    let mut lines = header.split("\r\n");
    let mut first = lines.next()?.split_ascii_whitespace();
    if first.next()? != "GET" {
        return None;
    }
    let target = first.next()?;
    if !matches!(first.next()?, "HTTP/1.1" | "HTTP/1.0")
        || first.next().is_some()
        || !target.starts_with("/callback?")
        || target.chars().any(char::is_control)
    {
        return None;
    }
    let mut host = None;
    for line in lines {
        if line.is_empty() {
            break;
        }
        let (name, value) = line.split_once(':')?;
        if name.eq_ignore_ascii_case("host") {
            if host.is_some() {
                return None;
            }
            host = Some(value.trim());
        }
    }
    if host != Some("127.0.0.1:42967") {
        return None;
    }
    let value = format!("http://127.0.0.1:42967{target}");
    callback_url(&value).map(|_| value)
}

pub fn pkce_challenge(verifier: &str) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}
pub fn authorization_url(client_id: &str, verifier: &str, state: &str) -> Url {
    let mut url = Url::parse("https://secure.soundcloud.com/authorize").expect("fixed URL");
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", REDIRECT)
        .append_pair("response_type", "code")
        .append_pair("code_challenge", &pkce_challenge(verifier))
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", state);
    url
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pkce_rfc_vector() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        )
    }
    #[test]
    fn nonce_and_code() {
        assert_eq!(
            validate_callback(
                "http://127.0.0.1:42967/callback?code=fake-code&state=abc",
                "abc"
            ),
            Ok("fake-code".into())
        );
        assert_eq!(
            validate_callback(
                "http://127.0.0.1:42967/callback?code=fake-code&state=wrong",
                "abc"
            ),
            Err(CallbackError::StateMismatch)
        )
    }
    #[test]
    fn duplicate_rejected() {
        assert_eq!(
            validate_callback(
                "http://127.0.0.1:42967/callback?state=abc&state=abc&code=x",
                "abc"
            ),
            Err(CallbackError::Malformed)
        );
        assert_eq!(
            validate_callback(
                "http://127.0.0.1:42967/callback?state=abc&code=x&code=y",
                "abc"
            ),
            Err(CallbackError::Malformed)
        )
    }
    #[test]
    fn exact_redirect() {
        for uri in [
            "https://soundcloud/callback?state=abc&code=x",
            "http://localhost:42967/callback?state=abc&code=x",
            "http://127.0.0.1:42967/callback/other?state=abc&code=x",
            "http://127.0.0.1:999/callback?state=abc&code=x",
            "http://someone@127.0.0.1:42967/callback?state=abc&code=x",
        ] {
            assert_eq!(
                validate_callback(uri, "abc"),
                Err(CallbackError::InvalidUri)
            )
        }
    }
    #[test]
    fn decline_and_empty() {
        assert_eq!(
            validate_callback(
                "http://127.0.0.1:42967/callback?state=abc&error=access_denied",
                "abc"
            ),
            Err(CallbackError::Denied)
        );
        assert_eq!(
            validate_callback("http://127.0.0.1:42967/callback?state=abc&code=", "abc"),
            Err(CallbackError::Malformed)
        )
    }
    #[test]
    fn loopback_http_request_validation() {
        let good =
            "GET /callback?code=fixture&state=nonce HTTP/1.1\r\nHost: 127.0.0.1:42967\r\n\r\n";
        assert_eq!(
            validate_callback(&callback_request_target(good).unwrap(), "nonce"),
            Ok("fixture".into())
        );
        for bad in [
            good.replace("GET", "POST"),
            good.replace("127.0.0.1:42967", "evil.test"),
            good.replace("/callback?", "/else?"),
            good.replace("Host:", "X-Host:"),
            good.replace("Host:", "Host: evil.test\r\nHost:"),
            good.replace("HTTP/1.1", "HTTP/9.9"),
        ] {
            assert!(callback_request_target(&bad).is_none());
        }
    }
    #[test]
    fn auth_url_fields() {
        let u = authorization_url("dummy-client", "verifier", "nonce");
        assert_eq!(u.host_str(), Some("secure.soundcloud.com"));
        let p: std::collections::HashMap<_, _> = u.query_pairs().into_owned().collect();
        assert_eq!(p["redirect_uri"], REDIRECT);
        assert_eq!(p["code_challenge_method"], "S256");
        assert!(!p.contains_key("client_secret"));
        assert!(!p.contains_key("code_verifier"));
    }
}
