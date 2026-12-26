//! What an update says about itself. No IO: the note is read and judged here, fetched elsewhere.
use serde::Deserialize;

/// Lies next to the program in every release as `update.json`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Note {
    pub version: String,
    pub sha256: String,
    pub size: u64,
    /// ECDSA P-256 over `signed()`, base64. The key for it never leaves the owner's PC.
    pub sig: String,
}
fn number(v: &str) -> Option<[u32; 3]> {
    let mut parts = v.split('.');
    let mut out = [0; 3];
    for o in &mut out {
        let p = parts.next()?;
        if p.is_empty() || p.len() > 5 || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *o = p.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}
impl Note {
    pub fn read(json: &[u8]) -> Option<Self> {
        let n: Self = serde_json::from_slice(json).ok()?;
        let hash = n.sha256.len() == 64 && n.sha256.bytes().all(|b| b.is_ascii_hexdigit());
        (number(&n.version).is_some() && hash && (1..=100 << 20).contains(&n.size)).then_some(n)
    }
    pub fn newer_than(&self, current: &str) -> bool {
        number(&self.version) > number(current)
    }
    pub fn signed(&self) -> String {
        format!("GhoulCloud {} {} {}", self.version, self.sha256, self.size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn note(version: &str) -> Option<Note> {
        let json = serde_json::json!({"version": version, "sha256": "a".repeat(64), "size": 5, "sig": "x"});
        Note::read(json.to_string().as_bytes())
    }
    #[test]
    fn only_a_higher_number_is_newer() {
        for (v, newer) in [
            ("0.8.0", false),
            ("0.8.1", false),
            ("0.7.99", false),
            ("0.8.2", true),
            ("0.8.10", true),
            ("0.10.0", true),
            ("1.0.0", true),
        ] {
            assert_eq!(note(v).unwrap().newer_than("0.8.1"), newer, "{v}");
        }
    }
    #[test]
    fn nonsense_is_not_a_note() {
        for v in [
            "", "1", "1.2", "1.2.3.4", "1.2.x", "../1.2.3", "1.2.+3", "1..3",
        ] {
            assert!(note(v).is_none(), "{v}");
        }
        assert!(Note::read(b"<html>").is_none());
        for (hash, size) in [("a".repeat(64), u64::MAX), ("zz".into(), 1)] {
            let v =
                serde_json::json!({"version": "1.0.0", "sha256": hash, "size": size, "sig": ""});
            assert!(Note::read(v.to_string().as_bytes()).is_none());
        }
    }
}
