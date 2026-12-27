//! MD5 (RFC 1321).

pub const START: [u32; 8] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0, 0, 0, 0];

#[rustfmt::skip]
const SINES: [u32; 64] = [
    0xd76a_a478, 0xe8c7_b756, 0x2420_70db, 0xc1bd_ceee, 0xf57c_0faf, 0x4787_c62a, 0xa830_4613, 0xfd46_9501,
    0x6980_98d8, 0x8b44_f7af, 0xffff_5bb1, 0x895c_d7be, 0x6b90_1122, 0xfd98_7193, 0xa679_438e, 0x49b4_0821,
    0xf61e_2562, 0xc040_b340, 0x265e_5a51, 0xe9b6_c7aa, 0xd62f_105d, 0x0244_1453, 0xd8a1_e681, 0xe7d3_fbc8,
    0x21e1_cde6, 0xc337_07d6, 0xf4d5_0d87, 0x455a_14ed, 0xa9e3_e905, 0xfcef_a3f8, 0x676f_02d9, 0x8d2a_4c8a,
    0xfffa_3942, 0x8771_f681, 0x6d9d_6122, 0xfde5_380c, 0xa4be_ea44, 0x4bde_cfa9, 0xf6bb_4b60, 0xbebf_bc70,
    0x289b_7ec6, 0xeaa1_27fa, 0xd4ef_3085, 0x0488_1d05, 0xd9d4_d039, 0xe6db_99e5, 0x1fa2_7cf8, 0xc4ac_5665,
    0xf429_2244, 0x432a_ff97, 0xab94_23a7, 0xfc93_a039, 0x655b_59c3, 0x8f0c_cc92, 0xffef_f47d, 0x8584_5dd1,
    0x6fa8_7e4f, 0xfe2c_e6e0, 0xa301_4314, 0x4e08_11a1, 0xf753_7e82, 0xbd3a_f235, 0x2ad7_d2bb, 0xeb86_d391,
];

/// Sixteen steps, written one by one: as a loop, each asked which round it is in and looked up how far to turn, and all took a
/// third longer. `$f` comes in parts to be added; `$word` as a factor and what is added to it.
macro_rules! round {
    ($s:ident, $w:ident, $r:literal, |$b:ident, $c:ident, $d:ident| [$($f:expr),+], $word:expr, $turns:expr) => {
        round!(@ $s, $w, $r, |$b, $c, $d| [$($f),+], $word, $turns, 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15)
    };
    (@ $s:ident, $w:ident, $r:literal, |$b:ident, $c:ident, $d:ident| $f:tt, $word:expr, $turns:expr, $($i:literal)+) => {
        $(round!(% $s, $w, $r, |$b, $c, $d| $f, $word, $turns, $i);)+
    };
    (% $s:ident, $w:ident, $r:literal, |$b:ident, $c:ident, $d:ident| [$($f:expr),+], $word:expr, $turns:expr, $i:literal) => {
        let (a, $b, $c, $d) = $s;
        let x = a.wrapping_add(const { SINES[16 * $r + $i] }).wrapping_add($w[const { $word[0] * $i + $word[1] & 15 }]);
        let x = x$(.wrapping_add($f))+;
        $s = ($d, $b.wrapping_add(x.rotate_left(const { $turns[$i % 4] })), $b, $c);
    };
}

pub fn blocks(s: &mut [u32; 8], blocks: &[[u8; 64]]) {
    for block in blocks {
        let words = block.as_chunks::<4>().0;
        let w: [u32; 16] = core::array::from_fn(|i| u32::from_le_bytes(words[i]));
        let mut v = (s[0], s[1], s[2], s[3]);
        round!(v, w, 0, |b, c, d| [d ^ (b & (c ^ d))], [1, 0], [7, 12, 17, 22]);
        round!(v, w, 1, |b, c, d| [!d & c, d & b], [5, 1], [5, 9, 14, 20]);
        round!(v, w, 2, |b, c, d| [b ^ (c ^ d)], [3, 5], [4, 11, 16, 23]);
        round!(v, w, 3, |b, c, d| [c ^ (b | !d)], [7, 0], [6, 10, 15, 21]);
        [v.0, v.1, v.2, v.3].iter().zip(s.iter_mut()).for_each(|(x, s)| *s = s.wrapping_add(*x));
    }
}
