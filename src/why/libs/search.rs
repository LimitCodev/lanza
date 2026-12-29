//! Where a loader looks for a library, in its order: what the program and its libraries say, what the environment does, the list of
//! the system, and its own directories.

use super::{Cache, Walk, set};
use crate::sys::prelude::*;
use crate::sys::{fs, path::Path};
use crate::{cache, cmds};

/// Where a library for some processors only lies, under the directory where the one for all of them does.
const VARIANTS: [&str; 11] = [
    "glibc-hwcaps/x86-64-v4",
    "glibc-hwcaps/x86-64-v3",
    "glibc-hwcaps/x86-64-v2",
    "tls",
    "haswell",
    "x86_64",
    "atomics",
    "tls/haswell",
    "tls/x86_64",
    "haswell/x86_64",
    "tls/haswell/x86_64",
];

impl Walk<'_> {
    /// Sets where all libraries are looked for: first, and last.
    pub fn places(&mut self, debian: &str) {
        if let Some(dirs) = set("LD_LIBRARY_PATH") {
            let end = if self.musl { [':', '\n'] } else { [':', ';'] };
            // Those of a program are looked for from where it is started, which for these is here.
            let of = |d: &str| if d.is_empty() { ".".into() } else { d.to_owned() };
            self.unsure |= dirs.contains(['$', '\u{fffd}']);
            self.asked = dirs.split(end).map(of).collect();
        }
        if !self.musl {
            // Of all distributions: one too many can hide what is missing, and never make it up.
            let dirs = ["/lib64", "/usr/lib64", "/lib", "/usr/lib"].map(String::from);
            self.last = [format!("/lib/{debian}"), format!("/usr/lib/{debian}")].into_iter().chain(dirs).collect();
            if !self.built.1 {
                self.last.extend(["/lib32", "/usr/lib32"].map(String::from));
            }
            return;
        }
        let name = self.loader.trim_start_matches("/lib/").trim_end_matches(".so.1");
        let text = match cache::try_bytes(Path::new(&format!("/etc/{name}.path")), 1 << 16) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => {
                self.unsure |= !cmds::nowhere(&e);
                String::new()
            }
        };
        let text = if text.is_empty() { "/lib:/usr/local/lib:/usr/lib" } else { &text };
        self.last = text.split([':', '\n']).filter(|d| !d.is_empty()).map(String::from).collect();
    }

    /// Finds the library `name` for the one that is `by` in the list of those loaded.
    pub fn find(&mut self, name: &str, by: usize) -> Option<usize> {
        if name.contains('/') {
            let path = self.expand(name, by)?;
            return self.file(path);
        }
        let mut dirs = self.before(by);
        let mut found = self.among(&dirs, name);
        if found.is_none() && !self.musl {
            let list = self.libs.list.get_or_insert_with(|| Cache::read().ok_or(()));
            self.unsure |= list.is_err();
            let mut listed = list.as_ref().map(|l| l.find(name)).unwrap_or_default();
            listed.sort_by_key(|l| l.1);
            found = listed.into_iter().find_map(|l| self.file(l.0));
        }
        if found.is_none() {
            dirs.extend(self.last.iter().cloned());
            found = self.among(&self.last.clone(), name);
        }
        if found.is_none() && !self.musl {
            let varied: Vec<_> = dirs.iter().flat_map(|d| VARIANTS.map(|v| format!("{d}/{v}"))).collect();
            found = self.among(&varied, name);
        }
        found
    }

    /// Whether for one of the libraries looked for there is another, for some processors only: it may lack nothing, or have what lacks.
    pub fn varies(&mut self) -> bool {
        if self.musl {
            return false;
        }
        let there = |p: String| !fs::metadata(p).is_err_and(|e| cmds::nowhere(&e));
        for (name, by) in crate::sys::mem::take(&mut self.found) {
            if name.contains('/') {
                continue;
            }
            let dirs = self.before(by);
            let count = VARIANTS.len() * (dirs.len() + self.last.len());
            let Some(tries) = self.tries.checked_sub(count) else { return true };
            self.tries = tries;
            if self.libs.list.iter().flatten().any(|l| l.find(&name).iter().any(|l| l.1))
                || dirs.iter().chain(&self.last).any(|d| VARIANTS.iter().any(|v| there(format!("{d}/{v}/{name}"))))
            {
                return true;
            }
        }
        false
    }

    /// Where a library is looked for before the list of the system, for the one that is `by` in the list of those loaded.
    fn before(&mut self, by: usize) -> Vec<String> {
        let mut dirs = if self.musl { self.asked.clone() } else { Vec::new() };
        // Those of all who led to it, unless it has some for itself alone, which are looked at later.
        let handed_on = |w: &Self, l: usize| w.musl || w.libs.files[w.loaded[l].0].needs.handed_on;
        let alone = !handed_on(self, by);
        let mut next = (!alone).then_some(by);
        while let Some(l) = next {
            if handed_on(self, l) {
                dirs.extend(self.dirs(l));
            }
            next = (l > 0).then(|| self.loaded[l].1);
        }
        if !self.musl {
            dirs.extend(self.asked.iter().cloned());
        }
        if alone {
            dirs.extend(self.dirs(by));
        }
        dirs
    }

    fn among(&mut self, dirs: &[String], name: &str) -> Option<usize> {
        dirs.iter().find_map(|d| self.file(format!("{d}/{name}")))
    }

    /// Where the one that is `by` in the list of those loaded has its libraries looked for.
    fn dirs(&mut self, by: usize) -> Vec<String> {
        let Some(dirs) = self.libs.files[self.loaded[by].0].needs.dirs.clone() else { return Vec::new() };
        let dirs = match self.dirs.get(&by) {
            Some(d) => d.clone(),
            None => dirs.split(':').take(self.tries).filter_map(|d| self.expand(d, by)).collect(),
        };
        // Each is a file to look for.
        self.unsure |= self.tries < dirs.len();
        self.tries = self.tries.saturating_sub(dirs.len());
        self.dirs.insert(by, dirs.clone());
        dirs
    }

    /// The path `p` that is written in the one that is `by` in the list. `$ORIGIN` is its directory: that of the file itself for the
    /// program, and as it was found for a library. What else there may be depends on the machine, or on where it is started from.
    fn expand(&mut self, p: &str, by: usize) -> Option<String> {
        let rest = ["$ORIGIN", "${ORIGIN}"].iter().find_map(|o| p.strip_prefix(o));
        let rest = rest.filter(|r| r.is_empty() || r.starts_with('/'));
        let p = match rest {
            Some(rest) => {
                let at = &self.libs.files[self.loaded[by].0].path;
                let real = if by == 0 { fs::canonicalize(at).ok() } else { None };
                let at = real.as_ref().and_then(|r| r.to_str()).unwrap_or(at);
                at.rsplit_once('/').map(|(dir, _)| format!("{dir}{rest}"))
            }
            None => Some(p.to_owned()),
        };
        let p = p.filter(|p| p.starts_with('/') && !p.contains('$'));
        self.unsure |= p.is_none();
        p
    }
}
