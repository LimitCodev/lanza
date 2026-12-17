//! Text: glyphs rasterized from the font file on first use and kept, laid out on a single line, cut with an ellipsis.

use crate::canvas::{Brush, Glyph};
use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
};

/// Fonts tried in order when none is given: the Nerd Font has the icons; the rest are common monospace fonts, at
/// their paths on Arch, Debian/Ubuntu and Fedora. Read directly, so no fontconfig lookup at start.
pub const CANDIDATES: &[&str] = &[
    "/usr/share/fonts/TTF/JetBrainsMonoNerdFont-Regular.ttf",
    "/usr/share/fonts/TTF/JetBrainsMono-Regular.ttf",
    "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf",
    "/usr/share/fonts/jetbrains-mono-fonts/JetBrainsMono-Regular.otf",
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono.ttf",
    "/usr/share/fonts/noto/NotoSansMono-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf",
    "/usr/share/fonts/google-noto/NotoSansMono-Regular.ttf",
    "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
    "/usr/share/fonts/liberation-mono-fonts/LiberationMono-Regular.ttf",
];

/// The font file: `--font`, else `LANZA_FONT`, else the first of `CANDIDATES` that exists.
pub fn find(arg: Option<&str>, env: Option<&str>) -> Result<PathBuf, String> {
    find_in(arg, env, CANDIDATES)
}

pub fn find_in(arg: Option<&str>, env: Option<&str>, candidates: &[&str]) -> Result<PathBuf, String> {
    // A font asked for by name must exist: falling back silently would hide the typo.
    if let Some(p) = arg.or(env) {
        return if Path::new(p).is_file() {
            Ok(p.into())
        } else {
            Err(format!("{}: {p}", crate::msg::get().font_missing))
        };
    }
    candidates.iter().map(PathBuf::from).find(|p| p.is_file()).ok_or_else(|| crate::msg::get().no_font.into())
}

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

pub struct Fonts {
    face: FontRef<'static>,
    /// `ab_glyph`'s px scale is the ascent-to-descent height; this turns an em size into it.
    em_to_scale: f32,
    cache: HashMap<(char, u32), Glyph>,
    /// The font file's path and stamp: the glyph cache on disk is valid only for this file.
    key: String,
    /// How many glyphs came from the disk cache; more at exit means it is worth saving again.
    loaded: usize,
}

impl Fonts {
    pub fn load(file: &Path) -> io::Result<Self> {
        let path = file.display();
        let data = map(file).map_err(|e| io::Error::new(e.kind(), format!("{path}: {e}")))?;
        let face = FontRef::try_from_slice(data)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{path}: {e}")))?;
        let em_to_scale = face.height_unscaled() / face.units_per_em().unwrap_or(1000.0);
        let key = format!("{} {}", file.display(), crate::cache::stamp(file));
        Ok(Fonts { face, em_to_scale, cache: HashMap::new(), key, loaded: 0 })
    }

    /// Fills the glyph cache from the one an earlier run saved for the same font file.
    pub fn load_cache(&mut self) {
        let Some(b) = crate::cache::path("glyphs").and_then(|p| std::fs::read(p).ok()) else { return };
        for (c, em, mut g) in crate::glyphcache::decode(&b, &self.key).unwrap_or_default() {
            g.id = self.cache.len() as u32;
            self.cache.entry((c, em)).or_insert(g);
        }
        self.loaded = self.cache.len();
    }

    /// Saves the glyphs at the sizes in `ems` when this run rasterized new ones.
    pub fn save_cache(&self, ems: &[f32]) {
        if self.cache.len() == self.loaded {
            return;
        }
        let bits: Vec<u32> = ems.iter().map(|e| e.to_bits()).collect();
        let mut v: Vec<_> =
            self.cache.iter().filter(|((_, em), _)| bits.contains(em)).map(|(&(c, em), g)| (c, em, g)).collect();
        v.sort_by_key(|&(c, em, _)| (em, c));
        crate::cache::save("glyphs", &crate::glyphcache::encode(&self.key, &v));
    }

    /// Whether the font draws `c` (glyph 0 is the empty box fonts show for what they lack).
    pub fn has(&self, c: char) -> bool {
        self.face.glyph_id(c).0 != 0
    }

    fn scale(&self, em: f32) -> PxScale {
        PxScale::from(em * self.em_to_scale)
    }

    /// Ascent and descent (negative) in pixels.
    pub fn metrics(&self, em: f32) -> (f32, f32) {
        let s = self.face.as_scaled(self.scale(em));
        (s.ascent(), s.descent())
    }

