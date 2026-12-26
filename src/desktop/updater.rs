//! Quiet updates: fetch one file, check its signature, put it in place of the program.
//! Music goes on. The new version runs from the next start. Nothing is unpacked or installed.
use super::*;
use base64::Engine as _;
use ghoulcloud::update::Note;
use sha2::Digest;
use std::{
    io::Read,
    os::windows::process::CommandExt,
    path::Path,
    process::Command,
    sync::{Mutex, OnceLock},
    time::Instant,
};
use windows::{
    core::{w, PCWSTR},
    Win32::Security::Cryptography::*,
};

/// Public half of the owner's signing key, set while building. A build without it never updates.
const KEY: Option<&str> = option_env!("GHOULCLOUD_UPDATE_KEY");
pub(super) const UPDATES: bool = KEY.is_some();
const RELEASES: &str = "https://github.com/BlessedUglyGod/ghoulcloud/releases/";
const EVERY: Duration = Duration::from_secs(6 * 3600);
const NO_WINDOW: u32 = 0x0800_0000;
static AUTO: AtomicBool = AtomicBool::new(true);
/// One check at a time. Holds the version that already waits for the next start.
static DONE: Mutex<Option<String>> = Mutex::new(None);
/// Set when the listener asked to go on with the new version.
static AGAIN: OnceLock<PathBuf> = OnceLock::new();

