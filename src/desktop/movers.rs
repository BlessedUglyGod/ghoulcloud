//! The hands of the move: files, the clipboard, and the slow search in the background.
use super::*;
use ghoulcloud::transfer::{self, List};
use std::path::Path;

fn lists_of(path: &Path) -> Vec<List> {
    let small = path
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() < 200 << 20);
    if !small {
        return vec![];
    }
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        let file = std::fs::File::open(path).map(std::io::BufReader::new);
        return file.map(transfer::unpack).unwrap_or_default();
    }
    let name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let bytes = std::fs::read(path).unwrap_or_default();
    // Tables from Excel come in two bytes a letter.
    let text = match &bytes[..] {
        [0xFF, 0xFE, rest @ ..] => {
            let wide: Vec<u16> = rest
                .chunks_exact(2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
                .collect();
            String::from_utf16_lossy(&wide)
        }
        all => String::from_utf8_lossy(all).into_owned(),
    };
    transfer::read(&text, &name)
}
impl App {
    fn transfer_file(&self) -> PathBuf {
        self.path.with_file_name("transfer.json")
    }
    pub(super) fn load_transfer(&mut self) {
        if !std::mem::replace(&mut self.transfer.loaded, true) {
            let text = std::fs::read_to_string(self.transfer_file()).unwrap_or_default();
            let mut old: Vec<List> = serde_json::from_str(&text).unwrap_or_default();
            old.append(&mut self.transfer.lists);
            self.transfer.lists = old;
        }
    }
    pub(super) fn save_transfer(&mut self) {
        // Not before the old ones were read: they would be lost.
        self.load_transfer();
        let file = self.transfer_file();
        if self.transfer.lists.is_empty() {
            let _ = std::fs::remove_file(file);
            return;
        }
        let temp = file.with_extension("tmp");
        let text = serde_json::to_vec(&self.transfer.lists).unwrap_or_default();
        let done = std::fs::write(&temp, text).and_then(|_| std::fs::rename(&temp, &file));
        if done.is_err() {
            self.say("Changes were not saved.", "Изменения не сохранились.");
        }
    }
    pub(super) fn take_lists(&mut self, files: Vec<PathBuf>) {
        let tx = self.sender.clone();
        thread::spawn(move || {
            let lists: Vec<List> = files.iter().flat_map(|f| lists_of(f)).collect();
            let _ = tx.send(Event::Then(Box::new(move |a: &mut App| {
                a.lists_came(lists)
            })));
        });
    }
    pub(super) fn pick_lists(&mut self) {
        if std::mem::replace(&mut self.importing, true) {
            return;
        }
        let tx = self.sender.clone();
        thread::spawn(move || {
            let files = rfd::FileDialog::new()
                .add_filter(
                    "CSV, TXT, M3U, JSON, ZIP",
                    &["csv", "tsv", "txt", "m3u", "m3u8", "json", "zip"],
                )
                .pick_files();
            let _ = tx.send(Event::Then(Box::new(move |a: &mut App| {
                a.importing = false;
                if let Some(f) = files {
                    a.take_lists(f);
                }
            })));
        });
    }
    pub(super) fn paste_lists(&mut self) {
        let text = arboard::Clipboard::new().and_then(|mut c| c.get_text());
        let name = tr(self.state.lang, "My list", "Мой список");
        let lists = transfer::read(&text.unwrap_or_default(), name);
        self.lists_came(lists);
    }
    pub(super) fn start_transfer(&mut self, ctx: &egui::Context) {
        let Some(mut session) = self.account.clone() else {
            return;
        };
        let mut work = vec![];
        for (i, x) in self.transfer.lists.iter().enumerate().filter(|x| x.1.take) {
            let rows = x.rows.iter().enumerate();
            let rows = rows.filter(|(_, r)| r.got == transfer::Got::Waiting);
            work.extend(rows.map(|(j, r)| ((i, j), r.clone())));
        }
        let go = Arc::new(AtomicBool::new(true));
        self.transfer.going = Some(go.clone());
        self.transfer.trouble.clear();
        let (tx, ctx) = (self.sender.clone(), ctx.clone());
        // A thread, not the window: Windows stops drawing a minimized one.
        thread::spawn(move || {
            for (at, row) in work {
                let began = std::time::Instant::now();
                if !go.load(Ordering::Relaxed) {
                    return;
                }
                let found = api::search(&mut session, row.query());
                let bad = found.is_err();
                let got = found.map(|page| row.pick(&page.tracks));
                let sent = tx.send(Event::Then(Box::new(move |a: &mut App| {
                    a.row_came(at, &row.title, got);
                })));
                ctx.request_repaint();
                if bad || sent.is_err() {
                    return;
                }
                let pace = Duration::from_secs_f64(transfer_page::PACE);
                thread::sleep(pace.saturating_sub(began.elapsed()));
            }
        });
    }
}
