//! Letters from a font, or the listener's own picture, as a flat shape for the glass.
use super::*;
use ab_glyph::{point, Font, FontArc, PxScale, ScaleFont};
use ghoulcloud::mark::{self, Hand, Kind, Mark, FLAT, SPAN};

use windows::{
    core::{Interface, HSTRING, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        },
        UI::{
            Shell::{
                FOLDERID_Desktop, IShellLinkW, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT,
            },
            WindowsAndMessaging::*,
        },
    },
};

const fn file(icon: bool) -> &'static str {
    if icon {
        "icon.png"
    } else {
        "mark.png"
    }
}

fn windows(name: &str) -> Option<FontArc> {
    let data = std::fs::read(std::path::Path::new("C:/Windows/Fonts").join(name)).ok()?;
    FontArc::try_from_vec(data).ok()
}
fn round() -> Option<FontArc> {
    FontArc::try_from_slice(include_bytes!("../../assets/rubik/Bold.ttf")).ok()
}
fn letters(text: &str, hand: Hand) -> Option<Vec<u8>> {
    let own = match hand {
        Hand::Round => round(),
        Hand::Poster => windows("impact.ttf"),
        Hand::Pen => windows("segoescb.ttf"),
        Hand::Book => windows("georgiaz.ttf"),
        Hand::Comic => windows("comicbd.ttf"),
    };
    let mut fonts: Vec<FontArc> = own.or_else(round).into_iter().collect();
    // A letter this font does not have comes from another one.
    let mut chosen = vec![];
    let mut more = ["segoeuib.ttf", "seguisym.ttf", "seguiemj.ttf"].into_iter();
    for c in text.chars() {
        let mut i = 0;
        loop {
            if i == fonts.len() {
                match more.next() {
                    Some(name) => fonts.extend(windows(name)),
                    None => break,
                }
                continue;
            }
            if fonts[i].glyph_id(c).0 != 0 {
                chosen.push((i, c));
                break;
            }
            i += 1;
        }
    }
    let set = |scale: f32| {
        let (mut x, mut out) = (0., vec![]);
        for (i, c) in &chosen {
            let f = fonts[*i].as_scaled(PxScale::from(scale));
            let id = f.glyph_id(*c);
            let glyph = id.with_scale_and_position(scale, point(x, 0.));
            x += f.h_advance(id);
            out.extend(f.outline_glyph(glyph));
        }
        out
    };
    let bounds = |all: &[ab_glyph::OutlinedGlyph]| {
        all.iter()
            .map(|g| g.px_bounds())
            .reduce(|a, b| ab_glyph::Rect {
                min: point(a.min.x.min(b.min.x), a.min.y.min(b.min.y)),
                max: point(a.max.x.max(b.max.x), a.max.y.max(b.max.y)),
            })
    };
    // Once to see how large they are, once in the size that fills the place.
    let first = bounds(&set(200.))?;
    let one = FLAT as f32 / SPAN;
    let fit = (one * 1.18 / first.width()).min(one * 0.96 / first.height());
    let all = set(200. * fit);
    let r = bounds(&all)?;
    let middle = FLAT as f32 * 0.5;
    let (left, top) = (
        middle - (r.min.x + r.max.x) * 0.5,
        middle - (r.min.y + r.max.y) * 0.5,
    );
    let mut flat = vec![255u8; FLAT * FLAT * 4];
    flat.chunks_exact_mut(4).for_each(|p| p[3] = 0);
    for g in all {
        let at = g.px_bounds().min;
        g.draw(|x, y, c| {
            let x = (at.x + left).round() as i32 + x as i32;
            let y = (at.y + top).round() as i32 + y as i32;
            if (0..FLAT as i32).contains(&x) && (0..FLAT as i32).contains(&y) {
                let p = &mut flat[(y as usize * FLAT + x as usize) * 4 + 3];
                *p = (*p).max((c * 255.) as u8);
            }
        });
    }
    Some(flat)
}
fn decode(path: &std::path::Path, size: u32) -> Option<image::RgbaImage> {
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let small = reader
        .decode()
        .ok()?
        .resize(size, size, image::imageops::FilterType::Triangle);
    Some(small.to_rgba8())
}
fn picture(path: &std::path::Path) -> Option<Vec<u8>> {
    let img = decode(path, (FLAT as f32 / SPAN) as u32)?;
    let (w, h) = img.dimensions();
    // Without holes of its own the picture gets round corners.
    let whole = img.pixels().all(|p| p.0[3] > 250);
    let round = w.min(h) as f32 * 0.24;
    let mut flat = vec![0u8; FLAT * FLAT * 4];
    let (left, top) = ((FLAT as u32 - w) / 2, (FLAT as u32 - h) / 2);
    for (x, y, p) in img.enumerate_pixels() {
        let mut c = p.0;
        let deep = |v: u32, n: u32| (round - (v.min(n - 1 - v)) as f32).max(0.);
        if whole && deep(x, w).hypot(deep(y, h)) > round {
            c[3] = 0;
        }
        let i = ((top + y) as usize * FLAT + (left + x) as usize) * 4;
        flat[i..i + 4].copy_from_slice(&c);
    }
    Some(flat)
}
fn png(img: &image::RgbaImage, n: u32) -> Option<Vec<u8>> {
    let small = image::imageops::resize(img, n, n, image::imageops::FilterType::Lanczos3);
    let mut out = std::io::Cursor::new(vec![]);
    small.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}
