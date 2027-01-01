//! Skins on the disk: taking them in from OSU, reading their pictures and sounds.
use super::*;
use dress::{Entry, Look, PARTS};
use ghoulcloud::rhythm::GLASS;
use ghoulcloud::skin::{self, Ini, Zip};
use player::Sound;
use rodio::Source as _;
use std::io::{Read, Seek};
use std::path::Path;

/// Skins that come with the app. Whose they are and on what terms: assets/skins/README.md.
/// shortcut: a skin is unpacked once, so a changed file here needs a new id.
const BUILT: [(&str, &[u8]); 8] = [
    (
        "nc-minimalist",
        include_bytes!("../../assets/skins/minimalist.osk"),
    ),
    (
        "nc-classic",
        include_bytes!("../../assets/skins/classic.osk"),
    ),
    ("nc-slate", include_bytes!("../../assets/skins/slate.osk")),
    ("nc-rainby", include_bytes!("../../assets/skins/rainby.osk")),
    ("nc-yr32", include_bytes!("../../assets/skins/yr32.osk")),
    ("nc-clear", include_bytes!("../../assets/skins/clear.osk")),
    ("nc-drum", include_bytes!("../../assets/skins/drum.osk")),
    ("nc-click", include_bytes!("../../assets/skins/click.osk")),
];
fn unpack(to: &Path) {
    static BUSY: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = BUSY.lock().unwrap_or_else(|e| e.into_inner());
    for (id, bytes) in BUILT {
        if !to.join(id).join("skin.json").is_file() {
            if let Some((ini, parts)) = from_archive(std::io::Cursor::new(bytes)) {
                keep(&ini, &parts, to, id);
            }
        }
    }
}

