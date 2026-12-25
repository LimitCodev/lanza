//! SHA-1 (RFC 3174).

pub const START: [u32; 8] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0, 0, 0, 0];

pub fn blocks(s: &mut [u32; 8], blocks: &[[u8; 64]]) {
    for block in blocks {
        let mut w = [0; 80];
        block.as_chunks().0.iter().zip(&mut w).for_each(|(b, w)| *w = u32::from_be_bytes(*b));
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e, ..] = *s;
        for (i, w) in w.iter().enumerate() {
            let (f, k) = match i / 20 {
                0 => (d ^ (b & (c ^ d)), 0x5a82_7999),
                1 => (b ^ c ^ d, 0x6ed9_eba1),
                2 => ((b & c) | (d & (b | c)), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6u32),
            };
            let x = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*w);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, x);
        }
        [a, b, c, d, e].iter().zip(s.iter_mut()).for_each(|(x, s)| *s = s.wrapping_add(*x));
    }
}
