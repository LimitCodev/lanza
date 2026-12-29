//! rpm's database: an SQLite file (Fedora 33, RHEL 9 and later), one of rpm's own (openSUSE) or a Berkeley DB (RHEL 8 and
//! older). Each holds a header per package, a list of tagged values (<https://rpm.org/docs/latest/manual/format_header.html>).

mod bdb;
mod ndb;

pub use super::sqlite::Cell;

use super::sqlite::{Sqlite, columns};
use crate::sys::prelude::*;
use crate::sys::{fs, path::Path};
use bdb::Bdb;
use ndb::Ndb;

/// Fedora's directory, and the older one; on Fedora the second is a link to the first.
pub const DIRS: [&str; 2] = ["usr/lib/sysimage/rpm", "var/lib/rpm"];
/// Its names there, the newer first: a conversion can leave the old one.
pub const NAMES: [&str; 3] = ["rpmdb.sqlite", "Packages.db", "Packages"];

pub enum Rpm {
    Sqlite(Sqlite),
    Ndb(Ndb),
    Bdb(Bdb),
}

const NAME: u32 = 1000;
const VERSION: u32 = 1001;
const RELEASE: u32 = 1002;
const EPOCH: u32 = 1003;
/// What each file is to its package, and the mark of one that it names and does not bring.
pub const FLAGS: u32 = 1037;
pub const GHOST: u32 = 64;
const DIR_INDEXES: u32 = 1116;
const BASE_NAMES: u32 = 1117;
const DIR_NAMES: u32 = 1118;

/// Every place where it can be.
pub fn places() -> impl Iterator<Item = String> {
    DIRS.iter().flat_map(|d| NAMES.iter().map(move |n| format!("{d}/{n}")))
}

/// A database to read. Not a pipe, which would be waited for.
pub fn file(p: &Path) -> Option<fs::File> {
    Some(crate::cache::open(p, u64::MAX).ok()?.0)
}

/// The first that has a package, or else the first there is: Oracle Linux 9 has an empty one in the newer place. None when one
/// on the way there cannot be read: its packages would be missing without a word.
pub fn open(root: &Path) -> Option<Rpm> {
    let mut empty = None;
    for p in places().map(|p| root.join(p)) {
        let sqlite = Sqlite::open(&p).map(Rpm::Sqlite);
        let Some(db) = sqlite.or_else(|| Ndb::open(&p).map(Rpm::Ndb)).or_else(|| Bdb::open(&p).map(Rpm::Bdb)) else {
            if nowhere(&p) {
                continue;
            }
            return None;
        };
        if db.any() {
            return Some(db);
        }
        empty = empty.or(Some(db));
    }
    empty
}

/// Whether there is a database, also one that `open` cannot make sense of or that this user cannot reach.
pub fn there(root: &Path) -> bool {
    places().any(|p| !nowhere(&root.join(p)))
}

fn nowhere(p: &Path) -> bool {
    fs::metadata(p).is_err_and(|e| crate::cmds::nowhere(&e))
}

impl Rpm {
    /// Whether it holds a package, one that can be read or not.
    fn any(&self) -> bool {
        match self {
            Rpm::Sqlite(db) => {
                let mut any = false;
                // Stops at the first.
                let all = db.table("Packages", &mut |_| {
                    any = true;
                    None
                });
                any || all.is_none()
            }
            _ => !matches!(rows(self), (r, true) if r.is_empty()),
        }
    }

    /// Whether a change is being written, as far as that shows: in SQLite's log, or by rpm's lock.
    pub fn at_work(&self, root: &Path) -> bool {
        match self {
            Rpm::Sqlite(db) => db.at_work(),
            _ => super::all::locked(root),
        }
    }

    /// Whether what is read is whole also while a change is being written: only SQLite keeps the two apart.
    pub fn steady(&self) -> bool {
        matches!(self, Rpm::Sqlite(_))
    }
}

/// Calls `package` with the header of each installed package, until it returns `None`.
fn headers(db: &Rpm, mut package: impl FnMut(&Header) -> Option<()>) -> Option<()> {
    if let Rpm::Sqlite(db) = db {
        return db.table("Packages", &mut |r| package(&Header::new(columns(r)?.get(1)?)?));
    }
    let (rows, whole) = rows(db);
    rows.into_iter().try_for_each(|(at, _)| header(db, at, &mut package))?;
    whole.then_some(())
}

/// Where the header of each installed package is, for `header`, how long it is, and whether that is all of them.
pub fn rows(db: &Rpm) -> (Vec<(Cell, u64)>, bool) {
    match db {
        Rpm::Sqlite(db) => db.cells("Packages"),
        Rpm::Ndb(db) => db.cells(),
        Rpm::Bdb(db) => db.cells(),
    }
}

/// Calls `package` with the header that is at `at`.
pub fn header(db: &Rpm, at: Cell, package: impl FnOnce(&Header) -> Option<()>) -> Option<()> {
    match db {
        Rpm::Sqlite(db) => package(&Header::new(columns(&db.cell(at)?)?.get(1)?)?),
        Rpm::Ndb(db) => package(&Header::new(&db.cell(at)?)?),
        Rpm::Bdb(db) => package(&Header::new(&db.cell(at)?)?),
    }
}

/// Calls `package` with each installed package: name, version, and its files as (directory, name, whether it only names it).
pub fn packages(db: &Rpm, mut package: impl FnMut(&str, &str, &[(&str, &str, bool)])) -> Option<()> {
    headers(db, |h| {
        let (name, ver) = name(h)?;
        let files = files(h)?;
        let text = |s| str::from_utf8(s).unwrap_or_default();
        let flags = h.numbers(FLAGS).into_iter().flatten().chain(core::iter::repeat(0));
        let files = files.iter().zip(flags).map(|((d, f), flag)| (text(d), text(f), flag & GHOST != 0));
        package(name, &ver, &files.collect::<Vec<_>>());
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
        // One cut short would lose files without a word.
        let data = data.get(..number(&b[4..8]) as usize)?;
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