#[link(name = "shell32")]
extern "system" {
    fn SHQueryUserNotificationState(state: *mut i32) -> i32;
}
/// A full-screen game or film: not the moment to use the network.
fn full_screen() -> bool {
    let mut s = 0;
    unsafe { SHQueryUserNotificationState(&mut s) >= 0 && matches!(s, 2..=4) }
}
/// Where this program lies, next to it the new and the old one.
fn places() -> Option<[PathBuf; 3]> {
    static EXE: OnceLock<Option<PathBuf>> = OnceLock::new();
    let exe = EXE.get_or_init(|| std::env::current_exe().ok()).clone()?;
    let name = exe.file_stem()?.to_str()?.to_owned();
    let new = exe.with_file_name(format!("{name}-new.exe"));
    let old = exe.with_file_name(format!("{name}-old.exe"));
    Some([exe, new, old])
}
/// Tests on a separate profile may fetch from this same PC, nowhere else.
fn test_place() -> Option<String> {
    api::other_profile()?;
    std::env::var("GHOULCLOUD_TEST_UPDATE")
        .ok()
        .filter(|u| u.starts_with("http://127.0.0.1:"))
}
fn fetch(path: &str, most: u64) -> Result<Vec<u8>, String> {
    let no = || "Could not reach GitHub".to_string();
    let test = test_place();
    let res = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(300))
        .user_agent("GhoulCloud")
        .https_only(test.is_none())
        .build()
        .map_err(|_| no())?
        .get(format!("{}{path}", test.as_deref().unwrap_or(RELEASES)))
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|_| no())?;
    let mut out = vec![];
    res.take(most + 1).read_to_end(&mut out).map_err(|_| no())?;
    Ok(out)
}
fn genuine(note: &Note, key: &str) -> bool {
    let blob: Option<Vec<u8>> = (0..key.len() / 2)
        .map(|i| u8::from_str_radix(key.get(i * 2..i * 2 + 2)?, 16).ok())
        .collect();
    let sig = base64::engine::general_purpose::STANDARD.decode(&note.sig);
    let (Some(blob), Ok(sig)) = (blob, sig) else {
        return false;
    };
    let hash = sha2::Sha256::digest(note.signed());
    unsafe {
        let mut alg = BCRYPT_ALG_HANDLE::default();
        let open = BCryptOpenAlgorithmProvider(
            &mut alg,
            w!("ECDSA_P256"),
            PCWSTR::null(),
            BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
        );
        if open.is_err() {
            return false;
        }
        let mut k = BCRYPT_KEY_HANDLE::default();
        let none = BCRYPT_KEY_HANDLE::default();
        let mut ok = false;
        if BCryptImportKeyPair(alg, none, w!("ECCPUBLICBLOB"), &mut k, &blob, 0).is_ok() {
            ok = BCryptVerifySignature(k, None, &hash, &sig, BCRYPT_FLAGS(0)).is_ok();
            let _ = BCryptDestroyKey(k);
        }
        let _ = BCryptCloseAlgorithmProvider(alg, 0);
        ok
    }
}
/// The new file must start on this PC before it may take the place of the working one.
fn starts(exe: &Path) -> bool {
    let Ok(mut p) = Command::new(exe)
        .arg("--probe")
        .creation_flags(NO_WINDOW)
        .spawn()
    else {
        return false;
    };
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        if let Ok(Some(s)) = p.try_wait() {
            return s.success();
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _ = p.kill();
    let _ = p.wait();
    false
}
fn put(bytes: &[u8], [exe, new, old]: &[PathBuf; 3]) -> Result<(), String> {
    let closed = |_| "The program folder cannot be written".to_string();
    let result = (|| {
        std::fs::write(new, bytes).map_err(closed)?;
        if !starts(new) {
            return Err("The new version does not start on this PC".into());
        }
        if old.exists() {
            std::fs::remove_file(old).map_err(closed)?;
        }
        // Windows lets a running program be renamed, not overwritten.
        std::fs::rename(exe, old).map_err(closed)?;
        std::fs::rename(new, exe).map_err(|e| {
            let _ = std::fs::rename(old, exe);
            closed(e)
        })
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(new);
    }
    result
}
/// The version that is ready for the next start, or None when this one is the newest.
fn update() -> Result<Option<String>, String> {
    let bad = || "The update is damaged or not genuine".to_string();
    let mut done = DONE.lock().map_err(|_| bad())?;
    if done.is_some() {
        return Ok(done.clone());
    }
    let key = KEY.ok_or("This build does not update itself")?;
    let note = Note::read(&fetch("latest/download/update.json", 4096)?).ok_or_else(bad)?;
    if !genuine(&note, key) {
        return Err(bad());
    }
    if !note.newer_than(VERSION) {
        return Ok(None);
    }
    let path = format!("download/v{}/GhoulCloud.exe", note.version);
    let bytes = fetch(&path, note.size)?;
    let hash: String = sha2::Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if bytes.len() as u64 != note.size || !hash.eq_ignore_ascii_case(&note.sha256) {
        return Err(bad());
    }
    put(
        &bytes,
        &places().ok_or("The program folder cannot be written")?,
    )?;
    *done = Some(note.version);
    Ok(done.clone())
}
impl App {
    /// Looks shortly after the start and then every six hours, never during a full-screen game.
    pub(super) fn watch_updates(&self, ctx: egui::Context) {
        let places = places();
        let tx = self.sender.clone();
        AUTO.store(!self.state.updates_off, Ordering::Relaxed);
        let first = if test_place().is_some() { 2 } else { 15 };
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(first));
            // This version runs, so the one before it is no longer needed.
            if let (Ok(done), Some([_, new, old])) = (DONE.lock(), places) {
                if done.is_none() {
                    let _ = std::fs::remove_file(new);
                    let _ = std::fs::remove_file(old);
                }
            }
            while UPDATES {
                let mut wait = EVERY;
                // The invisible desktop of the tests looks like a full screen to Windows.
                if full_screen() && test_place().is_none() {
                    wait = Duration::from_secs(300);
                } else if AUTO.load(Ordering::Relaxed) {
                    let found = update();
                    let ready = matches!(found, Ok(Some(_)));
                    let sent = tx.send(Event::Update(found, true));
                    ctx.request_repaint();
                    if sent.is_err() || ready {
                        return;
                    }
                }
                thread::sleep(wait);
            }
        });
    }
    pub(super) fn auto_updates(&mut self, on: bool) {
        AUTO.store(on, Ordering::Relaxed);
        self.state.updates_off = !on;
        self.save();
        if on {
            self.check_update();
        }
    }
    pub(super) fn check_update(&mut self) {
        if std::mem::replace(&mut self.busy.update, true) {
            return;
        }
        let tx = self.sender.clone();
        thread::spawn(move || {
            let _ = tx.send(Event::Update(update(), false));
        });
    }
    pub(super) fn restart_updated(&self, ctx: &egui::Context) {
        if let Some([exe, ..]) = places() {
            let _ = AGAIN.set(exe);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}
/// After the window is gone and this copy no longer counts as running.
pub(super) fn go_on() {
    if let Some(exe) = AGAIN.get() {
        let _ = Command::new(exe).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_failed_swap_keeps_the_working_program() {
        let dir = std::env::temp_dir().join(format!("ghoulcloud-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = ["a.exe", "a-new.exe", "a-old.exe"].map(|n| dir.join(n));
        std::fs::write(&p[0], b"working").unwrap();
        assert!(put(b"not a program", &p).is_err());
        assert_eq!(std::fs::read(&p[0]).unwrap(), b"working");
        assert!(!p[1].exists() && !p[2].exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
