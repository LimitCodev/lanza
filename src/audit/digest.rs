//! The digests package managers keep of their files: SHA-256 (pacman, rpm), SHA-1 (apk) and MD5 (dpkg). The last two no
//! longer prove much against someone who made both files, but they are all that those databases have.

mod md5;
mod sha1;
mod sha256;

use crate::sys::prelude::*;
use crate::sys::{
    call, fs,
    io::{self, ErrorKind, Read as _},
    os::unix::fs::{MetadataExt as _, OpenOptionsExt as _},
    path::Path,
    root,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Algo {
    Md5,
    Sha1,
    Sha256,
}

/// A digest as the database writes it.
#[derive(Clone, Copy, Debug)]
pub enum Digest<'a> {
    Hex(Algo, &'a [u8]),
    Base64(Algo, &'a [u8]),
}

impl Digest<'_> {
    pub fn algo(&self) -> Algo {
        let (Digest::Hex(a, _) | Digest::Base64(a, _)) = self;
        *a
    }

    /// Whether it says `sum`.
    pub fn is(&self, sum: &[u8]) -> bool {
        match self {
            Digest::Hex(_, t) => {
                let d = |c: u8| char::from(c).to_digit(16);
                t.len() == 2 * sum.len()
                    && t.as_chunks()
                        .0
                        .iter()
                        .zip(sum)
                        .all(|(&[a, b], s)| d(a).zip(d(b)).is_some_and(|(a, b)| a << 4 | b == u32::from(*s)))
            }
            // apk 3 keeps the first 20 bytes of a SHA-256, as many as a SHA-1 has.
            Digest::Base64(_, t) => base64(sum) == *t || base64(&sum[..sum.len().min(20)]) == *t,
        }
    }
}

fn base64(b: &[u8]) -> Vec<u8> {
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = Vec::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let v = (0..3).fold(0, |v, i| v << 8 | usize::from(*c.get(i).unwrap_or(&0)));
        o.extend((0..4).map(|i| if i > c.len() { b'=' } else { SET[v >> (18 - 6 * i) & 63] }));
    }
    o
}

/// A digest being made. The three share their frame: words of 32 bits, blocks of 64 bytes, a length at the end.
pub struct Hasher {
    algo: Algo,
    state: [u32; 8],
    /// The start of a block, until the rest of it comes.
    part: [u8; 64],
    len: u64,
    blocks: fn(&mut [u32; 8], &[[u8; 64]]),
}

impl Hasher {
    pub fn new(algo: Algo) -> Self {
        let (state, blocks) = match algo {
            Algo::Md5 => (md5::START, md5::blocks as fn(&mut _, &_)),
            Algo::Sha1 => (sha1::START, sha1::blocks as _),
            Algo::Sha256 => (sha256::START, sha256::fastest()),
        };
        Hasher { algo, state, part: [0; 64], len: 0, blocks }
    }

    pub fn update(&mut self, mut b: &[u8]) {
        let held = (self.len % 64) as usize;
        self.len += b.len() as u64;
        if held > 0 {
            let n = b.len().min(64 - held);
            self.part[held..held + n].copy_from_slice(&b[..n]);
            b = &b[n..];
            if held + n < 64 {
                return;
            }
            (self.blocks)(&mut self.state, &[self.part]);
        }
        let (whole, rest) = b.as_chunks();
        (self.blocks)(&mut self.state, whole);
        self.part[..rest.len()].copy_from_slice(rest);
    }

    pub fn finish(mut self) -> Vec<u8> {
        let bits = self.len.wrapping_mul(8);
        self.update(&[0x80]);
        while self.len % 64 != 56 {
            self.update(&[0]);
        }
        let little = self.algo == Algo::Md5;
        self.update(&if little { bits.to_le_bytes() } else { bits.to_be_bytes() });
        let n = match self.algo {
            Algo::Md5 => 4,
            Algo::Sha1 => 5,
            Algo::Sha256 => 8,
        };
        self.state[..n].iter().flat_map(|w| if little { w.to_le_bytes() } else { w.to_be_bytes() }).collect()
    }
}

pub fn of(algo: Algo, b: &[u8]) -> Vec<u8> {
    let mut h = Hasher::new(algo);
    h.update(b);
    h.finish()
}

/// The digest of what the file `p` holds, read into `buffer` piece by piece.
pub fn of_file(algo: Algo, p: &Path, buffer: &mut Vec<u8>) -> io::Result<Vec<u8>> {
    // It may have become a FIFO or a link since it was looked at.
    let flags = call::NONBLOCK | call::NOFOLLOW;
    let mut f = fs::File::options().read(true).custom_flags(flags).open(p)?;
    // Of nothing but holes, it would be read for years: no disk packs a thousand times.
    if root::dir().is_some() && f.metadata().is_ok_and(|m| m.len() >> 10 > (m.blocks() << 9).max(1 << 20)) {
        return Err(ErrorKind::InvalidData.into());
    }
    buffer.resize(256 << 10, 0);
    let mut h = Hasher::new(algo);
    loop {
        match f.read(buffer) {
            Ok(0) => break,
            Ok(n) => h.update(&buffer[..n]),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(h.finish())
}

#[cfg(test)]
mod tests;
