//! HTTP Live Streaming, the part SoundCloud uses: one list of short sound pieces. No IO here.
use url::Url;

#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub url: Url,
    pub seconds: f32,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playlist {
    /// The header of fragmented MP4, needed in front of any piece.
    pub init: Option<Url>,
    pub pieces: Vec<Piece>,
}
/// Sound comes only from SoundCloud's own media hosts, over https, and never gets our token.
pub fn media_url(u: &Url) -> bool {
    u.scheme() == "https"
        && u.port().is_none()
        && u.username().is_empty()
        && u.host_str().is_some_and(|h| {
            [".sndcdn.com", ".soundcloud.com", ".soundcloud.cloud"]
                .iter()
                .any(|d| h.ends_with(d))
        })
}
impl Playlist {
    pub fn parse(text: &str, base: &Url) -> Result<Self, String> {
        const BAD: &str = "SoundCloud sent an unknown stream";
        if !text.trim_start().starts_with("#EXTM3U") {
            return Err(BAD.into());
        }
        let link = |s: &str| {
            base.join(s.trim())
                .ok()
                .filter(media_url)
                .ok_or_else(|| BAD.to_string())
        };
        let mut out = Self::default();
        let mut seconds = 0.;
        for line in text.lines().map(str::trim) {
            if let Some(v) = line.strip_prefix("#EXTINF:") {
                seconds = v
                    .split(',')
                    .next()
                    .and_then(|v| v.parse::<f32>().ok())
                    .filter(|v| v.is_finite() && (0. ..600.).contains(v))
                    .ok_or_else(|| BAD.to_string())?;
            } else if let Some(v) = line.strip_prefix("#EXT-X-KEY:") {
                // Protected sound stays protected.
                if !v.contains("METHOD=NONE") {
                    return Err("This track is protected and plays only on SoundCloud".into());
                }
            } else if let Some(v) = line.strip_prefix("#EXT-X-MAP:") {
                let uri = v.split("URI=\"").nth(1).and_then(|v| v.split('"').next());
                out.init = Some(link(uri.ok_or_else(|| BAD.to_string())?)?);
            } else if !line.is_empty() && !line.starts_with('#') {
                out.pieces.push(Piece {
                    url: link(line)?,
                    seconds,
                });
            }
        }
        if out.pieces.is_empty() || out.pieces.len() > 20_000 {
            return Err(BAD.into());
        }
        Ok(out)
    }
    pub fn length(&self) -> f32 {
        self.pieces.iter().map(|p| p.seconds).sum()
    }
    /// The piece that holds this moment, and the moment inside it.
    pub fn at(&self, seconds: f32) -> (usize, f32) {
        let mut left = seconds.max(0.);
        for (i, p) in self.pieces.iter().enumerate() {
            if left < p.seconds {
                return (i, left);
            }
            left -= p.seconds;
        }
        (self.pieces.len(), 0.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn base() -> Url {
        Url::parse("https://cf-hls-media.sndcdn.com/playlist/a.m3u8").unwrap()
    }
    #[test]
    fn pieces_header_and_places() {
        let t = "#EXTM3U\n#EXT-X-MAP:URI=\"https://x.media-streaming.soundcloud.cloud/init.mp4?s=1\"\n#EXTINF:10.0,\nhttps://cf-hls-media.sndcdn.com/1?p=a\n#EXTINF:4.5,\nseg2\n#EXT-X-ENDLIST\n";
        let p = Playlist::parse(t, &base()).unwrap();
        assert!(p.init.is_some());
        assert_eq!(p.pieces.len(), 2);
        assert_eq!(p.pieces[1].url.path(), "/playlist/seg2");
        assert_eq!(p.length(), 14.5);
        assert_eq!(p.at(12.), (1, 2.));
        assert_eq!(p.at(-3.), (0, 0.));
        assert_eq!(p.at(99.).0, 2);
    }
    #[test]
    fn protected_foreign_and_broken_lists_are_refused() {
        for t in [
            "",
            "<html>",
            "#EXTM3U\n#EXT-X-ENDLIST",
            "#EXTM3U\n#EXTINF:nan,\nseg",
            "#EXTM3U\n#EXTINF:5,\nhttps://evil.test/1",
            "#EXTM3U\n#EXTINF:5,\nhttp://cf-hls-media.sndcdn.com/1",
            "#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://x\"\n#EXTINF:5,\nseg",
        ] {
            assert!(Playlist::parse(t, &base()).is_err(), "{t}");
        }
        assert!(!media_url(
            &Url::parse("https://sndcdn.com.evil.test/a").unwrap()
        ));
    }
}
