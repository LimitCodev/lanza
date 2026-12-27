//! dpkg's database: stanzas in one file and a list of files for each package or, in an image without a package manager, a
//! stanza and its digests in two files for each.

use super::{DPKG_DIVERSIONS, DPKG_EACH, DPKG_INFO, DPKG_STATUS, DPKG_UPDATES, Scan, file_name, read};
use crate::sys::collections::{BTreeMap, HashMap, HashSet};
use crate::sys::prelude::*;

impl Scan<'_> {
    /// Versions in `status`, one stanza per package; files in `info/<package>[:arch].list`.
    pub(super) fn dpkg(&mut self) {
        let mut vers = BTreeMap::new();
        stanzas(&self.text(DPKG_STATUS), &mut vers);
        // The journal of a dpkg at work, or killed: whole stanzas newer than `status`, in files named by number.
        let mut journal = self.list(DPKG_UPDATES);
        self.busy |= !journal.is_empty();
        journal.retain(|p| file_name(p).bytes().all(|b| b.is_ascii_digit()));
        journal.sort();
        for p in journal {
            match read(&p) {
                Ok(t) => stanzas(&t, &mut vers),
                Err(_) => self.whole = false,
            }
        }
        let moved = self.text(DPKG_DIVERSIONS);
        let moved = diversions(&moved);
        let (mut listed, mut lists) = (HashSet::new(), 0);
        for e in self.list(DPKG_INFO) {
            let f = file_name(&e);
            let Some(stem) = f.strip_suffix(".list") else { continue };
            lists += 1;
            let name = stem.split(':').next().unwrap_or(stem);
            let Some((key, ver)) = vers.get_key_value(stem).or_else(|| vers.get_key_value(name)) else { continue };
            let Ok(t) = read(&e) else {
                self.whole = false;
                continue;
            };
            let files = t.lines().map(|f| match moved.get(f) {
                Some((to, by)) if *by != name => to,
                _ => f,
            });
            self.package(name, ver, files);
            listed.insert(key.clone());
        }
        // One without the other, emptied or hidden: every program would be nobody's.
        self.whole &= vers.is_empty() == (lists == 0);
        // Installed, its file list missing: still installed.
        for (k, v) in vers.iter().filter(|(k, _)| !listed.contains(*k)) {
            self.all.push((k.split(':').next().unwrap_or(k).into(), v.clone()));
        }
    }

    /// The files of each package are those with a digest: links and configuration have none.
    pub(super) fn distroless(&mut self) {
        for e in self.list(DPKG_EACH) {
            let f = file_name(&e);
            if f.ends_with(".md5sums") {
                continue;
            }
            let (Ok(t), sums) = (read(&e), read(&e.with_file_name(format!("{f}.md5sums")))) else {
                self.whole = false;
                continue;
            };
            let Some((name, ver)) = field(&t, "Package").zip(field(&t, "Version")) else { continue };
            // Without them its programs would be nobody's.
            self.whole &= sums.is_ok();
            let sums = sums.unwrap_or_default();
            self.package(name, ver, sums.lines().filter_map(|l| Some(l.get(32..)?.trim_start_matches([' ', '*']))));
        }
    }
}

/// Files dpkg moved aside, three lines each: from, to, and the package whose own file stays at `from`.
pub fn diversions(t: &str) -> HashMap<&str, (&str, &str)> {
    t.lines().collect::<Vec<_>>().as_chunks().0.iter().map(|&[from, to, by]| (from, (to, by))).collect()
}

pub fn field<'t>(stanza: &'t str, k: &str) -> Option<&'t str> {
    stanza.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(": "))
}

/// The package of a dpkg stanza, or package:arch where several architectures can be installed together: how its `.list`
/// is named.
pub fn key(stanza: &str) -> Option<String> {
    let name = field(stanza, "Package")?;
    Some(match (field(stanza, "Multi-Arch"), field(stanza, "Architecture")) {
        (Some("same"), Some(a)) => format!("{name}:{a}"),
        _ => name.into(),
    })
}

/// Applies the dpkg stanzas of `t` to `vers`: `key` -> version. A package without files on disk leaves the map.
pub fn stanzas(t: &str, vers: &mut BTreeMap<String, String>) {
    for s in t.split("\n\n") {
        let Some(key) = key(s) else { continue };
        let state = field(s, "Status").and_then(|s| s.rsplit(' ').next());
        let there = matches!(
            state,
            Some(
                "installed"
                    | "triggers-pending"
                    | "triggers-awaited"
                    | "half-configured"
                    | "unpacked"
                    | "half-installed"
            )
        );
        match field(s, "Version").filter(|_| there) {
            Some(v) => vers.insert(key, v.into()),
            None => vers.remove(&key),
        };
    }
}
