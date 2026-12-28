//! Copying, filling and comparing memory: what the compiler calls by name for every slice and expects a C library to have
//! (`start.rs` gives them those names). Short lengths, nearly all of them, take a few loads that overlap; long ones what
//! suits the processor (`x86_64.rs`, `aarch64.rs`).
//!
//! None is written as a plain loop over bytes: the compiler would see a copy in it, and call the function itself.
#![allow(unsafe_code)]

pub use super::arch::length;
use super::arch::{self, Sixteen};

/// Copies `n` bytes from `s` to `d`, which may overlap.
///
/// # Safety
/// `n` bytes must be readable at `s` and writable at `d`.
pub unsafe fn copy(d: *mut u8, s: *const u8, n: usize) {
    /// The first and the last bytes of a type's size, both read before either is written.
    macro_rules! ends {
        ($t:ty) => {{
            let last = n - size_of::<$t>();
            let (a, b) = (s.cast::<$t>().read_unaligned(), s.add(last).cast::<$t>().read_unaligned());
            d.cast::<$t>().write_unaligned(a);
            d.add(last).cast::<$t>().write_unaligned(b);
        }};
    }
    // SAFETY: each arm reads and writes inside the `n` bytes that the caller answers for; long ones go up, or
    // down when the end of the source is under the start of the target.
    unsafe {
        match n {
            0 => {}
            1 => *d = *s,
            2..4 => ends!(u16),
            4..8 => ends!(u32),
            8..16 => ends!(u64),
            16..=32 => ends!(Sixteen),
            33..=64 => ends!([Sixteen; 2]),
            _ if (d as usize).wrapping_sub(s as usize) >= n => arch::copy_up(d, s, n),
            _ => arch::copy_down(d, s, n),
        }
    }
}

/// Fills `n` bytes at `d` with `c`.
///
/// # Safety
/// `n` bytes must be writable at `d`.
pub unsafe fn fill(d: *mut u8, c: u8, n: usize) {
    let word = u64::from(c) * 0x0101_0101_0101_0101;
    // SAFETY: each arm writes inside the `n` bytes that the caller answers for.
    unsafe {
        match n {
            0 => {}
            1..4 => {
                *d = c;
                *d.add(n / 2) = c;
                *d.add(n - 1) = c;
            }
            4..8 => {
                d.cast::<u32>().write_unaligned(word as u32);
                d.add(n - 4).cast::<u32>().write_unaligned(word as u32);
            }
            8..16 => {
                d.cast::<u64>().write_unaligned(word);
                d.add(n - 8).cast::<u64>().write_unaligned(word);
            }
            16..=32 => {
                d.cast::<[u64; 2]>().write_unaligned([word; 2]);
                d.add(n - 16).cast::<[u64; 2]>().write_unaligned([word; 2]);
            }
            _ => arch::fill(d, c, n),
        }
    }
}

/// Below zero, zero or above it as the `n` bytes at `a` come before those at `b`, are the same or come after.
///
/// # Safety
/// `n` bytes must be readable at both.
pub unsafe fn compare(a: *const u8, b: *const u8, n: usize) -> i32 {
    // SAFETY: every read is inside the `n` bytes that the caller answers for.
    unsafe {
        // The bytes in the order of their weight, so that the first that differs decides.
        macro_rules! words {
            ($t:ty) => {{
                let at = |i: usize| {
                    let (x, y) = (a.add(i).cast::<$t>().read_unaligned(), b.add(i).cast::<$t>().read_unaligned());
                    x.to_be().cmp(&y.to_be()) as i32
                };
                let first = at(0);
                if first != 0 { first } else { at(n - size_of::<$t>()) }
            }};
        }
        match n {
            0 => return 0,
            1 => return i32::from(*a) - i32::from(*b),
            2..4 => return words!(u16),
            4..8 => return words!(u32),
            8..16 => return words!(u64),
            _ => {}
        }
        let mut i = 0;
        loop {
            if let Some(at) = arch::differ(a.add(i), b.add(i)) {
                return i32::from(*a.add(i + at)) - i32::from(*b.add(i + at));
            }
            if i == n - 16 {
                return 0;
            }
            // The last sixteen again, in part, instead of a remainder.
            i = (i + 16).min(n - 16);
        }
    }
}
