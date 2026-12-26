use super::*;
const AUDIO_EXTENSIONS: &[&str] = &["mp3", "wav", "flac", "ogg", "m4a", "aac"];
const MAX_IMPORT_BATCH: usize = 2000;

fn read_track(path: PathBuf) -> Result<Track, String> {
    if !path.is_file() {
        return Err("Not an available local file".into());
    }
    let mut track = Track::local(path.clone());
    let Ok(file) = lofty::read_from_path(&path) else {
        // Damaged tags do not make music unplayable. Ask the real decoder.
        track.seconds = player::plays(&path)?.map(|d| d.as_secs());
        return Ok(track);
    };
    let duration = file.properties().duration();
    if !duration.is_zero() {
        track.seconds = Some(duration.as_secs());
    }
    if let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) {
        if let Some(title) = tag.title().filter(|s| !s.trim().is_empty()) {
            track.title = title.into_owned();
        }
        if let Some(artist) = tag.artist().filter(|s| !s.trim().is_empty()) {
            track.artist = artist.into_owned();
        }
    }
    Ok(track)
}

/// Files as they are, folders with everything inside. Links to other folders are not followed.
fn music_in(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut out = vec![];
    let mut todo: Vec<(PathBuf, u32)> = paths.into_iter().rev().map(|p| (p, 0)).collect();
    while let Some((p, depth)) = todo.pop() {
        if out.len() >= MAX_IMPORT_BATCH {
            break;
        }
        if p.is_dir() {
            if depth > 8 || depth > 0 && p.is_symlink() {
                continue;
            }
            let mut inside: Vec<PathBuf> = std::fs::read_dir(&p)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .collect();
            inside.sort();
            todo.extend(inside.into_iter().rev().map(|p| (p, depth + 1)));
        } else if p.extension().is_some_and(|e| {
            AUDIO_EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str())
        }) && seen.insert(p.clone())
        {
            out.push(p);
        }
    }
    out
}

fn read_local_cover(path: PathBuf) -> Result<egui::ColorImage, String> {
    let result = (|| {
        let tagged = lofty::read_from_path(path).ok()?;
        let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
        let art = tag.pictures().first()?;
        if art.data().len() > 12 * 1024 * 1024 {
            return None;
        }
        let mut reader = image::ImageReader::new(std::io::Cursor::new(art.data()))
            .with_guessed_format()
            .ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        let img = reader.decode().ok()?.thumbnail(256, 256).to_rgba8();
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 {
            return None;
        }
        Some(egui::ColorImage::from_rgba_unmultiplied(
            [w as usize, h as usize],
            img.as_raw(),
        ))
    })();
    result.ok_or_else(|| "No readable embedded cover".into())
}

impl App {
    // One bounded worker, never spawn a thread for each selected file.
    pub(super) fn import_paths(&mut self, paths: Vec<PathBuf>) {
        if self.importing {
            self.say(
                "Still adding the previous files.",
                "Прошлые файлы ещё добавляются.",
            );
            return;
        }
        self.page = Page::Library;
        self.library_filter.clear();
        self.library_sort = 0;
        self.importing = true;
        let tx = self.sender.clone();
        thread::spawn(move || {
            let mut rows = vec![];
            let mut rejected = 0;
            for path in music_in(paths) {
                match read_track(path) {
                    Ok(track) => rows.push(track),
                    Err(_) => rejected += 1,
                }
            }
            // Newest first is the library order, so the first file of a folder ends up on top.
            rows.reverse();
            let _ = tx.send(Event::Imported(rows, rejected));
        });
    }

    pub(super) fn track_art(
        &mut self,
        ui: &mut egui::Ui,
        size: Vec2,
        p: Palette,
        index: usize,
        track: &Track,
    ) {
        if !self.covers.contains_key(&track.id)
            && !self.cover_inflight.contains(&track.id)
            && self.cover_inflight.len() < 3
            && ui.is_rect_visible(Rect::from_min_size(ui.next_widget_position(), size))
        {
            let local = match &track.source {
                Source::Local(path) => Some(path.clone()),
                _ => None,
            };
            if local.is_some() || track.cover_url.is_some() {
                let id = track.id.clone();
                let url = track.cover_url.clone();
                let tx = self.sender.clone();
                self.cover_inflight.insert(id.clone());
                thread::spawn(move || {
                    let result = if let Some(path) = local {
                        read_local_cover(path)
                    } else if let Some(url) = url {
                        api::fetch_artwork(&url)
                    } else {
                        Err("No artwork".into())
                    };
                    let _ = tx.send(Event::Cover(id, result));
                });
            }
        }
        if let Some(Some(tex)) = self.covers.get(&track.id) {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let original = tex.size_vec2();
            let aspect = original.x / original.y;
            let target = size.x / size.y;
            let uv = if aspect > target {
                let half = target / aspect * 0.5;
                Rect::from_min_max(Pos2::new(0.5 - half, 0.), Pos2::new(0.5 + half, 1.))
            } else {
                let half = aspect / target * 0.5;
                Rect::from_min_max(Pos2::new(0., 0.5 - half), Pos2::new(1., 0.5 + half))
            };
            let picture = egui::epaint::RectShape::filled(rect, cover_round(size), C::WHITE);
            ui.painter().add(picture.with_texture(tex.id(), uv));
            motion::over(ui.painter(), rect, p);
            return;
        }
        if track.id.starts_with("user:") {
            // Somebody without a picture: the first letter of the name.
            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
            let ground = mix(p.card, p.soft, 0.16);
            ui.painter().rect_filled(r, cover_round(size), ground);
            let first: String = track
                .title
                .chars()
                .take(1)
                .flat_map(char::to_uppercase)
                .collect();
            let high = size.y * 0.42;
            fit(
                ui.painter(),
                r,
                &first,
                high,
                700,
                p.soft,
                egui::Align2::CENTER_CENTER,
            );
        } else {
            artwork(ui, size, p, index);
        }
        motion::over(ui.painter(), ui.min_rect(), p);
    }
    pub(super) fn want_logo(&mut self) {
        if self.covers.contains_key(LOGO) || !self.cover_inflight.insert(LOGO.into()) {
            return;
        }
        let tx = self.sender.clone();
        thread::spawn(move || {
            let _ = tx.send(Event::Cover(LOGO.into(), api::fetch_logo()));
        });
    }
    /// The Windows file dialog has its own thread: the window and the player keep working behind it.
    pub(super) fn import(&mut self) {
        if self.importing {
            return;
        }
        self.importing = true;
        let tx = self.sender.clone();
        thread::spawn(move || {
            let paths = rfd::FileDialog::new()
                .add_filter("Audio", AUDIO_EXTENSIONS)
                .pick_files()
                .unwrap_or_default();
            let _ = tx.send(Event::Picked(paths));
        });
    }
}
