//! SHA-256 (RFC 6234), with the processor's own instructions for it where it has them.

/// Asked once: inside some virtual machines `cpuid` takes longer than a small file.
#[cfg(target_arch = "x86_64")]
static THERE: crate::sys::sync::OnceLock<bool> = crate::sys::sync::OnceLock::new();

/// The one that suits this machine.
pub fn fastest() -> fn(&mut [u32; 8], &[[u8; 64]]) {
    #[cfg(target_arch = "x86_64")]
    if *THERE.get_or_init(x86::there) {
        return x86::blocks;
    }
    #[cfg(target_arch = "aarch64")]
    if crate::sys::processor::sha256() {
        return arm::blocks;
    }
    blocks
}

/// Five times as fast: 1.9 GB in a second, where the plain way takes 0.35.
#[cfg(target_arch = "x86_64")]
#[allow(unsafe_code)]
mod x86 {
    use super::K;
    use core::arch::x86_64::*;

    /// Whether the processor has these instructions.
    #[allow(unused_unsafe)] // `__cpuid` became safe after the oldest compiler this is built with.
    pub fn there() -> bool {
        // SAFETY: every x86_64 processor has `cpuid`, and leaf 7 is asked for only where leaf 0 says there is one.
        let (most, one, seven) = unsafe {
            let most = __cpuid(0).eax;
            (most, __cpuid(1).ecx, if most >= 7 { __cpuid_count(7, 0).ebx } else { 0 })
        };
        let (ssse3, sse41, sha) = (one >> 9 & 1, one >> 19 & 1, seven >> 29 & 1);
        most >= 7 && ssse3 & sse41 & sha == 1
    }

    pub fn blocks(s: &mut [u32; 8], blocks: &[[u8; 64]]) {
        // SAFETY: `fastest` hands this out only after `there` found all three.
        unsafe { with_sha(s, blocks) }
    }

    #[target_feature(enable = "sse4.1")]
    fn four([a, b, c, d]: [u32; 4]) -> __m128i {
        _mm_set_epi32(d as i32, c as i32, b as i32, a as i32)
    }

    #[target_feature(enable = "sha,sse4.1,ssse3")]
    fn with_sha(s: &mut [u32; 8], blocks: &[[u8; 64]]) {
        // The instructions want the state as (a b e f) and (c d g h), the last one lowest.
        let mut x = four([s[5], s[4], s[1], s[0]]);
        let mut y = four([s[7], s[6], s[3], s[2]]);
        let keys = K.as_chunks::<4>().0;
        for block in blocks {
            let (was_x, was_y) = (x, y);
            let words = block.as_chunks::<4>().0.as_chunks::<4>().0;
            let mut w = [_mm_setzero_si128(); 4];
            w.iter_mut().zip(words).for_each(|(w, b)| *w = four(b.map(u32::from_be_bytes)));
            for (i, k) in keys.iter().enumerate() {
                if i >= 4 {
                    // The next four words, out of the sixteen before them.
                    let [a, b, c, d] = [w[i % 4], w[(i + 1) % 4], w[(i + 2) % 4], w[(i + 3) % 4]];
                    let sum = _mm_add_epi32(_mm_sha256msg1_epu32(a, b), _mm_alignr_epi8::<4>(d, c));
                    w[i % 4] = _mm_sha256msg2_epu32(sum, d);
                }
                let wk = _mm_add_epi32(w[i % 4], four(*k));
                y = _mm_sha256rnds2_epu32(y, x, wk);
                x = _mm_sha256rnds2_epu32(x, y, _mm_shuffle_epi32::<0x0e>(wk));
            }
            x = _mm_add_epi32(x, was_x);
            y = _mm_add_epi32(y, was_y);
        }
        let (hx, lx) = (_mm_extract_epi64::<1>(x) as u64, _mm_extract_epi64::<0>(x) as u64);
        let (hy, ly) = (_mm_extract_epi64::<1>(y) as u64, _mm_extract_epi64::<0>(y) as u64);
        let two = |v: u64| [(v >> 32) as u32, v as u32];
        let ([a, b], [c, d], [e, f], [g, h]) = (two(hx), two(hy), two(lx), two(ly));
        *s = [a, b, c, d, e, f, g, h];
    }
}

#[cfg(target_arch = "aarch64")]
#[allow(unsafe_code)]
mod arm {
    use super::K;
    use core::arch::aarch64::*;

    pub fn blocks(s: &mut [u32; 8], blocks: &[[u8; 64]]) {
        // SAFETY: `fastest` hands this out only where the kernel says that the processor has them.
        unsafe { with_sha(s, blocks) }
    }

    #[target_feature(enable = "neon,sha2")]
    fn four(n: &[u32; 4]) -> uint32x4_t {
        // SAFETY: four words, read where they are.
        unsafe { vld1q_u32(n.as_ptr()) }
    }

