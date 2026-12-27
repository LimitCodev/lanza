//! Portage's database (Gentoo): a directory for each package under that of its category, named `name-version`, with its files
//! in `CONTENTS`, one on each line.

use super::{PORTAGE, Scan, file_name, list, read};
use crate::sys::path::{Path, PathBuf};
use crate::sys::prelude::*;

/// What a line of `CONTENTS` says that a path is.
pub enum Entry<'a> {
    Dir,
    /// A file, with its MD5 in hexadecimal.
    File(&'a [u8]),
    /// A link, and where it leads.
    Link(&'a [u8]),
    Other,
}

/// The categories. `lost+found` is there where the directory is a disk of its own.
pub fn categories(root: &Path, whole: &mut bool) -> Vec<PathBuf> {
    let mut all = list(&root.join(PORTAGE), whole);
    all.retain(|p| !matches!(file_name(p).as_str(), "lost+found" | "CVS") && !hidden(p));
    all
}

/// Its locks and caches.
fn hidden(p: &Path) -> bool {
    file_name(p).starts_with('.')
}

/// The directory of each package, and whether one is being installed or was left halfway.
pub fn packages(root: &Path, whole: &mut bool) -> (Vec<PathBuf>, bool) {
    let mut all: Vec<PathBuf> = Vec::new();
    for c in categories(root, whole) {
        all.extend(list(&c, whole));
    }
    all.retain(|p| !hidden(p));
    let before = all.len();
    all.retain(|p| !file_name(p).starts_with("-MERGING-"));
    let busy = all.len() < before;
    (all, busy)
}

/// `bash-5.3_p20-r1`: the version is what follows the last hyphen, with the revision that may follow it.
pub fn name(dir: &str) -> Option<(&str, &str)> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let end = dir.rsplit_once('-').filter(|(_, r)| r.strip_prefix('r').is_some_and(digits)).map_or(dir, |s| s.0);
    let at = end.rfind('-')?;
    let ver = &dir[at + 1..];
    (at > 0 && ver.starts_with(|c: char| c.is_ascii_digit())).then_some((&dir[..at], ver))
}

/// Categories whose packages are named after another thing: a user, a group, a choice among programs, whatever does a job.
const STANDS_FOR: [&str; 4] = ["acct-group", "acct-user", "app-alternatives", "virtual"];

/// Name and version of the package in the directory `d`. Without its category, but for those that are not what they are
/// named after: `acct-user/man` is not `man`.
pub fn package(d: &Path) -> Option<(String, String)> {
    let dir = file_name(d);
    let (name, ver) = name(&dir)?;
    let category = d.parent().map(file_name).filter(|c| STANDS_FOR.contains(&&**c));
    Some((category.map_or_else(|| name.into(), |c| format!("{c}/{name}")), ver.into()))
}

/// A line of `CONTENTS`: `dir PATH`, `obj PATH MD5 TIME`, `sym PATH -> TARGET TIME`, `fif PATH` or `dev PATH`. A path can have
/// spaces.
pub fn entry(l: &[u8]) -> Option<(&[u8], Entry<'_>)> {
    let last = |l: &'_ [u8]| l.iter().rposition(|&c| c == b' ');
    let (kind, rest) = l.split_at_checked(4)?;
    let (path, entry) = match kind {
        b"dir " => (rest, Entry::Dir),
        b"fif " | b"dev " => (rest, Entry::Other),
        b"obj " => {
            let rest = &rest[..last(rest)?];
            let at = last(rest)?;
            (&rest[..at], Entry::File(&rest[at + 1..]))
        }
        b"sym " => {
            let rest = &rest[..last(rest)?];
            let at = rest.windows(4).rposition(|w| w == b" -> ")?;
            (&rest[..at], Entry::Link(&rest[at + 4..]))
        }
        _ => return None,
    };
    Some((path.strip_prefix(b"/")?, entry))
}

impl Scan<'_> {
    pub(super) fn portage(&mut self) {
        let (all, busy) = packages(self.root, &mut self.whole);
        self.busy |= busy;
        for d in all {
            let Some((name, ver)) = package(&d) else { continue };
            let Ok(t) = read(&d.join("CONTENTS")) else {
                self.whole = false;
                continue;
            };
            self.whole &= t.is_empty() || t.ends_with('\n');
            let lines = t.lines().map(|l| entry(l.as_bytes()));
            self.whole &= lines.clone().all(|e| e.is_some());
            let files = lines.flatten().filter(|e| !matches!(e.1, Entry::Dir));
            self.package(&name, &ver, files.filter_map(|e| str::from_utf8(e.0).ok()));
        }
    }
}
