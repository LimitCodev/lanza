//! `canonicalize`: where a path really leads, link by link, as C's `realpath` finds it.

use super::{
    call,
    fs::{metadata, read_link},
    io::{Error, Result},
    path::{Path, PathBuf},
    root,
};
use alloc::{borrow::ToOwned, vec, vec::Vec};

/// The most links followed, the kernel's own limit.
const LINKS: usize = 40;
const NOENT: i32 = 2;
const INVAL: i32 = 22;
const NOTDIR: i32 = 20;
const LOOP: i32 = 40;

fn current() -> Result<Vec<u8>> {
    if root::inside().is_some() {
        return Ok(Vec::new());
    }
    let mut b = vec![0; 4096];
    let n = call::getcwd(&mut b)?;
    b.truncate(n.saturating_sub(1));
    // One outside what this process sees is given without its first slash.
    if b.first() == Some(&b'/') { Ok(b) } else { Err(Error::Os(NOENT)) }
}

pub fn canonicalize(p: impl AsRef<Path>) -> Result<PathBuf> {
    let p = p.as_ref();
    if p.as_bytes().is_empty() {
        return Err(Error::Os(NOENT));
    }
    walk(p, if p.is_absolute() { Vec::new() } else { current()? })
}

/// `p` from the directory `real`: what is known to hold no link, without a slash at its end, so nothing for the root.
pub(super) fn walk(p: &Path, mut real: Vec<u8>) -> Result<PathBuf> {
    if real == b"/" {
        real.clear();
    }
    // What is left to walk, the next part last.
    let split = |b: &[u8]| b.split(|&c| c == b'/').rev().map(<[u8]>::to_vec).collect::<Vec<_>>();
    let mut todo = split(p.as_bytes());
    let (mut links, mut folder) = (0, true);
    while let Some(part) = todo.pop() {
        // `a/`, `a/.` and `a/..` are only there when `a` is a directory.
        if part.is_empty() || part == b"." || part == b".." {
            if !folder {
                let dir: PathBuf = real.clone().into();
                if !metadata(&dir)?.is_dir() {
                    return Err(Error::Os(NOTDIR));
                }
                folder = true;
            }
            if part == b".." {
                real.truncate(real.iter().rposition(|&c| c == b'/').unwrap_or(0));
            }
            continue;
        }
        let up = real.len();
        real.push(b'/');
        real.extend_from_slice(&part);
        let at: PathBuf = real.clone().into();
        match read_link(&at) {
            Ok(to) => {
                links += 1;
                if links > LINKS {
                    return Err(Error::Os(LOOP));
                }
                real.truncate(if to.is_absolute() { 0 } else { up });
                todo.extend(split(to.as_bytes()));
                folder = true;
            }
            // There, and not a link.
            Err(Error::Os(INVAL)) => folder = false,
            Err(e) => return Err(e),
        }
    }
    Ok(if real.is_empty() { Path::new("/").to_owned() } else { real.into() })
}
