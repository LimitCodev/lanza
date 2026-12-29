//! What starts by itself, and who is let in: units, cron, shells, accounts, keys, what agents run. An installer leaves these
//! behind as well as programs, and nobody's list has them.
//!
//! Each is known by what it says and not by the stamp of its file: `usermod` and systemd write the same text again. Nothing of
//! that text is kept or shown, since a job or a unit can have a password in it. What this user cannot read is known by its
//! stamp: that it changed is told, and not what.

mod accounts;
mod json;
mod notes;
mod parts;
pub mod places;

use super::{
    content::{by_content, hex, large},
    record::{Record, What},
};
use crate::audit::digest::{Algo, of};
use crate::cache;
use crate::cmds::{nowhere, told};
use crate::sys::os::unix::fs::PermissionsExt as _;
use crate::sys::prelude::*;
use crate::sys::{call, fs, io::ErrorKind, path::Path};
pub use notes::{leads, note};
use places::{LINKS, PLACES, UNITS};

/// A larger file is known by its stamp. None that a person wrote is, but Claude Code keeps its counters and the history of
/// every project in the file that has its MCP servers: by its stamp that one would change every minute.
const MAX: u64 = 64 << 20;

/// The value of a record, as text of five lines.
#[derive(Default)]
struct Start<'a> {
    tag: &'a str,
    /// The start of the SHA-256 of what it says, or its stamp; of a link to a unit, whether that is there.
    print: &'a str,
    mode: &'a str,
    /// Of the settings of an agent, `parts.rs`.
    count: &'a str,
    /// Where a link leads. The last: a path may have a line break.
    target: &'a str,
}

impl<'a> Start<'a> {
    fn parse(t: &'a str) -> Self {
        let mut f = t.splitn(5, '\n');
        let mut next = || f.next().unwrap_or_default();
        Start { tag: next(), print: next(), mode: next(), count: next(), target: next() }
    }
}

/// All there is under `root`, for whoever has `home`.
pub fn all(root: &str, home: Option<&str>) -> Vec<Record> {
    let mut found = Found { root, home, records: Vec::new() };
    for dir in found.paths(UNITS) {
        found.units(&dir);
    }
    for p in found.paths(LINKS) {
        found.link("boot-link", &p);
    }
    for place in PLACES {
        for p in found.paths(place.files) {
            found.file(place.tag, place.lines, &p);
        }
    }
    found.accounts();
    found.records
}

struct Found<'a> {
    root: &'a str,
    home: Option<&'a str>,
    records: Vec<Record>,
}

