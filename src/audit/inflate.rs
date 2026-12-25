//! Gzip (RFC 1951 and 1952), for the `mtree` pacman keeps of each package. What it says is not trusted: damaged data, or
//! more of it than any package has, ends in `None`.

use crate::sys::prelude::*;

/// The most one file may grow to; the largest known, of 30 000 files, takes 5 MB.
const MAX: usize = 256 << 20;
/// Codes up to this many bits are found in one step.
const FAST: u32 = 10;
/// The order in which a block tells the lengths of the codes for its lengths.
const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// The bits of `data`, low ones first; past its end come zeros, which `over` tells.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    held: u64,
    count: u32,
}

impl Bits<'_> {
    /// Makes sure of 32 bits, more than any step takes.
    fn fill(&mut self) {
        if self.count < 32 {
            let mut b = [0; 4];
            let rest = self.data.get(self.at..).unwrap_or_default();
            let n = rest.len().min(4);
            b[..n].copy_from_slice(&rest[..n]);
            self.held |= u64::from(u32::from_le_bytes(b)) << self.count;
            self.count += 32;
            self.at += 4;
        }
    }

    fn drop(&mut self, n: u32) {
        self.held >>= n;
        self.count -= n;
    }

    /// The next `n` bits, 16 at most.
    fn take(&mut self, n: u32) -> usize {
        self.fill();
        let v = self.held & ((1 << n) - 1);
        self.drop(n);
        v as usize
    }

    /// Where the first whole byte not yet used is.
    fn byte(&self) -> usize {
        self.at - (self.count / 8) as usize
    }

    fn over(&self) -> bool {
        self.byte() > self.data.len()
    }
}

/// A Huffman code: canonical, so the number of codes of each length says it all.
struct Code {
    /// By the next `FAST` bits: symbol << 4 | length, or 0 for a longer code.
    fast: [u16; 1 << FAST],
    counts: [u16; 16],
    symbols: [u16; 288],
}

impl Code {
    fn new(lengths: &[u8]) -> Option<Self> {
        let mut c = Code { fast: [0; 1 << FAST], counts: [0; 16], symbols: [0; 288] };
        for &l in lengths {
            c.counts[usize::from(l)] += 1;
        }
        c.counts[0] = 0;
        let (mut starts, mut codes, mut left) = ([0u16; 17], [0u32; 17], 1i32);
        for i in 1..16 {
            left = (left << 1) - i32::from(c.counts[i]);
            if left < 0 {
                return None;
            }
            starts[i + 1] = starts[i] + c.counts[i];
            codes[i + 1] = (codes[i] + u32::from(c.counts[i])) << 1;
        }
        for (s, &l) in lengths.iter().enumerate().filter(|l| *l.1 > 0) {
            let i = usize::from(l);
            c.symbols[usize::from(starts[i])] = s as u16;
            starts[i] += 1;
            let l = u32::from(l);
            if l <= FAST {
                // The stream has the high bit of a code first.
                let first = (codes[i].reverse_bits() >> (32 - l)) as usize;
                c.fast[first..].iter_mut().step_by(1 << l).for_each(|f| *f = (s as u16) << 4 | l as u16);
            }
            codes[i] += 1;
        }
        Some(c)
    }

    fn next(&self, b: &mut Bits) -> Option<usize> {
        b.fill();
        let f = self.fast[(b.held & ((1 << FAST) - 1)) as usize];
        if f != 0 {
            b.drop(u32::from(f & 15));
            return Some(usize::from(f >> 4));
        }
        let (mut code, mut first, mut index) = (0, 0, 0);
        for l in 1..16 {
            code |= (b.held >> (l - 1) & 1) as i32;
            let n = i32::from(self.counts[l]);
            if code - n < first {
                b.drop(l as u32);
                return self.symbols.get((index + code - first) as usize).map(|&s| usize::from(s));
            }
            index += n;
            first = (first + n) << 1;
            code <<= 1;
        }
        None
    }
}

