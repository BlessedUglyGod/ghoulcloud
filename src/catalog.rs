//! Provider-owned metadata parsing, URL validation, and portable fixture tests.
//! This module has no network IO and does not ingest music or audio bytes.
use crate::{Source, Track};
use serde::{Deserialize, Serialize};
use url::Url;

pub const API_HOST: &str = "api.soundcloud.com";
#[derive(Clone, Debug, Deserialize)]
pub struct ProviderUser {
    #[serde(default)]
    pub urn: Option<String>,
    #[serde(default)]
    pub id: Option<serde_json::Value>,
    pub username: Option<String>,
    #[serde(default)]
    pub permalink_url: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub city: Option<String>,
    #[serde(default)]
    pub country: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub followers_count: Option<u64>,
    #[serde(default)]
    pub followings_count: Option<u64>,
    #[serde(default)]
    pub track_count: Option<u64>,
}
/// Somebody's public page, as far as it is shown here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    pub urn: String,
    pub name: String,
    pub link: Option<String>,
    pub avatar: Option<String>,
    pub place: String,
    pub about: String,
    pub followers: Option<u64>,
    pub followings: Option<u64>,
    pub tracks: Option<u64>,
}
/// What can be opened in a profile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Shelf {
    #[default]
    Tracks,
    Likes,
    Playlists,
    Followers,
    Followings,
}
impl Shelf {
    pub fn path(self) -> &'static str {
        match self {
            Self::Tracks => "tracks",
            Self::Likes => "likes/tracks",
            Self::Playlists => "playlists",
            Self::Followers => "followers",
            Self::Followings => "followings",
        }
    }
}
/// SoundCloud's name for playlists it makes itself: stations, daily and weekly selections.
pub const STATIONS: &str = "soundcloud:system-playlists:";
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ProviderStation {
    pub urn: Option<String>,
    pub title: Option<String>,
    pub tracks: Option<Vec<ProviderTrack>>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Station {
    pub urn: String,
    pub title: String,
    pub tracks: std::sync::Arc<Vec<Track>>,
}
pub fn station_urn(s: &str) -> bool {
    s.strip_prefix(STATIONS).is_some_and(|n| {
        (1..=100).contains(&n.len())
            && n.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b":-_".contains(&b))
    })
}
/// The station of a track in this app, by the track's id.
pub fn track_station(id: &str) -> Option<String> {
    let number = id.strip_prefix("sc:soundcloud:tracks:")?;
    let urn = format!("{STATIONS}track-stations:{number}");
    station_urn(&urn).then_some(urn)
}
pub fn provider_station(s: ProviderStation) -> Option<Station> {
    let urn = s.urn.filter(|u| station_urn(u))?;
    let tracks: Vec<Track> = s
        .tracks
        .unwrap_or_default()
        .into_iter()
        .filter_map(provider_track)
        .collect();
    Some(Station {
        urn,
        title: s
            .title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| "SoundCloud".into()),
        tracks: std::sync::Arc::new(tracks),
    })
}
/// The selections SoundCloud keeps for one person, best known first. The mixes are counted up
/// until one is missing.
pub fn picks_of(user: &str) -> (Vec<String>, impl Iterator<Item = String>) {
    let me = user.rsplit(':').next().unwrap_or_default().to_owned();
    let fixed = ["new-for-you", "weekly"].map(|k| format!("{STATIONS}{k}:{me}"));
    let mixes = (1..=6).map(move |i| format!("{STATIONS}your-moods:{me}:{i}"));
    (fixed.to_vec(), mixes)
}
/// One page of a shelf. Only the part that fits the shelf is filled.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub tracks: Vec<Track>,
    pub lists: Vec<ProviderPlaylist>,
    pub people: Vec<Profile>,
    pub next: Option<Url>,
}
pub fn user_urn(s: &str) -> bool {
    s.strip_prefix("soundcloud:users:").is_some_and(|n| {
        (1..=40).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}
pub fn provider_user(u: ProviderUser) -> Option<Profile> {
    let urn = match (u.urn, u.id) {
        (Some(urn), _) => urn,
        (None, Some(serde_json::Value::Number(n))) => format!("soundcloud:users:{n}"),
        _ => return None,
    };
    let tidy = |s: Option<String>, most: usize| -> String {
        let s = s.unwrap_or_default();
        let words: Vec<&str> = s.split_whitespace().collect();
        let mut out: String = words.join(" ").chars().take(most).collect();
        if words.join(" ").chars().count() > most {
            out.push('…');
        }
        out
    };
    let place = [tidy(u.city, 60), tidy(u.country, 60)]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let link = u.permalink_url.as_deref().and_then(|s| {
        let mut url = https_without_userinfo(s)?;
        let ours = matches!(
            url.host_str(),
            Some("soundcloud.com" | "www.soundcloud.com")
        );
        url.set_query(None);
        url.set_fragment(None);
        ours.then(|| url.to_string())
    });
    user_urn(&urn).then(|| Profile {
        urn,
        name: Some(tidy(u.username, 80))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "SoundCloud user".into()),
        link,
        avatar: u
            .avatar_url
            .as_deref()
            .and_then(official_artwork_url)
            .map(|u| u.to_string()),
        place,
        about: tidy(u.description, 280),
        followers: u.followers_count,
        followings: u.followings_count,
        tracks: u.track_count,
    })
}
/// SoundCloud writes the same address with the whole name of a person or with the number alone.
pub fn user_next_url(s: &str, urn: &str, shelf: Shelf) -> Option<Url> {
    let number = urn.rsplit(':').next()?;
    [urn.to_owned(), urn.replace(':', "%3A"), number.to_owned()]
        .iter()
        .find_map(|who| api_next_url(s, &format!("/users/{who}/{}", shelf.path())))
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
    #[test]
    fn profiles_are_tidied_and_checked() {
        let user = |json: &str| provider_user(serde_json::from_str(json).unwrap());
        let x = user(r#"{"urn":"soundcloud:users:12","username":" A  b ","city":"Riga","country":null,"description":"one\n\ntwo","followers_count":3,"avatar_url":"https://i1.sndcdn.com/a.jpg","permalink_url":"https://soundcloud.com/ab?x=1"}"#).unwrap();
        assert_eq!(
            (x.name.as_str(), x.place.as_str(), x.about.as_str()),
            ("A b", "Riga", "one two")
        );
        assert_eq!(x.link.as_deref(), Some("https://soundcloud.com/ab"));
        assert_eq!((x.followers, x.tracks), (Some(3), None));
        assert_eq!(
            user(r#"{"id":7,"username":null}"#).unwrap().urn,
            "soundcloud:users:7"
        );
        let x = user(r#"{"urn":"soundcloud:users:1","username":"x","avatar_url":"https://evil.example/a.jpg","permalink_url":"https://evil.example/x"}"#).unwrap();
        assert!(x.link.is_none() && x.avatar.is_none());
        for bad in [
            "soundcloud:tracks:1",
            "soundcloud:users:",
            "soundcloud:users:1/../2",
        ] {
            assert!(
                user(&format!(r#"{{"urn":"{bad}","username":"x"}}"#)).is_none(),
                "{bad}"
            );
        }
    }
    #[test]
    fn stations_are_known_by_their_names() {
        assert_eq!(
            track_station("sc:soundcloud:tracks:12").as_deref(),
            Some("soundcloud:system-playlists:track-stations:12")
        );
        assert!(track_station("local:C:\\a.mp3").is_none());
        for bad in [
            "soundcloud:playlists:1",
            STATIONS,
            "soundcloud:system-playlists:a/../b",
        ] {
            assert!(!station_urn(bad), "{bad}");
        }
        let s = r#"{"urn":"soundcloud:system-playlists:weekly:7","title":"Weekly Wave","tracks":[
            {"urn":"soundcloud:tracks:1","title":"a","access":"playable","permalink_url":"https://soundcloud.com/a/a"},
            {"urn":"soundcloud:tracks:2","title":"b","access":"preview","permalink_url":"https://soundcloud.com/a/b"}]}"#;
        let s = provider_station(serde_json::from_str(s).unwrap()).unwrap();
        assert_eq!(
            (s.title.as_str(), s.tracks.len()),
            ("Weekly Wave", 1),
            "previews stay out"
        );
        let (fixed, mixes) = picks_of("soundcloud:users:7");
        assert_eq!(fixed[1], "soundcloud:system-playlists:weekly:7");
        assert_eq!(
            mixes.last().unwrap(),
            "soundcloud:system-playlists:your-moods:7:6"
        );
    }
    #[test]
    fn next_pages_of_a_profile_stay_with_that_person() {
        let next = |s: &str| user_next_url(s, "soundcloud:users:12", Shelf::Followers).is_some();
        assert!(next(
            "https://api.soundcloud.com/users/soundcloud:users:12/followers?cursor=1"
        ));
        assert!(next(
            "https://api.soundcloud.com/users/soundcloud%3Ausers%3A12/followers?cursor=1"
        ));
        assert!(next(
            "https://api.soundcloud.com/users/12/followers?cursor=1"
        ));
        for bad in [
            "https://api.soundcloud.com/users/13/followers",
            "https://api.soundcloud.com/users/12/tracks",
            "https://evil.example/users/12/followers",
        ] {
            assert!(!next(bad), "{bad}");
        }
    }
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