    #[target_feature(enable = "neon,sha2")]
    fn with_sha(s: &mut [u32; 8], blocks: &[[u8; 64]]) {
        // As (a b c d) and (e f g h), the first one lowest.
        let [mut x, mut y] = [0, 4].map(|i| four(&[s[i], s[i + 1], s[i + 2], s[i + 3]]));
        let keys = K.as_chunks::<4>().0;
        for block in blocks {
            let (was_x, was_y) = (x, y);
            let words = block.as_chunks::<4>().0.as_chunks::<4>().0;
            let mut w = [vdupq_n_u32(0); 4];
            w.iter_mut().zip(words).for_each(|(w, b)| *w = four(&b.map(u32::from_be_bytes)));
            for (i, k) in keys.iter().enumerate() {
                if i >= 4 {
                    // The next four words, out of the sixteen before them.
                    let [a, b, c, d] = [w[i % 4], w[(i + 1) % 4], w[(i + 2) % 4], w[(i + 3) % 4]];
                    w[i % 4] = vsha256su1q_u32(vsha256su0q_u32(a, b), c, d);
                }
                let wk = vaddq_u32(w[i % 4], four(k));
                (x, y) = (vsha256hq_u32(x, y, wk), vsha256h2q_u32(y, x, wk));
            }
            x = vaddq_u32(x, was_x);
            y = vaddq_u32(y, was_y);
        }
        let (low, high) = s.split_at_mut(4);
        // SAFETY: each half is four words long.
        unsafe {
            vst1q_u32(low.as_mut_ptr(), x);
            vst1q_u32(high.as_mut_ptr(), y);
        }
    }
}

#[rustfmt::skip]
pub const START: [u32; 8] = [
    0x6a09_e667, 0xbb67_ae85, 0x3c6e_f372, 0xa54f_f53a,
    0x510e_527f, 0x9b05_688c, 0x1f83_d9ab, 0x5be0_cd19,
];

#[rustfmt::skip]
const K: [u32; 64] = [
    0x428a_2f98, 0x7137_4491, 0xb5c0_fbcf, 0xe9b5_dba5, 0x3956_c25b, 0x59f1_11f1, 0x923f_82a4, 0xab1c_5ed5,
    0xd807_aa98, 0x1283_5b01, 0x2431_85be, 0x550c_7dc3, 0x72be_5d74, 0x80de_b1fe, 0x9bdc_06a7, 0xc19b_f174,
    0xe49b_69c1, 0xefbe_4786, 0x0fc1_9dc6, 0x240c_a1cc, 0x2de9_2c6f, 0x4a74_84aa, 0x5cb0_a9dc, 0x76f9_88da,
    0x983e_5152, 0xa831_c66d, 0xb003_27c8, 0xbf59_7fc7, 0xc6e0_0bf3, 0xd5a7_9147, 0x06ca_6351, 0x1429_2967,
    0x27b7_0a85, 0x2e1b_2138, 0x4d2c_6dfc, 0x5338_0d13, 0x650a_7354, 0x766a_0abb, 0x81c2_c92e, 0x9272_2c85,
    0xa2bf_e8a1, 0xa81a_664b, 0xc24b_8b70, 0xc76c_51a3, 0xd192_e819, 0xd699_0624, 0xf40e_3585, 0x106a_a070,
    0x19a4_c116, 0x1e37_6c08, 0x2748_774c, 0x34b0_bcb5, 0x391c_0cb3, 0x4ed8_aa4a, 0x5b9c_ca4f, 0x682e_6ff3,
    0x748f_82ee, 0x78a5_636f, 0x84c8_7814, 0x8cc7_0208, 0x90be_fffa, 0xa450_6ceb, 0xbef9_a3f7, 0xc671_78f2,
];

/// In plain Rust, for any machine.
pub fn blocks(s: &mut [u32; 8], blocks: &[[u8; 64]]) {
    for block in blocks {
        let mut w = [0; 64];
        block.as_chunks().0.iter().zip(&mut w).for_each(|(b, w)| *w = u32::from_be_bytes(*b));
        for i in 16..64 {
            let (x, y) = (w[i - 15], w[i - 2]);
            let x = x.rotate_right(7) ^ x.rotate_right(18) ^ x >> 3;
            let y = y.rotate_right(17) ^ y.rotate_right(19) ^ y >> 10;
            w[i] = w[i - 16].wrapping_add(x).wrapping_add(w[i - 7]).wrapping_add(y);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *s;
        for (k, w) in K.iter().zip(&w) {
            let x = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let x = h.wrapping_add(x).wrapping_add(g ^ (e & (f ^ g))).wrapping_add(*k).wrapping_add(*w);
            let y = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let y = y.wrapping_add((a & b) | (c & (a | b)));
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(x), c, b, a, x.wrapping_add(y));
        }
        [a, b, c, d, e, f, g, h].iter().zip(s.iter_mut()).for_each(|(x, s)| *s = s.wrapping_add(*x));
    }
}