fn folder(app: &App) -> PathBuf {
    app.path.with_file_name("skins")
}
/// Pictures and sounds of a skin by our names, wherever it lies.
type Parts = Vec<(String, Vec<u8>)>;
fn from_archive<R: Read + Seek>(file: R) -> Option<(Ini, Parts)> {
    let mut zip = Zip::open(file)?;
    let names = skin::tidy(zip.names.clone());
    let ini = names.iter().position(|n| n == "skin.ini");
    let ini = ini.and_then(|i| zip.read(i)).unwrap_or_default();
    let ini = Ini::read(&String::from_utf8_lossy(&ini));
    let parts = skin::pick(&names, &ini.prefix).into_iter();
    let parts = parts.filter_map(|(i, n)| Some((n, zip.read(i)?))).collect();
    Some((ini, parts))
}
fn from_folder(path: &Path) -> Option<(Ini, Parts)> {
    let text = std::fs::read(path.join("skin.ini")).unwrap_or_default();
    let ini = Ini::read(&String::from_utf8_lossy(&text));
    // Digits may lie in a folder of their own, named in the prefix.
    let deep = ini.prefix.rsplit_once('/').map(|p| p.0.to_owned());
    let deep = deep.filter(|d| !d.split('/').any(|p| p == ".." || p.contains(':')));
    let mut names = vec![];
    for sub in [Some(String::new()), deep].into_iter().flatten() {
        for f in std::fs::read_dir(path.join(&sub))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = f.file_name().to_string_lossy().into_owned();
            names.push(if sub.is_empty() {
                name
            } else {
                format!("{sub}/{name}")
            });
        }
    }
    let small: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let read = |(i, n): (usize, String)| {
        let from = path.join(&names[i]);
        let fine = from
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() < 20 << 20);
        Some((n, fine.then(|| std::fs::read(from).ok())??))
    };
    let parts = skin::pick(&small, &ini.prefix).into_iter().filter_map(read);
    Some((ini, parts.collect()))
}
fn take(from: &Path, to: &Path) -> Option<String> {
    let (mut ini, parts) = if from.is_dir() {
        from_folder(from)?
    } else {
        from_archive(std::io::BufReader::new(std::fs::File::open(from).ok()?))?
    };
    // What cannot be opened as a picture is not kept. Empty sounds are: they mean silence.
    let good = |(n, b): &(String, Vec<u8>)| !n.ends_with(".png") || stick::read(b).is_some();
    let parts: Parts = parts.into_iter().filter(good).collect();
    if parts.is_empty() {
        return None;
    }
    if ini.name.is_empty() {
        ini.name = from.file_stem()?.to_string_lossy().into_owned();
    }
    let id = ghoulcloud::oauth::pkce_challenge(&format!("{}\n{}", ini.name, ini.author));
    let id = id[..16].to_owned();
    keep(&ini, &parts, to, &id)?;
    Some(id)
}
fn keep(ini: &Ini, parts: &Parts, to: &Path, id: &str) -> Option<()> {
    let (dir, new) = (to.join(id), to.join(format!("{id}.new")));
    let _ = std::fs::remove_dir_all(&new);
    std::fs::create_dir_all(&new).ok()?;
    for (name, bytes) in parts {
        std::fs::write(new.join(name), bytes).ok()?;
    }
    std::fs::write(new.join("skin.json"), serde_json::to_vec(ini).ok()?).ok()?;
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::rename(&new, &dir).ok()
}
fn picture(dir: &Path, name: &str) -> Option<(image::RgbaImage, f32)> {
    for (end, fine) in [("@2x", 2.), ("", 1.)] {
        if let Ok(b) = std::fs::read(dir.join(format!("{name}{end}.png"))) {
            return Some((stick::read(&b)?, fine));
        }
    }
    None
}
fn ini_of(dir: &Path) -> Option<Ini> {
    serde_json::from_slice(&std::fs::read(dir.join("skin.json")).ok()?).ok()
}
/// A circle of it with a number, small.
fn preview(dir: &Path, ini: &Ini) -> egui::ColorImage {
    const SIDE: u32 = 96;
    let mut out = image::RgbaImage::new(SIDE, SIDE);
    let tint = ini.combo.first().copied().unwrap_or([255; 3]);
    let order = if ini.above {
        ["hitcircle", "num-1", "hitcircleoverlay"]
    } else {
        ["hitcircle", "hitcircleoverlay", "num-1"]
    };
    for name in order {
        let Some((mut img, fine)) = picture(dir, name) else {
            continue;
        };
        if name == "hitcircle" {
            for p in img.pixels_mut() {
                (0..3).for_each(|i| p.0[i] = (p.0[i] as u32 * tint[i] as u32 / 255) as u8);
            }
        }
        let k = SIDE as f32 / 128. / fine * if name == "num-1" { 0.8 } else { 1. };
        let size = |n: u32| ((n as f32 * k).round() as u32).clamp(1, SIDE * 2);
        let small = image::imageops::thumbnail(&img, size(img.width()), size(img.height()));
        let at = |n: u32| (SIDE as i64 - n as i64) / 2;
        image::imageops::overlay(&mut out, &small, at(small.width()), at(small.height()));
    }
    stick::color(&out)
}
fn list(dir: &Path) -> Vec<(Entry, egui::ColorImage)> {
    let mut out = vec![];
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (path, id) = (f.path(), f.file_name().to_string_lossy().into_owned());
        if id.contains('.') {
            continue;
        }
        let Some(ini) = ini_of(&path) else { continue };
        let any = |names: &[&str]| {
            let ends = ["@2x.png", ".png", ".wav", ".mp3", ".ogg"];
            let there = |n: &&str| ends.iter().any(|e| path.join(format!("{n}{e}")).is_file());
            names.iter().any(|n| there(n))
        };
        let has = PARTS.map(|p| any(p));
        let entry = Entry {
            id,
            name: ini.name.clone(),
            author: ini.author.clone(),
            has,
            view: None,
        };
        out.push((entry, preview(&path, &ini)));
    }
    let place = |id: &str| BUILT.iter().position(|b| b.0 == id).unwrap_or(BUILT.len());
    out.sort_by_key(|(e, _)| (place(&e.id), e.name.to_lowercase()));
    out
}
/// A file that is there and silent is silent on purpose.
fn sound(dir: &Path, name: &str) -> Option<Arc<Sound>> {
    let path = ["wav", "mp3", "ogg"].map(|e| dir.join(format!("{name}.{e}")));
    let path = path.iter().find(|p| p.is_file())?;
    let mut out = Sound {
        channels: 1,
        rate: player::KNOCK,
        data: vec![],
    };
    if let Ok(tape) = tape::Tape::open(path) {
        (out.channels, out.rate) = (tape.channels().max(1), tape.sample_rate().max(8000));
        // A hit is short. Whole songs under this name are cut.
        out.data = tape
            .take(out.channels as usize * out.rate as usize * 3)
            .collect();
    }
    Some(Arc::new(out))
}
/// Where OSU lies when it is on this PC.
pub(super) fn homes() -> Vec<PathBuf> {
    let mut homes = vec![];
    if let Some(d) = std::env::var_os("LOCALAPPDATA") {
        homes.push(PathBuf::from(d).join("osu!"));
    }
    for d in 'C'..='Z' {
        homes.extend(
            ["osu!", "Games\\osu!", "Program Files\\osu!"].map(|p| format!("{d}:\\{p}").into()),
        );
    }
    homes
}
/// Skins that were downloaded with a browser within the last day.
fn downloads() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("USERPROFILE") else {
        return vec![];
    };
    let dir = std::fs::read_dir(PathBuf::from(home).join("Downloads"));
    let all = dir.into_iter().flatten().flatten().map(|f| f.path());
    let fresh = |p: &PathBuf| {
        let day = Duration::from_secs(24 * 3600);
        let age = p.metadata().and_then(|m| m.modified()).ok();
        p.extension().is_some_and(|e| e.eq_ignore_ascii_case("osk"))
            && age.is_some_and(|t| t.elapsed().map_or(true, |a| a < day))
    };
    all.filter(fresh).collect()
}
fn osu() -> Vec<PathBuf> {
    let homes = homes();
    let skins = homes
        .iter()
        .filter_map(|h| std::fs::read_dir(h.join("Skins")).ok());
    let mut all: Vec<PathBuf> = skins.flatten().flatten().map(|f| f.path()).collect();
    all.retain(|p| p.join("hitcircle.png").is_file() || p.join("hitcircle@2x.png").is_file());
    all
}
impl App {
    pub(super) fn list_skins(&mut self, ctx: &egui::Context) {
        if std::mem::replace(&mut self.skins.asked, true) {
            return;
        }
        let (dir, ctx, tx) = (folder(self), ctx.clone(), self.sender.clone());
        thread::spawn(move || {
            unpack(&dir);
            let (rows, osu, fresh) = (list(&dir), osu(), downloads());
            let _ = tx.send(Event::Then(Box::new(move |app: &mut App| {
                app.skins.osu = osu;
                app.skins.fresh = fresh;
                app.skins.list = rows
                    .into_iter()
                    .map(|(mut e, img)| {
                        let name = format!("skin-{}", e.id);
                        e.view = Some(ctx.load_texture(name, img, Default::default()));
                        e
                    })
                    .collect();
            })));
        });
    }
    pub(super) fn take_skins(&mut self, from: Vec<PathBuf>) {
        if from.is_empty() || std::mem::replace(&mut self.skins.busy, true) {
            return;
        }
        let (dir, tx) = (folder(self), self.sender.clone());
        thread::spawn(move || {
            let took: Vec<Option<String>> = from.iter().map(|f| take(f, &dir)).collect();
            let _ = tx.send(Event::Then(Box::new(move |app: &mut App| {
                app.skins.busy = false;
                app.skins.asked = false;
                app.skins.looks.clear();
                match took.iter().flatten().last() {
                    Some(id) => {
                        app.state.game.skins = std::array::from_fn(|_| id.clone());
                        app.save();
                        app.say("The skin is on.", "Скин добавлен и включён.");
                    }
                    None => app.say(
                        "This is not a skin of OSU.",
                        "Это не скин OSU, или в нём нет ничего для этой игры.",
                    ),
                }
            })));
        });
    }
    pub(super) fn pick_skin(&mut self) {
        if std::mem::replace(&mut self.importing, true) {
            return;
        }
        let tx = self.sender.clone();
        thread::spawn(move || {
            let files = rfd::FileDialog::new()
                .add_filter("OSU (.osk)", &["osk", "zip"])
                .pick_files();
            let _ = tx.send(Event::Then(Box::new(move |app: &mut App| {
                app.importing = false;
                app.take_skins(files.unwrap_or_default());
            })));
        });
    }
    pub(super) fn drop_skin(&mut self, id: &str) {
        let known = self.skins.list.iter().any(|e| e.id == id);
        if known && std::fs::remove_dir_all(folder(self).join(id)).is_ok() {
            self.skins.list.retain(|e| e.id != id);
            self.skins.looks.remove(id);
            for s in self.state.game.skins.iter_mut().filter(|s| *s == id) {
                s.clear();
            }
            self.save();
        }
    }
    /// Everything of one skin, read once.
    pub(super) fn look_of(&mut self, id: &str, ctx: &egui::Context) -> Option<Arc<Look>> {
        if id == GLASS
            || id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        {
            return None;
        }
        if let Some(l) = self.skins.looks.get(id) {
            return Some(l.clone());
        }
        unpack(&folder(self));
        let dir = folder(self).join(id);
        let ini = ini_of(&dir)?;
        let mut pics = HashMap::new();
        for name in PARTS.iter().flat_map(|p| p.iter()) {
            let Some((img, fine)) = picture(&dir, name) else {
                continue;
            };
            let whole = img.width().max(img.height()) as f32;
            let img = stick::fitted(&img, 512);
            let fine = fine * img.width().max(img.height()) as f32 / whole;
            let t = ctx.load_texture(
                format!("{id}-{name}"),
                stick::color(&img),
                Default::default(),
            );
            pics.insert((*name).to_owned(), (t, fine));
        }
        let look = Arc::new(Look {
            pics,
            hit: sound(&dir, "hit"),
            miss: sound(&dir, "miss"),
            ini,
        });
        self.skins.looks.insert(id.into(), look.clone());
        Some(look)
    }
}
