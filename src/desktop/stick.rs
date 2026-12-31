//! Stickers on this PC and on their way to the server: files, the clipboard, decoding with limits.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use club_page::Making;
use ghoulcloud::club;
use image::{codecs::jpeg::JpegEncoder, ImageFormat, RgbaImage};
use std::io::Cursor;

/// The server takes 50 000 letters of base64.
const HEAVY: usize = 37_000;
const SIDE: u32 = 256;

pub(super) fn read(bytes: &[u8]) -> Option<RgbaImage> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    Some(reader.decode().ok()?.to_rgba8())
}
pub(super) fn fitted(img: &RgbaImage, side: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let k = (side as f32 / w.max(h) as f32).min(1.);
    let size = |n: u32| ((n as f32 * k).round() as u32).max(1);
    image::imageops::resize(img, size(w), size(h), image::imageops::FilterType::Lanczos3)
}
/// PNG when something is clear, JPEG for a whole photo, as large as the server takes.
fn packed(img: &RgbaImage) -> Option<Vec<u8>> {
    let clear = img.pixels().any(|p| p.0[3] < 250);
    for side in [SIDE, 200, 150, 110, 80] {
        let small = fitted(img, side);
        let mut out = Cursor::new(vec![]);
        if clear {
            small.write_to(&mut out, ImageFormat::Png).ok()?;
        } else {
            let rgb = image::DynamicImage::ImageRgba8(small).to_rgb8();
            rgb.write_with_encoder(JpegEncoder::new_with_quality(&mut out, 86))
                .ok()?;
        }
        if out.get_ref().len() <= HEAVY {
            return Some(out.into_inner());
        }
    }
    None
}
/// The same name the server gives it.
fn id_of(bytes: &[u8]) -> String {
    ghoulcloud::oauth::pkce_challenge(&STANDARD.encode(bytes))[..22].to_owned()
}
pub(super) fn color(img: &RgbaImage) -> egui::ColorImage {
    let (w, h) = img.dimensions();
    egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw())
}
fn plain(img: &egui::ColorImage) -> Option<RgbaImage> {
    let bytes = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied());
    RgbaImage::from_raw(img.size[0] as u32, img.size[1] as u32, bytes.collect())
}
impl App {
    fn stickers(&self) -> PathBuf {
        self.path.with_file_name("stickers")
    }
    fn sticker_path(&self, id: &str) -> Option<PathBuf> {
        let fine = id.len() == 22
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b));
        fine.then(|| self.stickers().join(format!("{id}.png")))
    }
    pub(super) fn load_shelf(&mut self) {
        if std::mem::replace(&mut self.club.shelf_loaded, true) {
            return;
        }
        let file = self.stickers().join("shelf.json");
        let text = std::fs::read_to_string(file).unwrap_or_default();
        if let Ok(s) = serde_json::from_str(&text) {
            self.club.shelf = s;
        }
    }
    pub(super) fn save_shelf(&mut self) {
        let dir = self.stickers();
        let (file, temp) = (dir.join("shelf.json"), dir.join("shelf.tmp"));
        let done = std::fs::create_dir_all(&dir).and_then(|_| {
            std::fs::write(&temp, serde_json::to_vec(&self.club.shelf)?)?;
            std::fs::rename(&temp, &file)
        });
        if done.is_err() {
            self.say("Changes were not saved.", "Изменения не сохранились.");
        }
    }
    fn preview(&mut self, ctx: &egui::Context, img: RgbaImage) {
        let image = color(&fitted(&img, SIDE));
        let view = ctx.load_texture("sticker-new", image.clone(), Default::default());
        self.club.making = Some(Making {
            image,
            view,
            cut: false,
        });
    }
    pub(super) fn pick_sticker(&mut self, ctx: &egui::Context) {
        if std::mem::replace(&mut self.importing, true) {
            return;
        }
        let (tx, ctx) = (self.sender.clone(), ctx.clone());
        thread::spawn(move || {
            let file = rfd::FileDialog::new()
                .add_filter("PNG, JPG, WebP", &["png", "jpg", "jpeg", "webp"])
                .pick_file();
            let img = file.map(|f| std::fs::read(f).ok().and_then(|b| read(&b)));
            let _ = tx.send(Event::Then(Box::new(move |app: &mut App| {
                app.importing = false;
                match img {
                    Some(Some(img)) => app.preview(&ctx, img),
                    Some(None) => app.say(
                        "This picture could not be read. PNG, JPG and WebP work.",
                        "Эту картинку не удалось открыть. Подойдут PNG, JPG и WebP.",
                    ),
                    None => {}
                }
            })));
        });
    }
    pub(super) fn paste_sticker(&mut self, ctx: &egui::Context) {
        let got = arboard::Clipboard::new().and_then(|mut c| c.get_image());
        let img = got.ok().and_then(|i| {
            RgbaImage::from_raw(i.width as u32, i.height as u32, i.bytes.into_owned())
        });
        match img {
            Some(img) => self.preview(ctx, img),
            None => self.say(
                "There is no picture in the clipboard. Copy one first.",
                "В буфере нет картинки. Сначала скопируй её.",
            ),
        }
    }
    pub(super) fn turn_cut(&mut self, ctx: &egui::Context) {
        let Some(m) = &mut self.club.making else {
            return;
        };
        m.cut = !m.cut;
        let mut shown = m.image.clone();
        if m.cut {
            let [w, h] = shown.size;
            let mut raw: Vec<u8> = shown
                .pixels
                .iter()
                .flat_map(|c| c.to_srgba_unmultiplied())
                .collect();
            if club::cut_out(&mut raw, w, h) {
                shown = egui::ColorImage::from_rgba_unmultiplied([w, h], &raw);
            } else {
                m.cut = false;
                self.say(
                    "The background is not plain enough to cut it out.",
                    "Фон тут неровный, убрать его не получится.",
                );
                return;
            }
        }
        m.view = ctx.load_texture("sticker-new", shown, Default::default());
    }
    pub(super) fn keep_sticker(&mut self, ctx: &egui::Context) {
        let Some(m) = self.club.making.take() else {
            return;
        };
        let made = plain(&m.image).and_then(|mut img| {
            if m.cut {
                let (w, h) = img.dimensions();
                club::cut_out(&mut img, w as usize, h as usize);
            }
            packed(&img)
        });
        let Some(bytes) = made else {
            self.say(
                "The sticker could not be made.",
                "Стикер сделать не получилось.",
            );
            return;
        };
        let id = id_of(&bytes);
        if self.write_sticker(&id, &bytes) {
            if let Some(img) = read(&bytes) {
                let t = ctx.load_texture(format!("sticker-{id}"), color(&img), Default::default());
                self.club.pictures.insert(id.clone(), Some(t));
            }
            self.club.shelf.keep(&id);
            self.save_shelf();
        }
    }
    fn write_sticker(&mut self, id: &str, bytes: &[u8]) -> bool {
        let Some(path) = self.sticker_path(id) else {
            return false;
        };
        let done =
            std::fs::create_dir_all(self.stickers()).and_then(|_| std::fs::write(path, bytes));
        if done.is_err() {
            self.say("Changes were not saved.", "Изменения не сохранились.");
        }
        done.is_ok()
    }
    /// The picture as the server wants it.
    pub(super) fn sticker_file(&self, id: &str) -> Option<String> {
        std::fs::read(self.sticker_path(id)?)
            .ok()
            .map(|b| STANDARD.encode(b))
    }
    /// From this PC, or from the server when somebody else sent it.
    pub(super) fn want_sticker(&mut self, id: &str, ctx: &egui::Context) {
        if let Some(b) = self.sticker_path(id).and_then(|p| std::fs::read(p).ok()) {
            if let Some(img) = read(&b) {
                let t = ctx.load_texture(format!("sticker-{id}"), color(&img), Default::default());
                self.club.pictures.insert(id.into(), Some(t));
                return;
            }
        }
        let (name, ctx) = (id.to_owned(), ctx.clone());
        let body = serde_json::json!({ "op": "sticker", "id": id });
        self.club_call(body, move |a: &mut App, r| {
            let png = r.ok().and_then(|v| v["png"].as_str().map(str::to_owned));
            let bytes = png.and_then(|p| STANDARD.decode(p).ok());
            // The name is the picture's own: another one under it is not shown.
            let bytes = bytes.filter(|b| id_of(b) == name);
            let Some(img) = bytes.as_ref().and_then(|b| read(b)) else {
                return;
            };
            let t = ctx.load_texture(format!("sticker-{name}"), color(&img), Default::default());
            a.club.pictures.insert(name.clone(), Some(t));
            a.club.raw.insert(name, bytes.unwrap_or_default());
        });
    }
    /// One that somebody sent goes into the listener's own folder.
    pub(super) fn store_sticker(&mut self, id: &str) -> bool {
        if self.sticker_path(id).is_some_and(|p| p.is_file()) {
            return true;
        }
        match self.club.raw.get(id).cloned() {
            Some(b) => self.write_sticker(id, &b),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_photo_becomes_light_and_stays_a_picture() {
        let noisy = RgbaImage::from_fn(900, 600, |x, y| {
            image::Rgba([(x * 7 ^ y * 13) as u8, (x * y) as u8, (x ^ y) as u8, 255])
        });
        let b = packed(&noisy).unwrap();
        assert!(b.len() <= HEAVY && b.starts_with(&[0xFF, 0xD8]));
        let back = read(&b).unwrap();
        assert!(back.width() > back.height());
        let clear =
            RgbaImage::from_fn(400, 400, |x, _| image::Rgba([200, 20, 20, (x % 256) as u8]));
        let b = packed(&clear).unwrap();
        assert!(b.starts_with(&[0x89, b'P']) && b.len() <= HEAVY);
        assert_eq!(id_of(&b).len(), 22);
        assert!(read(b"<svg>").is_none());
    }
}