impl App {
    /// The window and the glass learn about another mark, and draw the paw when it cannot be made.
    pub(super) fn follow_mark(&mut self, ctx: &egui::Context) {
        if self.told_mark == self.state.mark {
            return;
        }
        self.told_mark = self.state.mark.clone();
        let m = &self.told_mark;
        let flat = match m.kind {
            Kind::Paw => None,
            Kind::Cloud => Some(mark::cloud()),
            Kind::Letters => letters(&m.shown(), m.hand),
            Kind::Picture => picture(&self.path.with_file_name(file(false))),
        };
        let colored = m.kind == Kind::Picture;
        let shape = flat.map(|f| mark::cut(&f, m.hollow && !colored, colored));
        plain_mark(ctx, shape.as_ref());
        lens::mark(shape);
    }
    /// The picture of the program as it is chosen now.
    fn icon_now(&self) -> image::RgbaImage {
        let m = &self.state.icon;
        let flat = match m.kind {
            Kind::Paw => None,
            Kind::Cloud => Some(mark::cloud()),
            Kind::Letters => letters(&m.shown(), m.hand),
            Kind::Picture => None,
        };
        let size = mark::ICON as u32;
        if let Some(flat) = flat {
            let made = mark::icon(&mark::cut(&flat, m.hollow, false));
            if let Some(img) = image::RgbaImage::from_raw(size, size, made) {
                return img;
            }
        }
        if m.kind == Kind::Picture {
            if let Some(img) = decode(&self.path.with_file_name(file(true)), size) {
                let mut whole = image::RgbaImage::new(size, size);
                let (w, h) = img.dimensions();
                image::imageops::overlay(
                    &mut whole,
                    &img,
                    ((size - w) / 2) as i64,
                    ((size - h) / 2) as i64,
                );
                return whole;
            }
        }
        let own = native_icon();
        image::RgbaImage::from_raw(own.width, own.height, own.rgba).unwrap_or_default()
    }
    /// The title bar, the taskbar and Alt+Tab show it at once.
    pub(super) fn follow_icon(&mut self, ctx: &egui::Context) {
        if self.told_icon.as_ref() == Some(&self.state.icon) {
            return;
        }
        let first = self.told_icon.is_none();
        self.told_icon = Some(self.state.icon.clone());
        let img = self.icon_now();
        // Twice as large as it is shown.
        let small = image::imageops::resize(&img, 92, 92, image::imageops::FilterType::Lanczos3);
        let view = egui::ColorImage::from_rgba_unmultiplied([92, 92], small.as_raw());
        self.icon_view = Some(ctx.load_texture("icon", view, Default::default()));
        let window = HWND(self.window as *mut _);
        if self.window != 0 {
            for (kind, side) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
                // Safe: the bytes live until the call is over, Windows makes its own copy.
                unsafe {
                    let n = GetSystemMetrics(side).max(16) as u32;
                    let Some(png) = png(&img, n) else { continue };
                    let made = CreateIconFromResourceEx(
                        &png,
                        true,
                        0x0003_0000,
                        n as i32,
                        n as i32,
                        LR_DEFAULTCOLOR,
                    );
                    if let Ok(icon) = made {
                        let old = SendMessageW(
                            window,
                            WM_SETICON,
                            WPARAM(kind as usize),
                            LPARAM(icon.0 as isize),
                        );
                        if old.0 != 0 {
                            let _ = DestroyIcon(HICON(old.0 as *mut _));
                        }
                    }
                }
            }
        }
        // A shortcut made here before follows. One the listener deleted does not come back.
        if !first && self.shortcut().is_some_and(|p| p.exists()) {
            let _ = self.write_shortcut();
        }
    }
    /// The title of the window, and with it the taskbar and the shortcut made here before.
    pub(super) fn follow_name(&mut self, ctx: &egui::Context) {
        let name = self.state.discord.name();
        if self.told_name == name {
            return;
        }
        let before = self
            .shortcut()
            .filter(|p| !self.told_name.is_empty() && p.exists());
        self.told_name = name;
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.told_name.clone()));
        if let (Some(old), Some(new)) = (before, self.shortcut()) {
            // Never over a file that is there already.
            if !new.exists() && std::fs::rename(old, new).is_ok() {
                let _ = self.write_shortcut();
            }
        }
    }
    fn shortcut(&self) -> Option<PathBuf> {
        let desk = match api::other_profile() {
            Some(test) => test,
            None => unsafe {
                let raw = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok()?;
                let path = raw.to_string().ok();
                windows::Win32::System::Com::CoTaskMemFree(Some(raw.0 as *const _));
                PathBuf::from(path?)
            },
        };
        let name = self.told_name.replace(|c| "<>:\"/\\|?*".contains(c), " ");
        Some(desk.join(format!("{}.lnk", name.trim().trim_end_matches('.'))))
    }
    fn write_shortcut(&self) -> Option<()> {
        let img = self.icon_now();
        let mut parts = vec![];
        for n in [256, 64, 48, 32, 16] {
            parts.push((n, png(&img, n)?));
        }
        // Explorer remembers pictures by the name of the file: another picture needs another name.
        use sha2::Digest;
        let sum = sha2::Sha256::digest(img.as_raw());
        let name = format!(
            "icon-{:02x}{:02x}{:02x}{:02x}.ico",
            sum[0], sum[1], sum[2], sum[3]
        );
        let ico = self.path.with_file_name(name);
        std::fs::write(&ico, mark::ico(&parts)).ok()?;
        let exe = std::env::current_exe().ok()?;
        let to = self.shortcut()?;
        let name = self.told_name.clone();
        let text = |p: &std::path::Path| HSTRING::from(p.as_os_str());
        // On a thread of its own: the window's thread belongs to another kind of COM.
        thread::spawn(move || unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
            let done = (|| -> windows::core::Result<()> {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(&text(&exe))?;
                if let Some(dir) = exe.parent() {
                    link.SetWorkingDirectory(&text(dir))?;
                }
                link.SetIconLocation(&text(&ico), 0)?;
                link.SetDescription(&HSTRING::from(&name))?;
                let file: IPersistFile = link.cast()?;
                file.Save(PCWSTR(text(&to).as_ptr()), true)
            })();
            CoUninitialize();
            done.ok()
        })
        .join()
        .ok()?
    }
    pub(super) fn make_shortcut(&mut self) {
        if self.write_shortcut().is_some() {
            self.say(
                "The shortcut is on the desktop.",
                "Ярлык лежит на рабочем столе.",
            );
        } else {
            self.say(
                "The shortcut could not be made.",
                "Ярлык создать не получилось.",
            );
        }
    }
    /// A copy goes next to the settings, so the original may be moved or deleted.
    pub(super) fn pick_mark(&mut self, icon: bool) {
        if std::mem::replace(&mut self.importing, true) {
            return;
        }
        let tx = self.sender.clone();
        let to = self.path.with_file_name(file(icon));
        thread::spawn(move || {
            let from = rfd::FileDialog::new()
                .add_filter("PNG, JPG, WebP", &["png", "jpg", "jpeg", "webp"])
                .pick_file();
            let done = from.map(|from| {
                let img = decode(&from, 512)?;
                let temp = to.with_extension("tmp");
                img.save_with_format(&temp, image::ImageFormat::Png).ok()?;
                std::fs::rename(&temp, &to).ok()
            });
            let _ = tx.send(Event::Then(Box::new(move |app: &mut App| {
                app.importing = false;
                match done {
                    Some(Some(())) => {
                        let mark = if icon {
                            &mut app.state.icon
                        } else {
                            &mut app.state.mark
                        };
                        *mark = Mark {
                            kind: Kind::Picture,
                            picture: mark.picture.wrapping_add(1),
                            ..mark.clone()
                        };
                        app.save();
                    }
                    Some(None) => app.say(
                        "This picture could not be read. PNG, JPG and WebP work.",
                        "Эту картинку не удалось открыть. Подойдут PNG, JPG и WebP.",
                    ),
                    None => {}
                }
            })));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn letters_fill_the_place() {
        for (text, hand) in [("Z", Hand::Round), ("7", Hand::Poster), ("Жук", Hand::Pen)] {
            let flat = letters(text, hand).unwrap();
            let there = flat.chunks_exact(4).filter(|p| p[3] > 127).count();
            assert!(there > FLAT * FLAT / 20, "{text} {there}");
        }
        assert!(letters("", Hand::Round).is_none());
    }
}
