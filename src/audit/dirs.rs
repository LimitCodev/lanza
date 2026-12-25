//! Who is let into a directory, and whose a file is.

use super::check::{File, leads, text};
use crate::sys::prelude::*;
use crate::sys::{
    fs::{self, Metadata},
    os::unix::fs::MetadataExt as _,
    path::Path,
};

/// The user or group `now` and the one recorded, when they are not the same and the kernel tells which it is.
pub fn other(now: u32, was: Option<u32>, nobody: Option<u32>) -> Option<(u32, u32)> {
    Some((now, was.filter(|w| *w != now && Some(now) != nobody)?))
}

/// A directory is told of when it lets someone in: others may bring it too, with other permissions, and its content is
/// that of its files. One moved elsewhere, with a link in its place, is looked at where it is. What is under `dev` is
/// mounted when the machine starts.
pub fn directory(f: &File, p: &Path, m: &Metadata, nobody: Option<u32>) -> Option<String> {
    let there = if m.is_symlink() { fs::metadata(p).ok() } else { None };
    let (m, mut notes) = (there.as_ref().unwrap_or(m), Vec::new());
    let mode = m.mode() & 0o7777;
    if !m.is_dir() && !m.is_symlink() {
        notes.push("not a directory any more".into());
    }
    if let Some(was) = f.mode.filter(|was| m.is_dir() && (mode & 0o022 & !was | was & 0o1000 & !mode) != 0) {
        notes.push(format!("mode {mode:04o}, was {was:04o}"));
    }
    if let Some((now, was)) = other(m.uid(), f.owner.0, nobody) {
        notes.push(format!("owner {now}, was {was}"));
    }
    if notes.is_empty() || f.path.starts_with(b"dev/") {
        return None;
    }
    if there.is_some() {
        notes.insert(0, format!("a link to {}", text(&leads(p))));
    }
    Some(notes.join(", "))
}
