//! All that is installed, at once and whole: what a state (`state.rs`) is made of. And when it cannot be: a package manager
//! that is at work, or one that is not read here.

use super::{
    Now, cached, db,
    index::{Index, Source},
    others, programs, rebuild, rpm, stamps, usable,
};
use crate::sys::prelude::*;
use crate::sys::{fs, io::ErrorKind, os::unix::fs::MetadataExt as _, path::Path};

/// Name, version, and the files it has in a `bin`, an `sbin` or the directories asked for.
pub type Installed = (String, String, Vec<String>);

/// Every installed package, once for each version, in no order, all from one reading; `dirs` as in `scan`. Or why there may
/// be more: one missing from the list would be told as not installed.
pub fn all(dirs: &[String]) -> Result<Vec<Installed>, &'static str> {
    cached(|index, now| all_at(Path::new("/"), dirs, index, now))
}

pub(super) type All = (Result<Vec<Installed>, &'static str>, Option<String>);

pub(super) fn all_at(root: &Path, dirs: &[String], mut index: Option<Index>, now: &Now) -> All {
    const AT_WORK: &str = "a package manager is at work";
    // Before anything else: what is on the disk is ahead of its database from the first file on.
    if root.join(db::PACMAN_LOCK).exists() || locked(root) {
        return (Err(AT_WORK), None);
    }
    let extra = others(dirs.iter().cloned());
    // Without the directories indexed for what someone once asked for: a state is not of who asked what before.
    let program = programs(root, &extra);
    let packages = |i: &mut Index| {
        let mut all = i.packages()?;
        for p in &mut all {
            p.2.retain(&program);
        }
        Some(all)
    };
    if let Some(found) = index.as_mut().filter(|i| usable(i, &extra, now)).and_then(packages) {
        return (Ok(found), None);
    }
    let (db, new, keep) = rebuild(root, extra, index.as_ref().map_or(&[], |i| &i.dirs), now);
    let found = Index::open(Source::Text(&new)).and_then(|mut i| packages(&mut i));
    let found = match found.filter(|_| db.whole) {
        _ if db.busy => Err(AT_WORK),
        Some(f) => Ok(f),
        None => Err("a package database could not be read whole"),
    };
    (found, keep.then_some(new))
}

pub fn locked(root: &Path) -> bool {
    let list = || crate::cache::bytes(Path::new("/proc/locks"), 1 << 20);
    held(root, &crate::sys::root::outside(list).unwrap_or_default())
}

/// Whether a process has one of the files that apk, rpm and xbps lock while they work, as `locks`, the kernel's list, says.
/// Taking the lock to find out could make one that starts just then fail.
pub(super) fn held(root: &Path, locks: &[u8]) -> bool {
    const LOCKS: [&str; 5] = [
        "lib/apk/db/lock",
        "usr/lib/apk/db/lock",
        "usr/lib/sysimage/rpm/.rpm.lock",
        "var/lib/rpm/.rpm.lock",
        "var/db/xbps/lock",
    ];
    let text = String::from_utf8_lossy(locks);
    LOCKS.iter().filter_map(|p| fs::metadata(root.join(p)).ok()).any(|m| {
        // `1: FLOCK  ADVISORY  WRITE 4242 00:2f:1234 0 EOF`: the inode is what `stat` says also where the device is not.
        let file = format!(":{}", m.ino());
        text.lines().any(|l| l.contains(" WRITE ") && l.split(' ').any(|f| f.ends_with(&file)))
    })
}

/// What moves when a package comes or goes.
pub fn moved() -> String {
    stamps(Path::new("/"))
}

pub(super) fn blank(stamps: &str) -> bool {
    stamps.split(super::SEP).all(|s| s == "-")
}

pub const PART: &str = "the package database could not be read whole";

/// Why no package can be told for any program here, when that is so. Without any database it is a machine without packages,
/// or a sandbox that shows the programs and not the list of what brought them: which of the two cannot be told from inside.
pub fn blind(root: &Path) -> Option<String> {
    if !blank(&stamps(root)) {
        return None;
    }
    let why = |m| format!("{m} packages are not read");
    let none = || if db::closed(root) { PART } else { "no package database was found" }.into();
    Some(unread(root).map_or_else(none, why))
}

/// Where a package manager not read here keeps its database.
const UNREAD: [(&str, &str); 6] = [
    ("usr/lib/sysimage/rpm", "rpm"),
    ("var/lib/rpm", "rpm"),
    ("usr/share/clear/bundles", "swupd"),
    ("var/guix/db", "Guix"),
    ("data/data/com.termux/files/usr/var/lib/dpkg", "Termux"),
    // The last: its packages are found by name all the same (`nix.rs`), and those of another would go unsaid.
    ("nix/var/nix/db", "Nix"),
];

/// A package manager this machine has and `scan` cannot read: a package missing from the answer may be there.
pub fn unread(root: &Path) -> Option<&'static str> {
    let read = |m: &str| m == "rpm" && rpm::open(root).is_some();
    let there = |p: &str| match fs::read_dir(root.join(p)) {
        Ok(mut d) => d.next().is_some(),
        // Closed itself, and not a directory on the way to it, where nothing says that it is there.
        Err(e) => e.kind() == ErrorKind::PermissionDenied && fs::metadata(root.join(p)).is_ok(),
    };
    UNREAD.iter().find(|(p, m)| there(p) && !read(m)).map(|u| u.1)
}
