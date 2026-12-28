//! One font file: which characters it has, and their glyphs rasterized. And what to do with those that a font lacks.

use crate::canvas::Glyph;
use ab_glyph::{Font, FontRef, OutlinedGlyph, PxScale, ScaleFont, VariableFont as _, point};
use std::{io, path::Path};

/// Fonts asked, in order, for a character that the one in use lacks: symbols, plain emoji, Hebrew and Arabic, then Chinese,
/// Japanese and Korean. None is opened before such a character is on screen.
pub const FALLBACK: &[&str] = &[
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.ttc",
    "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
];

/// The font file mapped read-only and never unmapped: lanza lives for seconds. Reading it instead cost 2.1 ms of the
/// 4.5 ms to the first frame (the 2.5 MB Nerd Font, faulting in a fresh heap buffer page by page); mapped, only the
/// pages of the tables and glyphs in use are touched.
#[allow(unsafe_code)]
fn map(file: &Path) -> io::Result<&'static [u8]> {
    use rustix::mm::{MapFlags, ProtFlags, mmap};
    let f = std::fs::File::open(file)?;
    let len = usize::try_from(f.metadata()?.len()).map_err(|_| io::ErrorKind::FileTooLarge)?;
    if len == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "empty file"));
    }
    // SAFETY: a fresh private read-only mapping of `len` bytes, valid until exit because it is never unmapped. If
    // another process truncated the file meanwhile, reading past its new end raises SIGBUS: the same contract
    // FreeType and fontconfig accept for font files.
    unsafe {
        let p = mmap(std::ptr::null_mut(), len, ProtFlags::READ, MapFlags::PRIVATE, &f, 0)?;
        Ok(std::slice::from_raw_parts(p.cast::<u8>(), len))
    }
}

pub struct Face {
    pub font: FontRef<'static>,
    /// `ab_glyph`'s px scale is the ascent-to-descent height; this turns an em size into it.
    em_to_scale: f32,
}

impl Face {
    pub fn open(file: &Path) -> io::Result<Self> {
        let path = file.display();
        let data = map(file).map_err(|e| io::Error::new(e.kind(), format!("{path}: {e}")))?;
        let mut font = FontRef::try_from_slice(data)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{path}: {e}")))?;
        // A font of every weight starts at its thinnest, as Fedora's Noto Sans CJK does. The others have no such axis.
        font.set_variation(b"wght", 400.0);
        let em_to_scale = font.height_unscaled() / font.units_per_em().unwrap_or(1000.0);
        Ok(Face { font, em_to_scale })
    }

    /// Whether the font draws `c` (glyph 0 is the empty box fonts show for what they lack).
    pub fn has(&self, c: char) -> bool {
        self.font.glyph_id(c).0 != 0
    }

    pub fn scale(&self, em: f32) -> PxScale {
        PxScale::from(em * self.em_to_scale)
    }

    pub fn glyph(&self, id: u32, c: char, em: f32) -> Glyph {
        let scale = self.scale(em);
        let s = self.font.as_scaled(scale);
        let gid = s.glyph_id(c);
        let adv = s.h_advance(gid);
        // A font file can claim any size; one no screen shows is drawn as nothing instead of filling memory.
        let sane =
            |o: &OutlinedGlyph| o.px_bounds().width().max(o.px_bounds().height()) <= crate::glyphcache::MAX_SIDE as f32;
        let Some(o) = self.font.outline_glyph(gid.with_scale_and_position(scale, point(0.0, 0.0))).filter(sane) else {
            return Glyph { id, left: 0, top: 0, w: 0, adv, cov: Vec::new() };
        };
        let b = o.px_bounds();
        let (w, h) = (b.width() as i32, b.height() as i32);
        let mut cov = vec![0u8; (w * h) as usize];
        o.draw(|x, y, v| cov[(y as i32 * w + x as i32) as usize] = (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
        Glyph { id, left: b.min.x as i32, top: b.min.y as i32, w, adv, cov }
    }
}

/// Characters that only tell how to draw or join others: joiners, marks of direction, and choices of emoji or text.
pub fn unseen(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}')
        || matches!(c, '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{e0000}'..='\u{e0fff}')
}
