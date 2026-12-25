//! Who is let into a directory, and whose a file is.

use super::check::{File, leads, text};
use crate::sys::prelude::*;
use crate::sys::{fs::Metadata, os::unix::fs::MetadataExt as _, path::Path};

/// The user or group `now` and the one recorded, when they are not the same and the kernel tells which it is.
pub fn other(now: u32, was: Option<u32>, nobody: Option<u32>) -> Option<(u32, u32)> {
    Some((now, was.filter(|w| *w != now && Some(now) != nobody)?))
}

/// What is said of a directory: that it lets someone in, or is one no more. Others may bring it too, with other permissions,
/// and its content is that of its files. What is under `dev` is mounted when the machine starts.
pub fn directory(f: &File, p: &Path, m: &Metadata, nobody: Option<u32>) -> Option<String> {
    let mode = m.mode() & 0o7777;
    let mut notes = Vec::new();
    if m.is_symlink() {
        notes.push(format!("a link to {}, was a directory", text(&leads(p))));
    } else if !m.is_dir() {
        notes.push("not a directory any more".into());
    }
    if let Some(was) = f.mode.filter(|was| m.is_dir() && (mode & 0o022 & !was | was & 0o1000 & !mode) != 0) {
        notes.push(format!("mode {mode:04o}, was {was:04o}"));
    }
    if let Some((now, was)) = other(m.uid(), f.owner.0, nobody) {
        notes.push(format!("owner {now}, was {was}"));
    }
    (!notes.is_empty() && !f.path.starts_with(b"dev/")).then(|| notes.join(", "))
}
