//! Provider-owned metadata parsing, URL validation, and portable fixture tests.
//! This module has no network IO and does not ingest music or audio bytes.
use crate::{Source, Track};
use serde::Deserialize;
use url::Url;

pub const API_HOST: &str = "api.soundcloud.com";
#[derive(Clone, Debug, Deserialize)]
pub struct ProviderUser {
    #[serde(default)]
    pub urn: Option<String>,
    #[serde(default)]
    pub id: Option<serde_json::Value>,
    pub username: Option<String>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct ProviderTrack {
    pub id: Option<serde_json::Value>,
    pub urn: Option<String>,
    pub title: Option<String>,
    pub user: Option<ProviderUser>,
    pub duration: Option<u64>,
    pub permalink_url: Option<String>,
    pub artwork_url: Option<String>,
    /// playable, preview (a snippet, Go+ for most listeners) or blocked.
    #[serde(default)]
    pub access: Option<String>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct ProviderPlaylist {
    pub title: Option<String>,
    pub permalink_url: Option<String>,
    pub track_count: Option<u64>,
    pub tracks: Option<Vec<ProviderTrack>>,
}
impl ProviderPlaylist {
    pub fn title(&self) -> &str {
        self.title
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Untitled playlist")
    }
    pub fn displayed_track_count(&self) -> u64 {
        self.track_count
            .unwrap_or(self.tracks.as_ref().map_or(0, |v| v.len() as u64))
    }
    pub fn track_entries(&self) -> Vec<Track> {
        self.tracks
            .as_ref()
            .into_iter()
            .flatten()
            .cloned()
            .filter_map(provider_track)
            .collect()
    }
    pub fn official_url(&self) -> Option<Url> {
        official_track_url(self.permalink_url.as_deref()?)
    }
}
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum Collection<T> {
    List(Vec<T>),
    Page {
        collection: Vec<T>,
        next_href: Option<String>,
    },
}
impl<T> Collection<T> {
    pub fn into_parts(self) -> (Vec<T>, Option<String>) {
        match self {
            Self::List(v) => (v, None),
            Self::Page {
                collection,
                next_href,
            } => (collection, next_href),
        }
    }
}
fn https_without_userinfo(s: &str) -> Option<Url> {
    let url = Url::parse(s).ok()?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port_or_known_default() != Some(443)
    {
        return None;
    }
    Some(url)
}
/// Only canonical public provider links. Drop queries/fragments to avoid storing secret tokens.
pub fn official_track_url(s: &str) -> Option<Url> {
    let mut url = https_without_userinfo(s)?;
    if !matches!(
        url.host_str(),
        Some("soundcloud.com" | "www.soundcloud.com")
    ) {
        return None;
    }
    if url.path_segments()?.filter(|s| !s.is_empty()).count() < 2 {
        return None;
    }
    url.set_query(None);
    url.set_fragment(None);
    Some(url)
}
/// Allow provider-supplied artwork only on its known CDN; never attach an API token.
pub fn official_artwork_url(s: &str) -> Option<Url> {
    let url = https_without_userinfo(s)?;
    match url.host_str()? {
        "i1.sndcdn.com" | "i2.sndcdn.com" | "i3.sndcdn.com" | "i4.sndcdn.com" => Some(url),
        _ => None,
    }
}
/// Pagination URLs are returned by SoundCloud but treated as untrusted. Only the
/// same HTTPS API origin and the expected endpoint may receive bearer tokens.
pub fn api_next_url(s: &str, path: &str) -> Option<Url> {
    let url = https_without_userinfo(s)?;
    if url.host_str() != Some(API_HOST) || url.path() != path || url.fragment().is_some() {
        return None;
    }
    Some(url)
}
fn normalize_id(t: &ProviderTrack) -> Option<String> {
    if let Some(urn) = t.urn.as_ref().filter(|v| !v.trim().is_empty()) {
        return Some(urn.clone());
    }
    match t.id.as_ref()? {
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        _ => None,
    }
}
pub fn provider_track(t: ProviderTrack) -> Option<Track> {
    // Only tracks this listener may hear in full. An absent field means an older answer.
    if t.access.as_deref().is_some_and(|a| a != "playable") {
        return None;
    }
    let id = normalize_id(&t)?;
    let url = official_track_url(t.permalink_url.as_deref()?)?;
    let title = t.title.filter(|s| !s.trim().is_empty())?;
    Some(Track {
        id: format!("sc:{id}"),
        title,
        artist: t
            .user
            .and_then(|u| u.username)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "SoundCloud".into()),
        seconds: t.duration.map(|v| v / 1000),
        cover_url: t
            .artwork_url
            .as_deref()
            .and_then(official_artwork_url)
            .map(|u| u.to_string()),
        source: Source::SoundCloud(url.to_string()),
    })
}
#[derive(Clone, Debug, Default)]
pub struct TrackPage {
    pub tracks: Vec<Track>,
    pub next: Option<Url>,
}
pub fn track_page(data: Collection<ProviderTrack>, endpoint: &str) -> TrackPage {
    let (items, next) = data.into_parts();
    TrackPage {
        tracks: items.into_iter().filter_map(provider_track).collect(),
        next: next.as_deref().and_then(|u| api_next_url(u, endpoint)),
    }
}
pub fn merge_unique(existing: &mut Vec<Track>, incoming: Vec<Track>) {
    for t in incoming {
        if let Some(old) = existing.iter_mut().find(|old| old.id == t.id) {
            *old = t
        } else {
            existing.push(t)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> ProviderTrack {
        serde_json::from_str(r#"{"urn":"soundcloud:tracks:123","title":"Test only","user":{"username":"Synthetic"},"duration":91234,"permalink_url":"https://soundcloud.com/synthetic/fixture?secret_token=not-real","artwork_url":"https://i1.sndcdn.com/artwork-fixture.jpg"}"#).unwrap()
    }
    #[test]
    fn metadata_normalized() {
        let t = provider_track(fixture()).unwrap();
        assert_eq!(t.seconds, Some(91));
        assert_eq!(t.id, "sc:soundcloud:tracks:123");
        assert_eq!(
            t.cover_url.as_deref(),
            Some("https://i1.sndcdn.com/artwork-fixture.jpg")
        );
        assert_eq!(
            t.source,
            Source::SoundCloud("https://soundcloud.com/synthetic/fixture".into())
        );
    }
    #[test]
    fn previews_and_blocked_tracks_are_left_out() {
        for (access, shown) in [
            (None, true),
            (Some("playable"), true),
            (Some("preview"), false),
            (Some("blocked"), false),
        ] {
            let mut t = fixture();
            t.access = access.map(String::from);
            assert_eq!(provider_track(t).is_some(), shown, "{access:?}");
        }
    }
    #[test]
    fn missing_title_skipped() {
        let mut t = fixture();
        t.title = None;
        assert!(provider_track(t).is_none());
    }
    #[test]
    fn absent_creator_does_not_break_page() {
        let mut t = fixture();
        t.user = None;
        assert_eq!(provider_track(t).unwrap().artist, "SoundCloud");
    }
    #[test]
    fn numeric_and_string_ids_supported() {
        let mut t = fixture();
        t.urn = None;
        t.id = Some(serde_json::json!(123));
        assert_eq!(provider_track(t.clone()).unwrap().id, "sc:123");
        t.id = Some(serde_json::json!("321"));
        assert_eq!(provider_track(t).unwrap().id, "sc:321");
    }
    #[test]
    fn unsafe_links_rejected() {
        for uri in [
            "http://soundcloud.com/a/b",
            "https://soundcloud.com.evil.test/a/b",
            "https://soundcloud.com@evil.test/a/b",
            "https://user@soundcloud.com/a/b",
            "https://soundcloud.com:8443/a/b",
            "file:///a/b",
        ] {
            assert!(official_track_url(uri).is_none(), "{uri}");
        }
    }
    #[test]
    fn pagination_must_stay_same_origin_path() {
        assert!(api_next_url("https://api.soundcloud.com/tracks?cursor=abc", "/tracks").is_some());
        for uri in [
            "http://api.soundcloud.com/tracks",
            "https://api.soundcloud.com.evil.test/tracks",
            "https://api.soundcloud.com/me",
            "https://bad.test/tracks",
        ] {
            assert!(api_next_url(uri, "/tracks").is_none(), "{uri}")
        }
    }
    #[test]
    fn artwork_host_allowlist() {
        assert!(official_artwork_url("https://i1.sndcdn.com/cover.jpg").is_some());
        assert!(official_artwork_url("https://i1.sndcdn.com.evil.test/cover.jpg").is_none());
    }
    #[test]
    fn duplicate_results_merge() {
        let t = provider_track(fixture()).unwrap();
        let mut rows = vec![t.clone()];
        merge_unique(&mut rows, vec![t]);
        assert_eq!(rows.len(), 1)
    }
    #[test]
    fn accepts_unpaged_and_paged() {
        let a: Collection<ProviderTrack> = serde_json::from_str("[]").unwrap();
        let b: Collection<ProviderTrack> = serde_json::from_str(
            r#"{"collection":[],"next_href":"https://api.soundcloud.com/tracks?cursor=123"}"#,
        )
        .unwrap();
        assert!(track_page(a, "/tracks").next.is_none());
        assert!(track_page(b, "/tracks").next.is_some())
    }
    #[test]
    fn playlist_without_embedded_tracks() {
        let p: ProviderPlaylist =
            serde_json::from_str(r#"{"title":"Synthetic list","track_count":123,"tracks":null}"#)
                .unwrap();
        assert_eq!(p.displayed_track_count(), 123);
        assert!(p.track_entries().is_empty());
    }
}
