//! Names on SoundCloud use every alphabet there is, and pictures between the letters. Windows has a
//! font for nearly all of them. Each is read from its folder when the first of its letters comes up.
use super::*;
use egui::{epaint::text::FontPriority, FontData, FontFamily};
use std::{borrow::Cow, sync::Mutex};

/// From, to, and the fonts to try, best first.
const FONTS: &[(u32, u32, &[&str])] = &[
    (0x0530, 0x06FF, &["segoeui.ttf"]),
    (0x0900, 0x0DFF, &["Nirmala.ttc", "Nirmala.ttf"]),
    (0x0E00, 0x0EFF, &["LeelawUI.ttf"]),
    (0x0F00, 0x0FFF, &["himalaya.ttf"]),
    (0x1000, 0x109F, &["mmrtext.ttf"]),
    (0x10A0, 0x10FF, &["segoeui.ttf"]),
    (0x1100, 0x11FF, &["malgun.ttf"]),
    (0x1200, 0x139F, &["ebrima.ttf"]),
    (0x13A0, 0x167F, &["gadugi.ttf"]),
    (0x1780, 0x17FF, &["LeelawUI.ttf"]),
    (0x1800, 0x18AF, &["monbaiti.ttf"]),
    (0x1D00, 0x2BFF, &["segoeui.ttf", "seguiemj.ttf"]),
    (0x2D30, 0x2D7F, &["ebrima.ttf"]),
    (0x2E80, 0x30FF, &["msyh.ttc"]),
    (0x3130, 0x318F, &["malgun.ttf"]),
    (0x3190, 0x9FFF, &["msyh.ttc", "simsun.ttc"]),
    (0xA980, 0xA9DF, &["javatext.ttf"]),
    (0xAC00, 0xD7FF, &["malgun.ttf"]),
    (0xF900, 0xFFEF, &["msyh.ttc", "segoeui.ttf"]),
    (0x1F000, 0x1FAFF, &["seguiemj.ttf"]),
    (0x20000, 0x323AF, &["simsunb.ttf"]),
];
/// What is left: old scripts and rare signs.
const REST: &[&str] = &["seguihis.ttf", "SansSerifCollection.ttf"];

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Shown,
    /// No font has it, or it is a mark without a shape. A box would tell nobody anything.
    Hidden,
    /// Waits for the font with this number, which was read in this frame.
    Trying(usize, u64),
}
#[derive(Default)]
struct Letters {
    seen: HashMap<char, Look>,
    /// Fonts that were read, and in which frame. They can be used from the next one on.
    loaded: HashMap<&'static str, u64>,
}
static LETTERS: Mutex<Option<Letters>> = Mutex::new(None);

fn candidates(c: char) -> impl Iterator<Item = &'static str> {
    let n = c as u32;
    let own = FONTS.iter().filter(move |(a, b, _)| (*a..=*b).contains(&n));
    own.flat_map(|(_, _, names)| names.iter())
        .chain(REST)
        .copied()
}
/// Joiners, directions and the marks that only choose between two looks of the sign before them.
fn shapeless(c: char) -> bool {
    matches!(c as u32,
        0x061C | 0x115F | 0x1160 | 0x17B4 | 0x17B5 | 0x180B..=0x180E | 0x200B..=0x200F
        | 0x202A..=0x202E | 0x2060..=0x206F | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0
        | 0xFFF0..=0xFFFB | 0x1F3FB..=0x1F3FF | 0xE0000..=0xE0FFF)
}
fn load(ctx: &egui::Context, name: &'static str) -> bool {
    let Ok(data) = std::fs::read(std::path::Path::new("C:/Windows/Fonts").join(name)) else {
        return false;
    };
    let families = [
        FontFamily::Proportional,
        FontFamily::Name("desk-semi".into()),
        FontFamily::Name("desk-bold".into()),
    ];
    let families = families.map(|family| egui::epaint::text::InsertFontFamily {
        family,
        priority: FontPriority::Lowest,
    });
    ctx.add_font(egui::epaint::text::FontInsert::new(
        name,
        // Kept until the end anyway. An owned one would be copied once more.
        FontData::from_static(Box::leak(data.into_boxed_slice())),
        families.to_vec(),
    ));
    true
}
impl Letters {
    fn look(&mut self, ctx: &egui::Context, c: char) -> Look {
        let pass = ctx.cumulative_pass_nr();
        let from = match self.seen.get(&c) {
            Some(Look::Trying(n, when)) if *when < pass => n + 1,
            Some(look) => return *look,
            None => 0,
        };
        let there = ctx.fonts(|f| f.has_glyph(&font(14., 500), c));
        let mut look = if there { Look::Shown } else { Look::Hidden };
        if shapeless(c) {
            look = Look::Hidden;
        } else if !there {
            for (n, name) in candidates(c).enumerate().skip(from) {
                // A font of an earlier frame does not have it: nothing to wait for.
                let when =
                    *self
                        .loaded
                        .entry(name)
                        .or_insert_with(|| if load(ctx, name) { pass } else { 0 });
                if when == pass {
                    look = Look::Trying(n, pass);
                    ctx.request_repaint();
                    break;
                }
            }
        }
        #[cfg(feature = "puppet")]
        if look == Look::Hidden && !shapeless(c) {
            puppet::report(&format!("no font for {:x}", c as u32));
        }
        self.seen.insert(c, look);
        look
    }
}
/// The text without what cannot be shown. Latin and Cyrillic pass at once.
pub(super) fn readable<'a>(ctx: &egui::Context, text: &'a str) -> Cow<'a, str> {
    if text.chars().all(|c| c < '\u{530}') {
        return Cow::Borrowed(text);
    }
    let Ok(mut held) = LETTERS.lock() else {
        return Cow::Borrowed(text);
    };
    let letters = held.get_or_insert_with(Letters::default);
    let mut shown = |c: &char| *c < '\u{530}' || letters.look(ctx, *c) == Look::Shown;
    Cow::Owned(text.chars().filter(|c| shown(c)).collect())
}
