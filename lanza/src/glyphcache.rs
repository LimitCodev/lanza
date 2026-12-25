//! Rasterized glyphs kept between runs in `$XDG_CACHE_HOME/lanza/glyphs`, so the first frame copies coverage instead
//! of rasterizing outlines (about 0.6 ms for the glyphs of one frame). Valid only for the same font file: its path
//! and its stamp (inode, ctime in ns, size) are the key. Written to a temporary file and renamed; it ends with a
//! marker, so a cut file is never used.

use crate::canvas::Glyph;

const MAGIC: &[u8] = b"lanza-glyphs 1\n";
const END: u32 = u32::MAX;
/// No glyph is larger, at any size the launcher draws.
pub const MAX_SIDE: u32 = 4096;

/// The bytes of a cache holding `glyphs`, keyed by `key`. Each glyph: char, em bits, left, top, width, advance bits,
/// coverage length, coverage; all little-endian u32 or i32.
pub fn encode(key: &str, glyphs: &[(char, u32, &Glyph)]) -> Vec<u8> {
    let mut b = MAGIC.to_vec();
    b.extend_from_slice(key.as_bytes());
    b.push(b'\n');
    for &(c, em, g) in glyphs {
        for v in [u32::from(c), em, g.left as u32, g.top as u32, g.w as u32, g.adv.to_bits(), g.cov.len() as u32] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&g.cov);
    }
    b.extend_from_slice(&END.to_le_bytes());
    b
}

/// The glyphs in `b`, when it is a whole cache for `key`; ids are left 0 for the caller to number.
pub fn decode(b: &[u8], key: &str) -> Option<Vec<(char, u32, Glyph)>> {
    let mut rest = b.strip_prefix(MAGIC)?.strip_prefix(key.as_bytes())?.strip_prefix(b"\n")?;
    let mut take = |n: usize| -> Option<&[u8]> {
        let (a, r) = rest.split_at_checked(n)?;
        rest = r;
        Some(a)
    };
    let mut out = Vec::new();
    loop {
        let c = u32::from_le_bytes(take(4)?.try_into().ok()?);
        if c == END {
            return Some(out);
        }
        let mut v = [0u32; 6];
        for x in &mut v {
            *x = u32::from_le_bytes(take(4)?.try_into().ok()?);
        }
        let [em, left, top, w, adv, len] = v;
        let cov = take(len as usize)?.to_vec();
        // Drawing divides by the width and adds the offsets to screen positions: only sizes a glyph can have.
        let far = |v: u32| (v as i32).unsigned_abs() > MAX_SIDE;
        let rows = cov.len().checked_div(w as usize).unwrap_or(0);
        if far(left) || far(top) || w > MAX_SIDE || rows > MAX_SIDE as usize || rows * w as usize != cov.len() {
            return None;
        }
        let g = Glyph { id: 0, left: left as i32, top: top as i32, w: w as i32, adv: f32::from_bits(adv), cov };
        out.push((char::from_u32(c)?, em, g));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(w: i32, cov: &[u8]) -> Glyph {
        Glyph { id: 7, left: -1, top: -9, w, adv: 8.5, cov: cov.to_vec() }
    }

    #[test]
    fn round_trips_and_checks_the_key() {
        let (a, sp) = (g(2, &[1, 2, 3, 4]), g(0, &[]));
        let b = encode("font 1.2.3", &[('á', 14.0f32.to_bits(), &a), (' ', 14.0f32.to_bits(), &sp)]);
        let out = decode(&b, "font 1.2.3").unwrap();
        assert_eq!(out.len(), 2);
        let (c, em, x) = &out[0];
        assert_eq!(
            (*c, f32::from_bits(*em), x.left, x.top, x.w, x.adv, &x.cov[..]),
            ('á', 14.0, -1, -9, 2, 8.5, &[1, 2, 3, 4][..])
        );
        assert!(decode(&b, "font 1.2.4").is_none(), "another font file");
        assert!(decode(&b[..b.len() - 1], "font 1.2.3").is_none(), "cut short");
    }

    /// Whatever the file holds, what comes out can be drawn: `w = 0` with coverage divided by zero on every start.
    #[test]
    fn refuses_glyphs_no_font_has() {
        let side = MAX_SIDE as i32;
        let bad = |x: Glyph| decode(&encode("k", &[('a', 0, &x)]), "k").is_none();
        assert!(bad(g(0, &[1])), "coverage without a width");
        assert!(bad(g(2, &[1, 2, 3])), "half a row");
        assert!(bad(g(-1, &[1])));
        assert!(bad(g(side + 1, &vec![0; side as usize + 1])), "too wide");
        assert!(bad(g(1, &vec![0; side as usize + 1])), "too tall");
        assert!(bad(Glyph { left: i32::MIN, ..g(1, &[1]) }) && bad(Glyph { top: side + 1, ..g(1, &[1]) }));
        assert!(!bad(g(side, &vec![0; side as usize])));
    }
}
