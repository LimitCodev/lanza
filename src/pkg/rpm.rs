//! rpm's database where it is an SQLite file (Fedora 33, RHEL 9 and later): one row per package, holding its header, a
//! list of tagged values (<https://rpm.org/docs/latest/manual/format_header.html>).

use super::sqlite::{Cell, Sqlite, columns};
use crate::sys::prelude::*;
use crate::sys::{fs, path::Path};

/// Fedora's place, and the older one; on Fedora the second is a link to the first.
pub const PLACES: [&str; 2] = ["usr/lib/sysimage/rpm/rpmdb.sqlite", "var/lib/rpm/rpmdb.sqlite"];

const NAME: u32 = 1000;
const VERSION: u32 = 1001;
const RELEASE: u32 = 1002;
const EPOCH: u32 = 1003;
const DIR_INDEXES: u32 = 1116;
const BASE_NAMES: u32 = 1117;
const DIR_NAMES: u32 = 1118;

pub fn open(root: &Path) -> Option<Sqlite> {
    PLACES.iter().find_map(|p| Sqlite::open(&root.join(p)))
}

/// Whether there is a database, also one that `open` cannot make sense of or that this user cannot reach.
pub fn there(root: &Path) -> bool {
    PLACES.iter().any(|p| !fs::metadata(root.join(p)).is_err_and(|e| crate::cmds::nowhere(&e)))
}

/// Calls `package` with the header of each installed package, until it returns `None`.
fn headers(db: &Sqlite, mut package: impl FnMut(&Header) -> Option<()>) -> Option<()> {
    db.table("Packages", &mut |r| package(&Header::new(columns(r)?.get(1)?)?))
}

/// Where the header of each installed package is, for `header`, how long it is, and whether that is all of them.
pub fn rows(db: &Sqlite) -> (Vec<(Cell, u64)>, bool) {
    db.cells("Packages")
}

/// Calls `package` with the header that is at `at`.
pub fn header(db: &Sqlite, at: Cell, package: impl FnOnce(&Header) -> Option<()>) -> Option<()> {
    package(&Header::new(columns(&db.cell(at)?)?.get(1)?)?)
}

/// Calls `package` with each installed package: name, version, and its files as (directory, name).
pub fn packages(db: &Sqlite, mut package: impl FnMut(&str, &str, &[(&str, &str)])) -> Option<()> {
    headers(db, |h| {
        let (name, ver) = name(h)?;
        let files = files(h)?;
        let text = |s| str::from_utf8(s).unwrap_or_default();
        package(name, &ver, &files.iter().map(|(d, f)| (text(d), text(f))).collect::<Vec<_>>());
        Some(())
    })
}

/// The name of a package, and its version as rpm prints `%{EVR}`.
pub fn name<'a>(h: &Header<'a>) -> Option<(&'a str, String)> {
    let one = |tag| h.strings(tag)?.next();
    let (name, ver, rel) = (one(NAME)?, one(VERSION)?, one(RELEASE)?);
    let epoch = h.numbers(EPOCH).and_then(|mut n| n.next()).map(|e| format!("{e}:")).unwrap_or_default();
    Some((name, format!("{epoch}{ver}-{rel}")))
}

/// Its files, as (directory, name).
pub fn files<'a>(h: &Header<'a>) -> Option<Vec<(&'a [u8], &'a [u8])>> {
    let dirs: Vec<&[u8]> = h.bytes(DIR_NAMES).into_iter().flatten().collect();
    // A package without files has none of the three.
    let files = h.bytes(BASE_NAMES).into_iter().flatten().zip(h.numbers(DIR_INDEXES).into_iter().flatten());
    files.map(|(f, d)| Some((*dirs.get(d as usize)?, f))).collect()
}

/// A package's header: how many entries, how much data, the entries (tag, type, offset, count), the data.
pub struct Header<'a> {
    index: &'a [[u8; 16]],
    data: &'a [u8],
}

fn number(b: &[u8]) -> u32 {
    b.iter().fold(0, |a, x| a << 8 | u32::from(*x))
}

impl<'a> Header<'a> {
    pub fn new(b: &'a [u8]) -> Option<Self> {
        let entries = number(b.get(..4)?) as usize;
        let (index, data) = b.get(8..)?.split_at_checked(entries.checked_mul(16)?)?;
        Some(Header { index: index.as_chunks().0, data })
    }

    /// The type of `tag`, how many values it has, and the data from the first on.
    fn entry(&self, tag: u32) -> Option<(u32, usize, &'a [u8])> {
        let e = self.index.iter().find(|e| number(&e[..4]) == tag)?;
        Some((number(&e[4..8]), number(&e[12..]) as usize, self.data.get(number(&e[8..12]) as usize..)?))
    }

    /// One string (6), a list (8) or a translated one (9), each ended by a NUL. One that is not UTF-8 comes out empty.
    pub fn strings(&self, tag: u32) -> Option<impl Iterator<Item = &'a str>> {
        Some(self.bytes(tag)?.map(|s| str::from_utf8(s).unwrap_or_default()))
    }

    /// The same, as they are: names of files can be anything.
    pub fn bytes(&self, tag: u32) -> Option<impl Iterator<Item = &'a [u8]>> {
        let (kind, n, data) = self.entry(tag)?;
        matches!(kind, 6 | 8 | 9).then(|| data.split(|&c| c == 0).take(n))
    }

    /// Numbers of 8 bits (1, a character, and 2), 16 (3) or 32 (4).
    pub fn numbers(&self, tag: u32) -> Option<impl Iterator<Item = u32>> {
        let (kind, n, data) = self.entry(tag)?;
        let size = *[1, 1, 2, 4].get(kind.checked_sub(1)? as usize)?;
        Some(data.chunks_exact(size).take(n).map(number))
    }
}
