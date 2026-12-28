//! What is known of a file, out of the two forms in which the kernel writes it, and what is attached to it.
#![allow(unsafe_code)]

use super::{
    arch,
    call::{Res, nr, path, syscall},
    path::Path,
    root,
};

/// What the kernel says of a file.
#[derive(Clone, Copy)]
pub struct Stat {
    pub dev: u64,
    pub ino: u64,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub size: u64,
    /// What it takes on the disk, in pieces of 512 bytes.
    pub blocks: u64,
    /// Seconds and nanoseconds.
    pub mtime: (i64, u32),
    pub ctime: (i64, u32),
}

/// Reads `struct stat` as 18 words of 8 bytes: `aarch64` fills 16, with only the owner in another place.
pub fn from_stat(s: &[u64; 18]) -> Stat {
    let time = |i: usize| (s[i] as i64, s[i + 1] as u32);
    let (mode, uid, gid) = arch::owner(s);
    Stat { dev: s[0], ino: s[1], mode, uid, gid, size: s[6], blocks: s[8], mtime: time(11), ctime: time(13) }
}

/// Reads `struct statx` the same way. Its device comes in two halves, which `struct stat` has mixed.
pub fn from_statx(s: &[u64; 32]) -> Stat {
    let time = |i: usize| (s[i] as i64, s[i + 1] as u32);
    let (major, minor) = (s[17] & 0xffff_ffff, s[17] >> 32);
    let dev = (major & 0xffff_f000) << 32 | (major & 0xfff) << 8 | (minor & 0xffff_ff00) << 12 | minor & 0xff;
    let (uid, gid, mode) = ((s[2] >> 32) as u32, s[3] as u32, (s[3] >> 32) as u32 & 0xffff);
    Stat { dev, ino: s[4], mode, uid, gid, size: s[5], blocks: s[6], mtime: time(14), ctime: time(12) }
}

/// The powers attached to the program `p`, as its file system keeps them, read into `b`: how many bytes.
pub fn capabilities(p: &Path, b: &mut [u8]) -> Res<usize> {
    if let Some(r) = root::inside() {
        // The kernel does not tell it of a mere place, and a program that cannot be read has it too: by the name of that.
        let place = root::place(r, p, true)?;
        return root::outside(|| capabilities(Path::new(&root::own(place.0)), b));
    }
    let (name, at, len) = (c"security.capability".as_ptr() as usize, b.as_mut_ptr() as usize, b.len());
    // SAFETY: two texts ended by a NUL; the kernel writes at most `len` bytes at `b`.
    path(p, |p| unsafe { syscall(nr::GETXATTR, [p, name, at, len, 0, 0]) })
}