/// The two codes a block has for itself: of literals and lengths, and of distances.
fn own_codes(b: &mut Bits) -> Option<(Code, Code)> {
    let (n, d, c) = (b.take(5) + 257, b.take(5) + 1, b.take(4) + 4);
    let mut l = [0u8; 19];
    ORDER[..c].iter().for_each(|&i| l[i] = b.take(3) as u8);
    let code = Code::new(&l)?;
    let mut l = [0u8; 320];
    let mut i = 0;
    while i < n + d {
        let s = code.next(b)?;
        let (value, times) = match s {
            16 => (*l.get(i.checked_sub(1)?)?, 3 + b.take(2)),
            17 => (0, 3 + b.take(3)),
            18 => (0, 11 + b.take(7)),
            _ => (s as u8, 1),
        };
        l.get_mut(i..i + times)?.fill(value);
        i += times;
    }
    (i == n + d && n <= 286).then_some(())?;
    Some((Code::new(&l[..n])?, Code::new(&l[n..n + d])?))
}

/// The codes of a block that brings none.
fn fixed_codes() -> Option<(Code, Code)> {
    let mut l = [8u8; 288];
    l[144..256].fill(9);
    l[256..280].fill(7);
    Some((Code::new(&l)?, Code::new(&[5; 30])?))
}

/// How far `s`, counted from the first symbol that has `step` symbols to each number of extra bits, reaches.
fn grown(b: &mut Bits, s: usize, step: usize) -> usize {
    if s < 2 * step {
        return s;
    }
    let extra = s / step - 1;
    ((step + s % step) << extra) + b.take(extra as u32)
}

fn block(b: &mut Bits, o: &mut Vec<u8>, (literals, distances): &(Code, Code)) -> Option<()> {
    loop {
        let s = literals.next(b)?;
        match s {
            0..=255 => o.push(s as u8),
            256 => return (!b.over()).then_some(()),
            _ => {
                let len = if s == 285 { 258 } else { 3 + grown(b, s - 257, 4) };
                let d = distances.next(b).filter(|d| *d < 30)?;
                let back = 1 + grown(b, d, 2);
                let from = o.len().checked_sub(back)?;
                if back >= len {
                    o.extend_from_within(from..from + len);
                } else {
                    // It repeats what it is writing.
                    (from..from + len).for_each(|i| o.push(o[i]));
                }
            }
        }
        if b.over() || o.len() > MAX {
            return None;
        }
    }
}

/// The text of the gzip file `f`, of one member as pacman's are; its checksum is not looked at.
pub fn gunzip(f: &[u8]) -> Option<Vec<u8>> {
    let flags = *f.get(3).filter(|_| f.starts_with(&[0x1f, 0x8b, 8]))?;
    let mut at = 10;
    if flags & 4 != 0 {
        at += 2 + usize::from(u16::from_le_bytes([*f.get(at)?, *f.get(at + 1)?]));
    }
    // A name, a comment.
    for _ in 0..(flags >> 3 & 1) + (flags >> 4 & 1) {
        at += f.get(at..)?.iter().position(|&c| c == 0)? + 1;
    }
    at += usize::from(flags & 2);
    let mut b = Bits { data: f.get(at..)?, at: 0, held: 0, count: 0 };
    let mut o = Vec::with_capacity(f.len().saturating_mul(5));
    loop {
        let last = b.take(1) == 1;
        match b.take(2) {
            0 => {
                let left = b.count % 8;
                b.drop(left);
                let (n, not) = (b.take(16), b.take(16));
                let from = b.byte();
                o.extend_from_slice(b.data.get(from..from + n).filter(|_| n ^ not == 0xffff)?);
                b = Bits { data: b.data, at: from + n, held: 0, count: 0 };
            }
            1 => block(&mut b, &mut o, &fixed_codes()?)?,
            2 => {
                let codes = own_codes(&mut b)?;
                block(&mut b, &mut o, &codes)?;
            }
            _ => return None,
        }
        if last {
            // Its own size, at the very end: a file cut short, with more after it or mended wrong does not have it there.
            let end = <&[u8; 4]>::try_from(b.data.get(b.byte() + 4..)?).ok()?;
            return (u32::from_le_bytes(*end) == o.len() as u32).then_some(o);
        }
    }
}