impl Found<'_> {
    fn add(&mut self, path: &str, tag: &str, print: &str, mode: &str, count: &str, target: &str) {
        let value = [tag, print, mode, count, target].join("\n");
        self.records.push(Record { what: What::Start, key: path.into(), value });
    }

    fn paths(&self, patterns: &str) -> Vec<String> {
        paths(self.root, self.home, patterns)
    }

    /// The units in `dir`, and the links that start them.
    fn units(&mut self, dir: &str) {
        let Some(names) = list(dir) else { return self.file("units", "", dir) };
        for n in names.into_iter().filter(|n| !n.starts_with('.')) {
            let path = format!("{dir}/{n}");
            let kind = extension(&n);
            match told(fs::symlink_metadata(&path)) {
                Some(m)
                    if ["wants", "requires", "upholds", "d"].contains(&kind)
                        && (m.is_dir() || m.is_symlink() && told(fs::metadata(&path)).is_some_and(|m| m.is_dir())) =>
                {
                    let Some(names) = list(&path) else {
                        self.file("units", "", &path);
                        continue;
                    };
                    for u in names.into_iter().filter(|n| !n.starts_with('.')) {
                        let path = format!("{path}/{u}");
                        if kind == "d" { self.file("unit.d", "", &path) } else { self.link("starts", &path) }
                    }
                }
                Some(m) if m.is_symlink() => self.link("unit-link", &path),
                Some(_) => self.file("unit", "", &path),
                None => self.odd("unit", &path),
            }
        }
    }

    /// A link that says something by being there: what the unit at its other end says is for its package.
    fn link(&mut self, tag: &str, path: &str) {
        let Some(to) = told(fs::read_link(path)) else {
            // For runit a directory is a service as well as a link to one.
            if tag == "boot-link" {
                self.file("boot", "", &format!("{path}/run"));
            }
            return self.odd(tag, path);
        };
        // Which every running system has, and an image does not.
        let null = by_content() && *to == *Path::new("/dev/null");
        let there = match fs::metadata(path) {
            _ if null => "there",
            Err(e) if nowhere(&e) => "gone",
            // What this user cannot look at is not told as gone.
            r => told(r).map_or("shut", |_| "there"),
        };
        // `systemctl link` starts a unit from anywhere, where nothing else tells that it changed.
        let end = (tag != "boot-link" && there == "there" && !null).then(|| told(fs::canonicalize(path))).flatten();
        let end = end.filter(|e| !self.has(e)).map(|e| {
            let text = told(cache::try_bytes(&e, MAX)).map(|t| print(&t));
            let m = || told(fs::metadata(&e));
            text.or_else(|| if by_content() { large(&e, &m()?) } else { Some(cache::stamp_of(&m()?)) })
        });
        self.add(path, tag, &end.flatten().unwrap_or_else(|| there.into()), "", "", &to.to_string_lossy());
    }

    /// Whether the unit at `end` is looked at by itself, or is where packages put theirs.
    fn has(&self, end: &Path) -> bool {
        let packages = ["/usr/lib/systemd", "/lib/systemd"].map(|d| format!("{}{d}", self.root));
        // Right there, by a name that is not passed over: one deeper is looked at by nobody.
        let seen = end.file_name().is_some_and(|n| !n.to_string_lossy().starts_with('.'));
        packages.iter().any(|d| end.strip_prefix(d).is_ok())
            || seen && self.paths(UNITS).iter().any(|d| end.parent() == Some(Path::new(d)))
    }

    /// One whose name is not text cannot be asked about by the name it has here: that it is there is known, and no more.
    fn odd(&mut self, tag: &str, path: &str) {
        if path.contains('\u{fffd}') {
            self.add(path, tag, "odd", "", "", "");
        }
    }

    fn file(&mut self, tag: &str, lines: &str, path: &str) {
        let m = match fs::symlink_metadata(path) {
            Ok(m) => m,
            Err(e) if e.kind() == ErrorKind::PermissionDenied => return self.add(path, tag, "shut", "", "", ""),
            Err(e) => {
                told::<()>(Err(e));
                return self.odd(tag, path);
            }
        };
        let link = m.is_symlink().then(|| told(fs::read_link(path))).flatten();
        let to = link.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let m = if m.is_symlink() { told(fs::metadata(path)) } else { Some(m) };
        let Some(m) = m.filter(|m| !m.is_dir() || list(path).is_none()).filter(|m| m.is_file() || m.is_dir()) else {
            // Nothing to read, as `/dev/null`; without a link, nothing at all.
            if !to.is_empty() {
                self.add(path, tag, "none", "", "", &to);
            }
            return;
        };
        let mode = format!("{:o}", m.permissions().mode() & 0o7777);
        let text = if m.is_file() && m.len() <= MAX {
            cache::try_bytes(Path::new(path), MAX).map_err(Some)
        } else {
            Err(None)
        };
        let text = match text {
            Ok(t) => t,
            Err(why) => {
                let shut = m.is_dir() || why.as_ref().is_some_and(|e| e.kind() == ErrorKind::PermissionDenied);
                if let Some(e) = why {
                    told::<()>(Err(e));
                }
                let print = if by_content() {
                    large(Path::new(path), &m).unwrap_or_else(|| "shut".into())
                } else {
                    format!("{}{}", if shut { "shut " } else { "" }, cache::stamp_of(&m))
                };
                return self.add(path, tag, &print, &mode, "", &to);
            }
        };
        // What a container manager leaves where it mounted its own.
        if tag == "hosts" && text.is_empty() && by_content() {
            return;
        }
        let (mut said, mut count) = (text, String::new());
        if tag == "agent" {
            count = parts::parts(path, &said);
        }
        if path.ends_with("/.claude.json") {
            said = json::parts(said);
            if said.is_empty() {
                return;
            }
        } else if !lines.is_empty() {
            count = String::from_utf8_lossy(&said).lines().filter(|l| counts(l, tag)).count().to_string();
        } else if tag == "desktop" {
            let text = String::from_utf8_lossy(&said);
            // As the desktop reads it: in this group alone, and the last one counts.
            let (mut ours, mut hidden) = (false, false);
            for l in text.lines().map(str::trim) {
                if l.starts_with('[') {
                    ours = l == "[Desktop Entry]";
                } else if let Some((_, v)) = l.split_once('=').filter(|(k, _)| ours && k.trim_end() == "Hidden") {
                    hidden = v.trim_start() == "true";
                }
            }
            count = if hidden { "0" } else { "1" }.into();
        }
        self.add(path, tag, &print(&said), &mode, &count, &to);
    }
}