    /// The baseline that centers a line of `em` text in a box `h` tall starting at `y`.
    pub fn baseline(&self, em: f32, y: i32, h: i32) -> i32 {
        let (a, d) = self.metrics(em);
        y + ((h as f32 + a + d) / 2.0).round() as i32
    }

    /// Rasterizes the glyphs app names use most, at each size in `ems`, until `stop()` says the list is ready. The
    /// main thread would only wait for the other thread meanwhile; this moves most of the first frame's glyph work
    /// into that wait.
    pub fn warm(&mut self, ems: &[f32], stop: impl Fn() -> bool) {
        const COMMON: &str = "eaoinrstlcdumpbghvfykwzjxqCSAMBTPGDLEFRNIVKOWXHJQUYZ 0123456789.-…";
        for &em in ems {
            for c in COMMON.chars() {
                if stop() {
                    return;
                }
                self.glyph(c, em);
            }
        }
    }

    fn glyph(&mut self, c: char, em: f32) -> &Glyph {
        let scale = self.scale(em);
        let face = &self.face;
        let id = self.cache.len() as u32;
        self.cache.entry((c, em.to_bits())).or_insert_with(|| {
            let s = face.as_scaled(scale);
            let gid = s.glyph_id(c);
            let adv = s.h_advance(gid);
            let Some(o) = face.outline_glyph(gid.with_scale_and_position(scale, point(0.0, 0.0))) else {
                return Glyph { id, left: 0, top: 0, w: 0, adv, cov: Vec::new() };
            };
            let b = o.px_bounds();
            let (w, h) = (b.width() as i32, b.height() as i32);
            let mut cov = vec![0u8; (w * h) as usize];
            o.draw(|x, y, v| cov[(y as i32 * w + x as i32) as usize] = (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            Glyph { id, left: b.min.x as i32, top: b.min.y as i32, w, adv, cov }
        })
    }

    pub fn width(&mut self, em: f32, text: &str) -> i32 {
        text.chars().map(|c| self.glyph(c, em).adv).sum::<f32>().round() as i32
    }

    /// Draws `text` from `x` on `base`, never past `max_x`: a line too long ends in `…`. Chars whose `lit` flag is set
    /// are drawn in `lit_rgb`. Returns where the pen stopped.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        cv: &mut impl Brush,
        x: i32,
        base: i32,
        em: f32,
        text: &str,
        rgb: u32,
        lit: &[bool],
        lit_rgb: u32,
        max_x: i32,
    ) -> i32 {
        let fits = x + self.width(em, text) <= max_x;
        let room = if fits { max_x } else { max_x - self.width(em, "…") };
        let mut pen = x as f32;
        for (i, c) in text.chars().enumerate() {
            let color = if lit.get(i) == Some(&true) { lit_rgb } else { rgb };
            if !self.put(cv, &mut pen, base, em, c, color, room) {
                self.put(cv, &mut pen, base, em, '…', rgb, max_x);
                break;
            }
        }
        pen.round() as i32
    }

    #[allow(clippy::too_many_arguments)]
    fn put(&mut self, cv: &mut impl Brush, pen: &mut f32, base: i32, em: f32, c: char, rgb: u32, max_x: i32) -> bool {
        let g = self.glyph(c, em);
        if *pen + g.adv > max_x as f32 + 0.5 {
            return false;
        }
        cv.glyph_at(g, pen.round() as i32, base, rgb);
        *pen += g.adv;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> String {
        let p = std::env::temp_dir().join(format!("lanza-test-{}-{name}", std::process::id()));
        std::fs::write(&p, b"x").unwrap();
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn missing_font_names_path() {
        let e = find_in(Some("/no/x.ttf"), None, &[]).unwrap_err();
        assert!(e.contains("/no/x.ttf"), "{e}");
        let e = find_in(None, Some("/no/y.ttf"), &[]).unwrap_err();
        assert!(e.contains("/no/y.ttf"), "{e}");
    }

    #[test]
    fn arg_beats_env_beats_candidates() {
        let (a, e, c) = (tmp("a"), tmp("e"), tmp("c"));
        assert_eq!(find_in(Some(&a), Some(&e), &[&c]).unwrap(), PathBuf::from(&a));
        assert_eq!(find_in(None, Some(&e), &[&c]).unwrap(), PathBuf::from(&e));
        assert_eq!(find_in(None, None, &["/no/z.ttf", &c]).unwrap(), PathBuf::from(&c));
    }

    #[test]
    fn nothing_found_names_the_flag() {
        let e = find_in(None, None, &["/no/z.ttf"]).unwrap_err();
        assert!(e.contains("--font"), "{e}");
    }
}
