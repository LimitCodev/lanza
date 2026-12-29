//! A state as a sorted list of records, its text and its name, and what is different in another.

use super::content::{by_content, hex, kept};
use crate::audit::digest::{Algo, of};
use crate::sys::prelude::*;

/// Part of what is named: another format gives other names, and no old one is read.
const MAGIC: &str = "lsinstalled-state 4\n";
/// The same for a state by content (`content.rs`): no id of one kind is ever one of the other.
const FILES: &str = "lsinstalled-files 1\n";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum What {
    /// The home directory it was taken for.
    Home,
    Directory,
    Program,
    Package,
    /// Something that starts by itself or lets someone in: `starts.rs`.
    Start,
}

impl What {
    const ALL: [(What, &str); 5] =
        [(What::Home, "h"), (What::Directory, "d"), (What::Program, "f"), (What::Package, "p"), (What::Start, "s")];
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Record {
    pub what: What,
    /// A path, or the name of a package.
    pub key: String,
    /// The version of a package, `Program` as text, `shut` for a directory that cannot be listed, what `starts.rs` makes.
    pub value: String,
}

/// The value of a program.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    /// Of the file, through links; `-` when that is a package's. By content, its SHA-256, size, mode and what brought it, with spaces
    /// between.
    pub stamp: String,
    /// The one of Flatpak, Nix, snap or Homebrew it belongs to, and its version.
    pub package: Option<(String, String)>,
    /// Where a link ends.
    pub target: String,
}

impl Program {
    pub fn text(&self) -> String {
        let (name, version) = self.package.as_ref().map_or(("", ""), |p| (&p.0, &p.1));
        [&self.stamp, name, version, &self.target].join("\n")
    }

    pub fn parse(t: &str) -> Self {
        // The target last: only a path may have a line break of its own.
        let mut f = t.splitn(4, '\n').map(str::to_owned);
        let mut next = || f.next().unwrap_or_default();
        let (stamp, name, version, target) = (next(), next(), next(), next());
        Program { stamp, package: (!name.is_empty()).then_some((name, version)), target }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// Whether its files are known by what they hold and not by their stamps.
    pub by_content: bool,
    pub records: Vec<Record>,
}

/// What a record is of, its key, and its values before and now that the other does not have.
pub type Difference<'a> = (What, &'a str, Vec<&'a str>, Vec<&'a str>);

impl State {
    /// Of the kind that is taken now.
    pub fn new(mut records: Vec<Record>) -> Self {
        let by_content = by_content();
        for r in &mut records {
            let strange = by_content && matches!(r.what, What::Program | What::Start);
            for t in [&mut r.key, &mut r.value] {
                // Here, and not in its text: what is read back from there has to be the same state.
                if t.contains(['\0', '\u{fffd}']) {
                    *t = kept(t, strange);
                }
            }
        }
        // One package for two architectures is one, of one version.
        records.sort();
        records.dedup();
        State { by_content, records }
    }

    /// Three fields a record, each ended by a zero: the only byte that no path has.
    pub fn text(&self) -> String {
        let mut t = String::from(if self.by_content { FILES } else { MAGIC });
        for r in &self.records {
            let (_, w) = What::ALL[r.what as usize];
            for f in [w, &r.key, &r.value] {
                t.push_str(f);
                t.push('\0');
            }
        }
        t
    }

    pub fn parse(t: &str) -> Option<Self> {
        let by_content = t.starts_with(FILES);
        let t = t.strip_prefix(if by_content { FILES } else { MAGIC })?;
        let mut f = t.strip_suffix('\0').unwrap_or_default().split('\0');
        let mut records = Vec::new();
        while let Some(w) = f.next().filter(|w| !w.is_empty()) {
            let what = What::ALL.iter().find(|a| a.1 == w)?.0;
            records.push(Record { what, key: f.next()?.into(), value: f.next()?.into() });
        }
        Some(State { by_content, records })
    }

    /// 16 digits: enough that no two states of anyone meet, and few to carry around.
    pub fn id(&self) -> String {
        hex(&of(Algo::Sha256, self.text().as_bytes())[..8])
    }

    pub fn has_packages(&self) -> bool {
        self.records.iter().any(|r| r.what == What::Package)
    }

    pub fn dirs(&self) -> Vec<String> {
        self.keys(What::Directory).map(str::to_owned).collect()
    }

    pub fn home(&self) -> Option<&str> {
        self.keys(What::Home).next()
    }

    fn keys(&self, of: What) -> impl Iterator<Item = &str> {
        self.records.iter().filter(move |r| r.what == of).map(|r| &r.key[..])
    }

    /// Whether `path` is in a directory that could not be listed.
    fn unseen(&self, path: &str) -> bool {
        let dir = path.rsplit_once('/').map_or("", |p| p.0);
        self.records.iter().any(|r| r.what == What::Directory && r.key == dir && r.value == "shut")
    }

    /// The records from `at` on that are of the same thing as the first.
    fn group(&self, at: usize) -> &[Record] {
        let rest = &self.records[at..];
        let same = |r: &&Record| (r.what, &r.key) == (rest[0].what, &rest[0].key);
        &rest[..rest.iter().take_while(same).count()]
    }

    pub fn differences<'a>(&'a self, now: &'a State) -> Vec<Difference<'a>> {
        let (mut found, mut i, mut j) = (Vec::new(), 0, 0);
        // Both in order: the next of each is of the same thing, or the smaller one is only there.
        while i < self.records.len() || j < now.records.len() {
            let (a, b) = (self.records.get(i), now.records.get(j));
            let of = |r: &'a Record| (r.what, &r.key[..]);
            let first = a.map(of).into_iter().chain(b.map(of)).min().unwrap_or((What::Package, ""));
            let was = if a.map(of) == Some(first) { self.group(i) } else { &[] };
            let is = if b.map(of) == Some(first) { now.group(j) } else { &[] };
            (i, j) = (i + was.len(), j + is.len());
            let only = |a: &'a [Record], b: &[Record]| -> Vec<&'a str> {
                a.iter().filter(|r| !b.contains(r)).map(|r| &r.value[..]).collect()
            };
            let (w, n) = (only(was, is), only(is, was));
            // A program not seen is not one that came or went.
            let blind = first.0 == What::Program && (self.unseen(first.1) || now.unseen(first.1));
            if !(blind || w.is_empty() && n.is_empty()) {
                found.push((first.0, first.1, w, n));
            }
        }
        found
    }
}
