//! Provider-owned metadata parsing, URL validation, and portable fixture tests.
//! This module has no network IO and does not ingest music or audio bytes.
use crate::{Facts, Source, Track};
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
    Reposts,
    Likes,
    Playlists,
    Followers,
    Followings,
}
impl Shelf {
    pub fn path(self) -> &'static str {
        match self {
            Self::Tracks => "tracks",
            Self::Reposts => "reposts/tracks",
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
/// A station the app puts together itself, from what a person likes and reposts. When it is
/// somebody else, their taste is mixed with the listener's.
pub const MIX: &str = "mix:";
pub fn mix_of(urn: &str) -> Option<&str> {
    urn.strip_prefix(MIX).filter(|u| user_urn(u))
}
/// Takes turns between the piles, each in an order of its own. Nothing comes twice.
pub fn mix(mut piles: Vec<Vec<Track>>, seed: u64, most: usize) -> Vec<Track> {
    let mut x = seed | 1;
    for pile in &mut piles {
        // Hour-long shows and sets would swallow the evening.
        pile.retain(|t| t.seconds.is_none_or(|n| n <= 900));
        for i in (1..pile.len()).rev() {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            pile.swap(i, (x % (i as u64 + 1)) as usize);
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    while out.len() < most && piles.iter().any(|p| !p.is_empty()) {
        for pile in &mut piles {
            while let Some(t) = pile.pop() {
                if seen.insert(t.id.clone()) {
                    out.push(t);
                    break;
                }
            }
        }
    }
    out.truncate(most);
    out
}
pub fn station_urn(s: &str) -> bool {
    s.strip_prefix(STATIONS).is_some_and(|n| {
        (1..=100).contains(&n.len())
            && n.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b":-_".contains(&b))
    })
}
/// `soundcloud:KIND:NUMBER`, and nothing that could lead an address elsewhere.
fn named(s: &str, kind: &str) -> bool {
    s.strip_prefix("soundcloud:")
        .and_then(|s| s.strip_prefix(kind))
        .and_then(|s| s.strip_prefix(':'))
        .is_some_and(|n| {
            (1..=40).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}
pub fn track_urn(s: &str) -> bool {
    named(s, "tracks")
}
pub fn playlist_urn(s: &str) -> bool {
    named(s, "playlists")
}
/// What a listener can change on SoundCloud. Each of them happens only after a press.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Deed {
    Like(String),
    Repost(String),
    Follow(String),
    /// A playlist or a station.
    LikeList(String),
}
impl Deed {
    /// Where to send it. None for a name that is not one.
    pub fn path(&self) -> Option<String> {
        match self {
            Self::Like(u) => track_urn(u).then(|| format!("/likes/tracks/{u}")),
            Self::Repost(u) => track_urn(u).then(|| format!("/reposts/tracks/{u}")),
            Self::Follow(u) => user_urn(u).then(|| format!("/me/followings/{u}")),
            Self::LikeList(u) => {
                (playlist_urn(u) || station_urn(u)).then(|| format!("/likes/playlists/{u}"))
            }
        }
    }
}
/// Something on SoundCloud that a link leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Track(String),
    User(String),
    List(String),
    Station(String),
}
/// The address SoundCloud answers with when it is asked about a link.
pub fn place_of(address: &str) -> Option<Place> {
    let url = https_without_userinfo(address)?;
    if url.host_str() != Some(API_HOST) {
        return None;
    }
    let path = url.path().replace("%3A", ":");
    let (kind, urn) = path.strip_prefix('/')?.split_once('/')?;
    let urn = if urn.starts_with("soundcloud:") {
        urn.to_owned()
    } else {
        format!("soundcloud:{kind}:{urn}")
    };
    match kind {
        "tracks" => track_urn(&urn).then_some(Place::Track(urn)),
        "users" => user_urn(&urn).then_some(Place::User(urn)),
        "playlists" => playlist_urn(&urn).then_some(Place::List(urn)),
        "system-playlists" => station_urn(&urn).then_some(Place::Station(urn)),
        _ => None,
    }
}
/// A link to SoundCloud that was put into the search field.
pub fn link_in(text: &str) -> Option<Url> {
    let text = text.trim();
    let whole = if text.starts_with("https://") {
        text.to_owned()
    } else {
        format!("https://{}", text.strip_prefix("http://").unwrap_or(text))
    };
    let mut url = https_without_userinfo(&whole)?;
    let ours = matches!(
        url.host_str(),
        Some("soundcloud.com" | "www.soundcloud.com" | "m.soundcloud.com" | "on.soundcloud.com")
    );
    // Secret links keep their key in the path, the rest of the address only counts visitors.
    url.set_query(None);
    url.set_fragment(None);
    (ours && url.path().len() > 1).then_some(url)
}
/// A line somebody wrote under a track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub urn: String,
    pub text: String,
    /// The moment of the track it is about, in milliseconds.
    pub at: Option<u64>,
    /// 25.12.2026
    pub day: String,
    pub by: Profile,
}
#[derive(Clone, Debug, Deserialize)]
pub struct ProviderComment {
    pub urn: Option<String>,
    pub id: Option<serde_json::Value>,
    pub body: Option<String>,
    #[serde(default)]
    pub timestamp: Option<serde_json::Value>,
    #[serde(default)]
    pub created_at: Option<String>,
    pub user: Option<ProviderUser>,
}
pub fn provider_comment(c: ProviderComment) -> Option<Comment> {
    let text: String = c.body?.trim().chars().take(1000).collect();
    let at = c.timestamp.and_then(|v| match v {
        serde_json::Value::String(s) => s.parse().ok(),
        v => v.as_u64(),
    });
    let day = c.created_at.unwrap_or_default();
    let day: Vec<&str> = day.split([' ', 'T']).next()?.split(['/', '-']).collect();
    (!text.is_empty()).then_some(Comment {
        urn: c.urn.or(c.id.map(|v| v.to_string()))?,
        text,
        at,
        day: match day[..] {
            [y, m, d] => format!("{d}.{m}.{y}"),
            _ => String::new(),
        },
        by: provider_user(c.user?)?,
    })
}
/// A line of the feed. It may be about something other than a track.
#[derive(Clone, Debug, Deserialize)]
pub struct Moment {
    pub origin: Option<serde_json::Value>,
}
/// The feed of a listener. The next page loses the wish for playable tracks, so it is put back.
pub fn feed_page(data: Collection<Moment>, endpoint: &str) -> TrackPage {
    let (items, next) = data.into_parts();
    let mut tracks = vec![];
    for t in items
        .into_iter()
        .filter_map(|m| provider_track(serde_json::from_value::<ProviderTrack>(m.origin?).ok()?))
    {
        // The same track comes again with every repost.
        if !tracks.iter().any(|x: &Track| x.id == t.id) {
            tracks.push(t);
        }
    }
    let next = next.as_deref().and_then(|u| api_next_url(u, endpoint));
    TrackPage {
        tracks,
        next: next.map(|mut u| {
            if !u.query_pairs().any(|(k, _)| k == "access") {
                u.query_pairs_mut().append_pair("access", "playable");
            }
            u
        }),
    }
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
    #[serde(default)]
    pub waveform_url: Option<String>,
    #[serde(default)]
    pub bpm: serde_json::Value,
    #[serde(default)]
    pub genre: Option<String>,
    #[serde(default)]
    pub playback_count: Option<u64>,
    #[serde(default)]
    pub favoritings_count: Option<u64>,
    #[serde(default)]
    pub reposts_count: Option<u64>,
    #[serde(default)]
    pub comment_count: Option<u64>,
    #[serde(default)]
    pub user_favorite: Option<bool>,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ProviderPlaylist {
    pub urn: Option<String>,
    pub artwork_url: Option<String>,
    pub user: Option<ProviderUser>,
    pub likes_count: Option<u64>,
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
    /// Its name on SoundCloud, when it is one that can be asked for.
    pub fn name(&self) -> Option<&str> {
        self.urn.as_deref().filter(|u| playlist_urn(u))
    }
    pub fn owner(&self) -> Option<Profile> {
        self.user.clone().and_then(provider_user)
    }
    pub fn cover(&self) -> Option<String> {
        let own = self.artwork_url.as_deref().and_then(official_artwork_url);
        let tracks = || self.tracks.iter().flatten();
        // A real cover of any track is better than the face of the first author.
        let cover = || tracks().find_map(|t| official_artwork_url(t.artwork_url.as_deref()?));
        let face = || tracks().find_map(|t| t.picture());
        let owner = || self.owner().and_then(|x| x.avatar);
        let own = own.or_else(cover).map(|u| u.to_string());
        own.or_else(face).or_else(owner)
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
/// The picture of a track's loudness, from its own host.
pub fn official_wave_url(s: &str) -> Option<Url> {
    https_without_userinfo(s)
        .filter(|u| u.host_str() == Some("wave.sndcdn.com") && u.path().ends_with(".png"))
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
impl ProviderTrack {
    /// The cover, or the face of the author, as SoundCloud itself does it.
    fn picture(&self) -> Option<String> {
        let own = self.artwork_url.as_deref().and_then(official_artwork_url);
        let face = || self.user.clone().and_then(provider_user)?.avatar;
        own.map(|u| u.to_string()).or_else(face)
    }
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
    let picture = t.picture();
    let title = t.title.filter(|s| !s.trim().is_empty())?;
    let author = t.user.clone().and_then(provider_user).map(|u| u.urn);
    Some(Track {
        id: format!("sc:{id}"),
        title,
        facts: Facts {
            author,
            wave: t
                .waveform_url
                .as_deref()
                .and_then(official_wave_url)
                .map(|u| u.to_string()),
            genre: t
                .genre
                .filter(|g| !g.trim().is_empty() && g.chars().count() <= 40),
            bpm: t
                .bpm
                .as_f64()
                .filter(|n| (30. ..=300.).contains(n))
                .map(|n| n.round() as u32),
            plays: t.playback_count,
            likes: t.favoritings_count,
            reposts: t.reposts_count,
            comments: t.comment_count,
            liked: t.user_favorite.unwrap_or(false),
        },
        artist: t
            .user
            .and_then(|u| u.username)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "SoundCloud".into()),
        seconds: t.duration.map(|v| v / 1000),
        cover_url: picture,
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

/// Why SoundCloud says 403. A page instead of an answer comes from the gate in front of it, which
/// looks at the network and not at the account.
pub fn refusal(body: &str) -> Option<String> {
    if body.contains("from your country") {
        return Some("SoundCloud does not let apps in from the country of this connection".into());
    }
    if body.trim_start().starts_with('<') {
        return Some("SoundCloud does not let this network in".into());
    }
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let why = [&v["message"], &v["errors"][0]["error_message"], &v["error"]];
    let why = why
        .iter()
        .find_map(|w| w.as_str().filter(|w| !w.is_empty()))?;
    let why: String = why.chars().filter(|c| !c.is_control()).take(120).collect();
    Some(format!("SoundCloud API: HTTP 403, {why}"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn tastes_take_turns() {
        let t = |id: &str| Track {
            id: id.into(),
            ..Track::local("x.mp3".into())
        };
        let pile = |n: char, k: usize| (0..k).map(|i| t(&format!("{n}{i}"))).collect::<Vec<_>>();
        let mut b = pile('b', 5);
        b.push(t("a1"));
        let m = mix(vec![pile('a', 5), b, vec![]], 7, 8);
        assert_eq!(m.len(), 8);
        let a = m.iter().filter(|t| t.id.starts_with('a')).count();
        assert!((3..=5).contains(&a), "{a}");
        let all: std::collections::HashSet<_> = m.iter().map(|t| &t.id).collect();
        assert_eq!(all.len(), 8);
        assert_eq!(mix_of("mix:soundcloud:users:7"), Some("soundcloud:users:7"));
        assert_eq!(mix_of("mix:soundcloud:users:7/tracks"), None);
    }
    #[test]
    fn the_reason_of_a_refusal() {
        let far = "<HTML>The Amazon CloudFront distribution is configured to block access from your country.";
        assert!(super::refusal(far).unwrap().contains("country"));
        assert!(super::refusal("<html>Request blocked.")
            .unwrap()
            .contains("network"));
        let own = super::refusal(r#"{"code":403,"message":"insufficient scope"}"#);
        assert_eq!(own.unwrap(), "SoundCloud API: HTTP 403, insufficient scope");
        assert_eq!(super::refusal(""), None);
    }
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
    fn nothing_is_left_without_a_picture() {
        let mut t = fixture();
        t.artwork_url = None;
        t.user = serde_json::from_str(
            r#"{"id":7,"username":"x","avatar_url":"https://i1.sndcdn.com/face-large.jpg"}"#,
        )
        .ok();
        let face = Some("https://i1.sndcdn.com/face-large.jpg".to_string());
        assert_eq!(provider_track(t.clone()).unwrap().cover_url, face);
        let mut p = ProviderPlaylist {
            tracks: Some(vec![t.clone()]),
            ..Default::default()
        };
        assert_eq!(p.cover(), face);
        let mut other = t.clone();
        other.artwork_url = Some("https://i1.sndcdn.com/art-large.jpg".into());
        p.tracks = Some(vec![t.clone(), other]);
        assert_eq!(p.cover().unwrap(), "https://i1.sndcdn.com/art-large.jpg");
        p.tracks = None;
        assert_eq!(p.cover(), None);
        p.user = t.user;
        assert_eq!(p.cover(), face);
    }
    #[test]
    fn a_track_brings_its_facts() {
        let mut t = fixture();
        t.user = serde_json::from_str(r#"{"id":7,"username":"x"}"#).ok();
        t.waveform_url = Some("https://wave.sndcdn.com/abc_m.png".into());
        t.comment_count = Some(3);
        t.user_favorite = Some(true);
        let f = provider_track(t.clone()).unwrap().facts;
        assert_eq!(f.author.as_deref(), Some("soundcloud:users:7"));
        assert_eq!(f.wave.as_deref(), Some("https://wave.sndcdn.com/abc_m.png"));
        assert!(f.liked && f.comments == Some(3));
        t.waveform_url = Some("https://evil.example/abc_m.png".into());
        assert!(provider_track(t).unwrap().facts.wave.is_none());
    }
    #[test]
    fn deeds_go_only_where_they_belong() {
        let track = "soundcloud:tracks:1".to_owned();
        assert_eq!(
            Deed::Like(track.clone()).path().unwrap(),
            "/likes/tracks/soundcloud:tracks:1"
        );
        assert_eq!(
            Deed::Follow("soundcloud:users:2".into()).path().unwrap(),
            "/me/followings/soundcloud:users:2"
        );
        assert!(Deed::LikeList("soundcloud:playlists:3".into())
            .path()
            .is_some());
        assert!(Deed::LikeList(format!("{STATIONS}weekly:7"))
            .path()
            .is_some());
        for bad in [
            Deed::Follow(track.clone()),
            Deed::LikeList(track),
            Deed::Like("soundcloud:tracks:1/../../me".into()),
            Deed::Repost("soundcloud:tracks:".into()),
        ] {
            assert!(bad.path().is_none(), "{bad:?}");
        }
    }
    #[test]
    fn links_lead_to_places() {
        let place = |s: &str| place_of(&format!("https://api.soundcloud.com/{s}"));
        assert_eq!(
            place("users/soundcloud:users:5"),
            Some(Place::User("soundcloud:users:5".into()))
        );
        assert_eq!(
            place("tracks/9"),
            Some(Place::Track("soundcloud:tracks:9".into()))
        );
        assert_eq!(
            place("playlists/soundcloud%3Aplaylists%3A3"),
            Some(Place::List("soundcloud:playlists:3".into()))
        );
        assert!(place("apps/1").is_none() && place("users/soundcloud:tracks:5").is_none());
        assert!(place_of("https://evil.example/users/soundcloud:users:5").is_none());
        for good in [
            "https://soundcloud.com/a/b?si=1",
            "soundcloud.com/a",
            " http://on.soundcloud.com/AbC ",
        ] {
            assert!(link_in(good).is_some(), "{good}");
        }
        assert_eq!(
            link_in("https://soundcloud.com/a/b?si=1#x")
                .unwrap()
                .as_str(),
            "https://soundcloud.com/a/b"
        );
        for bad in [
            "night drive",
            "https://soundcloud.com/",
            "https://evil.example/soundcloud.com/a",
        ] {
            assert!(link_in(bad).is_none(), "{bad}");
        }
    }
    #[test]
    fn comments_and_feed_are_read() {
        let c = |json: &str| provider_comment(serde_json::from_str(json).unwrap());
        let x = c(r#"{"urn":"soundcloud:comments:1","body":" nice ","timestamp":5316,"created_at":"2026/12/25 22:17:53 +0000","user":{"id":7,"username":"x"}}"#).unwrap();
        assert_eq!(
            (x.text.as_str(), x.at, x.day.as_str()),
            ("nice", Some(5316), "25.12.2026")
        );
        let x = c(r#"{"id":2,"body":"a","timestamp":"77","user":{"id":7}}"#).unwrap();
        assert_eq!((x.at, x.day.as_str()), (Some(77), ""));
        assert!(c(r#"{"id":2,"body":"  ","user":{"id":7}}"#).is_none());
        let track = r#"{"urn":"soundcloud:tracks:1","title":"a","access":"playable","permalink_url":"https://soundcloud.com/a/a"}"#;
        let feed = format!(
            r#"{{"collection":[{{"type":"track","origin":{track}}},{{"type":"track-repost","origin":{track}}},{{"type":"playlist","origin":{{"title":"p"}}}},{{"type":"x","origin":null}}],
            "next_href":"https://api.soundcloud.com/me/feed/tracks?limit=5&cursor=5"}}"#
        );
        let page = feed_page(serde_json::from_str(&feed).unwrap(), "/me/feed/tracks");
        assert_eq!(page.tracks.len(), 1);
        assert!(page.next.unwrap().as_str().ends_with("&access=playable"));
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
