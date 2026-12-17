//! Text: glyphs rasterized from the font file on first use and kept, laid out on a single line, cut with an ellipsis.

use crate::canvas::Canvas;
use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};
use std::{collections::HashMap, io, path::{Path, PathBuf}};

/// Fonts tried in order when none is given: the Nerd Font has the icons; the rest are common monospace fonts, at
/// their paths on Arch, Debian/Ubuntu and Fedora. Read directly, so no fontconfig lookup at start.
pub const CANDIDATAS: &[&str] = &[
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

/// The font file: `--fuente`, else `LANZA_FUENTE`, else the first of `CANDIDATAS` that exists.
pub fn buscar(arg: Option<&str>, env: Option<&str>) -> Result<PathBuf, String> {
    buscar_en(arg, env, CANDIDATAS)
}

pub fn buscar_en(arg: Option<&str>, env: Option<&str>, candidatas: &[&str]) -> Result<PathBuf, String> {
    // A font asked for by name must exist: falling back silently would hide the typo.
    if let Some(p) = arg.or(env) {
        return if Path::new(p).is_file() { Ok(p.into()) } else { Err(format!("no existe la fuente {p}")) };
    }
    candidatas.iter().map(PathBuf::from).find(|p| p.is_file()).ok_or_else(|| {
        "no se encontró ninguna fuente monoespaciada (JetBrains Mono, DejaVu Sans Mono, Noto Sans Mono, Liberation Mono); \
         indica una con --fuente RUTA o LANZA_FUENTE"
            .into()
    })
}

struct Glyph {
    left: i32,
    top: i32,
    w: i32,
    adv: f32,
    cov: Vec<u8>,
}

pub struct Fonts {
    face: FontVec,
    /// ab_glyph's px scale is the ascent-to-descent height; this turns an em size into it.
    em_to_scale: f32,
    cache: HashMap<(char, u32), Glyph>,
}

impl Fonts {
    pub fn load(file: &Path) -> io::Result<Self> {
        let path = file.display();
        // shortcut: reads the whole file (2.5 MB, about 0.3 ms from the page cache); mmap it if fonts grow.
        let data = std::fs::read(file).map_err(|e| io::Error::new(e.kind(), format!("{path}: {e}")))?;
        let face = FontVec::try_from_vec(data).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{path}: {e}")))?;
        let em_to_scale = face.height_unscaled() / face.units_per_em().unwrap_or(1000.0);
        Ok(Fonts { face, em_to_scale, cache: HashMap::new() })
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

    fn glyph(&mut self, c: char, em: f32) -> &Glyph {
        let scale = self.scale(em);
        let face = &self.face;
        self.cache.entry((c, em.to_bits())).or_insert_with(|| {
            let s = face.as_scaled(scale);
            let id = s.glyph_id(c);
            let adv = s.h_advance(id);
            let Some(o) = face.outline_glyph(id.with_scale_and_position(scale, point(0.0, 0.0))) else {
                return Glyph { left: 0, top: 0, w: 0, adv, cov: Vec::new() };
            };
            let b = o.px_bounds();
            let (w, h) = (b.width() as i32, b.height() as i32);
            let mut cov = vec![0u8; (w * h) as usize];
            o.draw(|x, y, v| cov[(y as i32 * w + x as i32) as usize] = (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            Glyph { left: b.min.x as i32, top: b.min.y as i32, w, adv, cov }
        })
    }

    pub fn width(&mut self, em: f32, text: &str) -> i32 {
        text.chars().map(|c| self.glyph(c, em).adv).sum::<f32>().round() as i32
    }

    /// Draws `text` from `x` on `base`, never past `max_x`: a line too long ends in `…`. Chars whose `lit` flag is set
    /// are drawn in `lit_rgb`. Returns where the pen stopped.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, cv: &mut Canvas, x: i32, base: i32, em: f32, text: &str, rgb: u32, lit: &[bool], lit_rgb: u32, max_x: i32) -> i32 {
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
    fn put(&mut self, cv: &mut Canvas, pen: &mut f32, base: i32, em: f32, c: char, rgb: u32, max_x: i32) -> bool {
        let g = self.glyph(c, em);
        if *pen + g.adv > max_x as f32 + 0.5 {
            return false;
        }
        let ox = pen.round() as i32 + g.left;
        for (i, &a) in g.cov.iter().enumerate() {
            let i = i as i32;
            cv.blend(ox + i % g.w, base + g.top + i / g.w, rgb, a as u32);
        }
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
    fn fuente_inexistente_dice_cual() {
        let e = buscar_en(Some("/no/x.ttf"), None, &[]).unwrap_err();
        assert!(e.contains("/no/x.ttf"), "{e}");
        let e = buscar_en(None, Some("/no/y.ttf"), &[]).unwrap_err();
        assert!(e.contains("/no/y.ttf"), "{e}");
    }

    #[test]
    fn arg_beats_env_beats_candidates() {
        let (a, e, c) = (tmp("a"), tmp("e"), tmp("c"));
        assert_eq!(buscar_en(Some(&a), Some(&e), &[&c]).unwrap(), PathBuf::from(&a));
        assert_eq!(buscar_en(None, Some(&e), &[&c]).unwrap(), PathBuf::from(&e));
        assert_eq!(buscar_en(None, None, &["/no/z.ttf", &c]).unwrap(), PathBuf::from(&c));
    }

    #[test]
    fn nothing_found_names_the_flag() {
        let e = buscar_en(None, None, &["/no/z.ttf"]).unwrap_err();
        assert!(e.contains("--fuente"), "{e}");
    }
}
