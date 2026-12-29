//! Text: glyphs rasterized from the font file on first use and kept, laid out on a single line, cut with an ellipsis.

use crate::{
    canvas::{Brush, Glyph},
    face::{FALLBACK, Face, unseen},
};
use ab_glyph::{Font as _, ScaleFont as _};
use std::{
    borrow::Cow,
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

pub struct Fonts {
    face: Face,
    /// The fallback fonts opened so far, and the paths not tried yet.
    others: Vec<Face>,
    untried: std::slice::Iter<'static, &'static str>,
    cache: HashMap<(char, u32), Glyph>,
    /// The keys of `cache` that `face` lacks. Never saved: another font may have them the next time.
    lacking: Vec<(char, u32)>,
    /// The font file's path and stamp: the glyph cache on disk is valid only for this file.
    key: String,
    /// How many glyphs came from the disk cache; more at exit means it is worth saving again.
    loaded: usize,
}

impl Fonts {
    pub fn load(file: &Path) -> io::Result<Self> {
        // Before reading it: a font replaced meanwhile must not lend its stamp to the old one's glyphs.
        let key = format!("{} {}", file.display(), lsinstalled::cache::stamp(file));
        let face = Face::open(file)?;
        Ok(Fonts {
            face,
            others: Vec::new(),
            untried: FALLBACK.iter(),
            cache: HashMap::new(),
            lacking: Vec::new(),
            key,
            loaded: 0,
        })
    }

    /// Fills the glyph cache from the one an earlier run saved for the same font file.
    pub fn load_cache(&mut self) {
        let Some(b) = lsinstalled::cache::path("lanza/glyphs").and_then(|p| lsinstalled::cache::own(&p)) else {
            return;
        };
        for (c, em, mut g) in crate::glyphcache::decode(&b, &self.key).unwrap_or_default() {
            g.id = self.cache.len() as u32;
            self.cache.entry((c, em)).or_insert(g);
        }
        self.loaded = self.cache.len();
    }

    /// Saves the glyphs at the sizes in `ems` when this run rasterized new ones.
    pub fn save_cache(&self, ems: &[f32]) {
        if self.cache.len() == self.loaded + self.lacking.len() {
            return;
        }
        let bits: Vec<u32> = ems.iter().map(|e| e.to_bits()).collect();
        let keep = |k: &(char, u32)| bits.contains(&k.1) && !self.lacking.contains(k);
        let mut v: Vec<_> = self.cache.iter().filter(|(k, _)| keep(k)).map(|(&(c, em), g)| (c, em, g)).collect();
        v.sort_by_key(|&(c, em, _)| (em, c));
        lsinstalled::cache::save("lanza/glyphs", &crate::glyphcache::encode(&self.key, &v));
    }

    /// Whether the font in use draws `c`.
    pub fn has(&self, c: char) -> bool {
        self.face.has(c)
    }

    /// Ascent and descent (negative) in pixels.
    pub fn metrics(&self, em: f32) -> (f32, f32) {
        let s = self.face.font.as_scaled(self.face.scale(em));
        (s.ascent(), s.descent())
    }

    /// The baseline that centers a line of `em` text in a box `h` tall starting at `y`.
    pub fn baseline(&self, em: f32, y: i32, h: i32) -> i32 {
        let (a, d) = self.metrics(em);
        y + ((h as f32 + a + d) / 2.0).round() as i32
    }

    fn glyph(&mut self, c: char, em: f32) -> &Glyph {
        let c = if c == '\t' { ' ' } else { c };
        let (id, key) = (self.cache.len() as u32, (c, em.to_bits()));
        self.cache.entry(key).or_insert_with(|| {
            if unseen(c) {
                return Glyph { id, left: 0, top: 0, w: 0, adv: 0.0, cov: Vec::new() };
            }
            if self.face.has(c) {
                return self.face.glyph(id, c, em);
            }
            self.lacking.push(key);
            let mut at = self.others.iter().position(|f| f.has(c));
            while at.is_none() {
                let Some(path) = self.untried.next() else { break };
                // One that is not there or cannot be read is no fallback: the box says that the character is lacking.
                self.others.extend(Face::open(Path::new(path)));
                at = self.others.last().filter(|f| f.has(c)).map(|_| self.others.len() - 1);
            }
            at.map_or(&self.face, |i| &self.others[i]).glyph(id, c, em)
        })
    }

    pub fn width(&mut self, em: f32, text: &str) -> i32 {
        text.chars().map(|c| self.glyph(c, em).adv).sum::<f32>().round() as i32
    }

    /// Whether `text` takes at most `room` pixels. Of a line longer than that only what fits is looked at: one from a clipboard
    /// may have a million characters.
    fn fits(&mut self, em: f32, text: &str, room: i32) -> bool {
        let mut w = 0.0;
        text.chars().all(|c| {
            w += self.glyph(c, em).adv;
            w.round() as i32 <= room
        })
    }

    /// `text`, or when it takes more than `room` pixels, an ellipsis and as much of its end as fits.
    pub fn end<'a>(&mut self, em: f32, text: &'a str, room: i32) -> Cow<'a, str> {
        if self.fits(em, text, room) {
            return text.into();
        }
        let mut w = self.glyph('…', em).adv;
        let whole = |c: &char| {
            w += self.glyph(*c, em).adv;
            w.round() as i32 <= room
        };
        let end: usize = text.chars().rev().take_while(whole).map(char::len_utf8).sum();
        format!("…{}", &text[text.len() - end..]).into()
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
        let room = if self.fits(em, text, max_x - x) { max_x } else { max_x - self.width(em, "…") };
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
    use crate::canvas::Canvas;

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

    const MONO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fonts/DejaVuSansMono.ttf");

    /// The same font with its table of characters under another name: it lacks every one.
    fn lacking() -> Fonts {
        let mut b = std::fs::read(MONO).unwrap();
        let at = b.windows(4).position(|w| w == b"cmap").unwrap();
        b[at + 3] = b'X';
        let p = tmp("lacking");
        std::fs::write(&p, b).unwrap();
        Fonts::load(Path::new(&p)).unwrap()
    }

    #[test]
    fn what_the_font_lacks_comes_from_the_first_that_has_it() {
        let mut f = lacking();
        f.untried = [].iter();
        let empty_box = f.glyph('a', 16.0).cov.clone();
        let mut f = lacking();
        f.untried = ["/no/x.ttf", file!(), MONO, "/no/y.ttf"].iter();
        let a = f.glyph('a', 16.0).cov.clone();
        assert_eq!(a, Fonts::load(Path::new(MONO)).unwrap().glyph('a', 16.0).cov);
        assert_ne!(a, empty_box);
        assert_eq!((f.others.len(), f.untried.len()), (1, 1), "none is opened that is not needed");
        assert_eq!(f.glyph('\u{10ffff}', 16.0).cov, empty_box, "what none has");
        assert_eq!((f.glyph('b', 16.0).id, f.lacking.len()), (2, 3));
    }

    #[test]
    fn joiners_take_no_room_and_a_tab_is_a_space() {
        let mut f = Fonts::load(Path::new(MONO)).unwrap();
        assert_eq!(f.width(16.0, "a\u{200d}\u{fe0f}\u{202e}\u{e0061}b"), f.width(16.0, "ab"));
        assert_eq!(f.width(16.0, "a\tb"), f.width(16.0, "a b"));
        assert_eq!(f.lacking.len(), 0);
    }

    #[test]
    fn a_long_line_is_not_looked_at_past_the_width() {
        let mut f = Fonts::load(Path::new(MONO)).unwrap();
        let w = f.width(16.0, "aaaa");
        assert!(f.fits(16.0, "aaaa", w) && !f.fits(16.0, "aaaa", w - 1) && f.fits(16.0, "", 0));
        assert!(!f.fits(16.0, "aaaaaz", w));
        f.draw(&mut Canvas::new(w, 20), 0, 16, 16.0, "aaaaaz", 0, &[], 0, w);
        assert_eq!(f.cache.len(), 2, "a and the ellipsis: z is never drawn");
    }
}