/// The paths under `root` that `patterns` are of, for whoever has `home`. A directory that cannot be listed is one.
pub fn paths(root: &str, home: Option<&str>, patterns: &str) -> Vec<String> {
    let mut all = Vec::new();
    for p in patterns.split_whitespace() {
        let (start, rest) = match (p.strip_prefix('~'), p.strip_prefix("$RUN")) {
            (Some(rest), _) => match home {
                Some(h) => (h.to_owned(), rest),
                None => continue,
            },
            (_, Some(rest)) => (format!("{root}/run/user/{}", if by_content() { 0 } else { call::geteuid() }), rest),
            _ => (root.to_owned(), p),
        };
        let mut found = vec![start];
        for part in rest.split('/').skip(1) {
            found = match part.split_once('*') {
                None => found.iter().map(|d| format!("{d}/{part}")).collect(),
                Some((a, z)) => {
                    // A shell and cron pass over hidden names; what reads a directory by the end of each name does not.
                    let seen = |n: &String| a.starts_with('.') || !z.is_empty() || !n.starts_with('.');
                    let fits =
                        |n: &String| seen(n) && n.len() >= a.len() + z.len() && n.starts_with(a) && n.ends_with(z);
                    let names = |d: &String| match list(d) {
                        Some(names) => names.into_iter().filter(fits).map(|n| format!("{d}/{n}")).collect(),
                        None => vec![d.clone()],
                    };
                    found.iter().flat_map(names).collect()
                }
            };
        }
        all.extend(found);
    }
    all.sort();
    all.dedup();
    all
}

/// The names in `dir`, one that is not text with a mark in place of what is not; nothing when there is no such directory. `None` when this user cannot list it.
fn list(dir: &str) -> Option<Vec<String>> {
    let entries = match fs::read_dir(dir) {
        Err(e) if e.kind() == ErrorKind::PermissionDenied => return None,
        r => told(r),
    };
    let names = entries.into_iter().flatten().filter_map(told);
    Some(names.map(|e| e.file_name().to_string_lossy().into_owned()).collect())
}

/// Whether a line says something: neither empty nor a comment, nor in a table of cron a variable.
fn counts(line: &str, tag: &str) -> bool {
    let l = line.trim_start();
    let first = l.split_whitespace().next().unwrap_or_default();
    !(l.is_empty() || l.starts_with('#') || tag == "cron" && first.contains('='))
}

fn extension(name: &str) -> &str {
    name.rsplit_once('.').map_or("", |n| n.1)
}

/// The start of the SHA-256 of `b`; by content all of it, as whoever makes both files can make two that start alike.
fn print(b: &[u8]) -> String {
    hex(&of(Algo::Sha256, b)[..if by_content() { 32 } else { 8 }])
}

/// Whether the value of a record says that this user could not read what is there.
pub fn shut(value: &str) -> bool {
    Start::parse(value).print.starts_with("shut")
}

#[cfg(test)]
mod tests;
