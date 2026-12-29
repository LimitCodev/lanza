//! Who is let into a directory, and whose a file is.

use super::check::File;
use crate::sys::prelude::*;
use crate::sys::{
    borrow::Cow,
    call,
    fs::{self, Metadata},
    os::unix::fs::MetadataExt as _,
    path::Path,
    root,
};

/// The user and group that the kernel shows for those a container does not know.
pub const NOBODY: u32 = 65534;

pub fn text(b: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(b)
}

/// Where a link leads.
pub fn leads(p: &Path) -> Vec<u8> {
    fs::read_link(p).map(|t| call::as_bytes(&t).to_vec()).unwrap_or_default()
}

/// `nobody`, of the system at `top`.
pub fn strangers(top: &Path) -> Option<u32> {
    let here = |p| root::outside(|| fs::read_to_string(p).unwrap_or_default());
    let usr = fs::metadata(top.join("usr")).map(|m| m.uid());
    nobody(&here("/proc/self/uid_map"), &here("/proc/sys/kernel/osrelease"), usr.ok())
}

/// Whom a file is shown to be of when its owner is not known here, by the map of `users`. A gVisor without root says that it
/// knows them all, and shows root's files as nobody's: `/usr` too. On another `kernel` such a `/usr` was given away.
pub fn nobody(users: &str, kernel: &str, usr: Option<u32>) -> Option<u32> {
    let all = users.split_whitespace().eq(["0", "0", "4294967295"]);
    let hides = kernel.trim_end().ends_with("-gvisor") && usr == Some(NOBODY);
    (!all || hides).then_some(NOBODY)
}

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
