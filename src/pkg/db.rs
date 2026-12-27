//! The package managers' own databases, read as files: pacman (`var/lib/pacman/local`), dpkg (`var/lib/dpkg`), apk
//! (`lib/apk/db/installed`) and rpm (`rpm.rs`). As bytes: one odd one in one package must not hide all the others.

use super::rpm;
use crate::cmds::told;
use crate::sys::prelude::*;
use crate::sys::{
    collections::{BTreeMap, HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
};

pub const PACMAN: &str = "var/lib/pacman/local";
pub const PACMAN_LOCK: &str = "var/lib/pacman/db.lck";
pub const DPKG_INFO: &str = "var/lib/dpkg/info";
pub const DPKG_STATUS: &str = "var/lib/dpkg/status";
pub const DPKG_UPDATES: &str = "var/lib/dpkg/updates";
pub const DPKG_DIVERSIONS: &str = "var/lib/dpkg/diversions";
/// apk 3 moves its database under `usr`.
pub const APK: [&str; 2] = ["lib/apk/db/installed", "usr/lib/apk/db/installed"];
/// Program path, its directory resolved (`/bin/ls` and `/usr/bin/ls` are one file on a merged `/usr`) ->
/// (package, version).
pub type Owners = HashMap<String, (String, String)>;

/// What the databases say.
pub struct Db {
    pub owners: Owners,
    /// (package, version) of the installed packages that own no program: a version all of
    /// whose programs belong to another one of the package too.
    pub bare: Vec<(String, String)>,
    /// Whether every database there could be read to its end: else a package missing here may be installed.
    pub whole: bool,
    /// Whether a package manager was at work: this is good for one answer, not for a cache.
    pub busy: bool,
}

const FILES: [&str; 7] = [PACMAN, DPKG_INFO, DPKG_STATUS, DPKG_UPDATES, DPKG_DIVERSIONS, APK[0], APK[1]];

/// The state of every file and directory `scan` depends on.
pub fn stamps(root: &Path) -> Vec<String> {
    let mut st = FILES.map(|p| crate::cache::stamp(&root.join(p))).to_vec();
    // With its log, which a change reaches first.
    for p in rpm::PLACES {
        let main = crate::cache::stamp(&root.join(p));
        let log = if main == "-" { "-".into() } else { crate::cache::stamp(&root.join(format!("{p}-wal"))) };
        st.extend([main, log]);
    }
    st
}

/// Whether one of them could not be looked for: closed to this user, or on a disk that fails.
pub fn closed(root: &Path) -> bool {
    let mut all = FILES.iter().chain(&rpm::PLACES);
    all.any(|p| fs::metadata(root.join(p)).is_err_and(|e| !crate::cmds::nowhere(&e)))
}

/// `dir` resolved through symlinks, relative to `root`, between slashes: `/usr/bin/`.
pub fn dir_key(root: &Path, dir: &Path) -> Option<String> {
    let d = told(fs::canonicalize(dir))?;
    let rel = d.strip_prefix(told(fs::canonicalize(root))?).ok()?.display().to_string();
    Some(if rel.is_empty() { "/".into() } else { format!("/{rel}/") })
}

pub fn read(p: &Path) -> io::Result<String> {
    // Without a copy when it is UTF-8, as nearly every one is: 20 MB of file lists on a desktop.
    Ok(String::from_utf8(fs::read(p)?).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
}

pub fn file_name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// The paths in directory `d`; `whole` turns false when it is there and cannot be read to its end.
pub fn list(d: &Path, whole: &mut bool) -> Vec<PathBuf> {
    match fs::read_dir(d) {
        // One that ends in an error has entries that nobody saw.
        Ok(d) => d.filter_map(|e| e.map_err(|_| *whole = false).ok()).map(|e| e.path()).collect(),
        Err(e) => {
            *whole &= e.kind() == io::ErrorKind::NotFound;
            Vec::new()
        }
    }
}

/// The package and version of `name-version-release`, a directory of pacman's.
pub fn pacman_name(dir: &str) -> Option<(&str, String)> {
    let mut p = dir.rsplitn(3, '-');
    let (rel, ver) = (p.next()?, p.next()?);
    Some((p.next()?, format!("{ver}-{rel}")))
}

/// Files dpkg moved aside, three lines each: from, to, and the package whose own file stays at `from`.
pub fn diversions(t: &str) -> HashMap<&str, (&str, &str)> {
    t.lines().collect::<Vec<_>>().as_chunks().0.iter().map(|&[from, to, by]| (from, (to, by))).collect()
}

struct Scan<'a> {
    root: &'a Path,
    /// Few: comparing them all costs less than hashing each path.
    extra: Vec<&'a str>,
    /// Each directory that holds programs resolved once; `None` for one that does not exist.
    dirs: HashMap<String, Option<String>>,
    owners: Owners,
    all: Vec<(String, String)>,
    whole: bool,
    busy: bool,
}

impl Scan<'_> {
    /// Whether the files of `dir` (no slash around it) are indexed: programs, and the `.desktop` files that tell which
    /// package an app is. Tested as text first: 380 000 paths on a desktop, a few thousand programs.
    fn wanted(&self, dir: &str) -> bool {
        matches!(dir.rsplit('/').next(), Some("bin" | "sbin"))
            || dir == "usr/share/applications"
            || self.extra.iter().any(|e| *e == dir || e.strip_prefix("usr/") == Some(dir))
    }

    /// The text of `p`, empty when it does not exist. There and not readable (a sandbox) is not the same as empty.
    fn text(&mut self, p: &str) -> String {
        read(&self.root.join(p)).unwrap_or_else(|e| {
            self.whole &= e.kind() == io::ErrorKind::NotFound;
            String::new()
        })
    }

    /// The paths in directory `p`, by the same rule.
    fn list(&mut self, p: &str) -> Vec<PathBuf> {
        list(&self.root.join(p), &mut self.whole)
    }

    fn own(&mut self, dir: &str, name: &str, pkg: &str, ver: &str) {
        if name.is_empty() || !self.wanted(dir) {
            return;
        }
        if !self.dirs.contains_key(dir) {
            let key = dir_key(self.root, &self.root.join(dir));
            // There, and not found out: its programs would be nobody's.
            self.whole &=
                key.is_some() || fs::canonicalize(self.root.join(dir)).is_err_and(|e| crate::cmds::closed(&e));
            self.dirs.insert(dir.into(), key);
        }
        if let Some(d) = &self.dirs[dir] {
            self.owners.insert(format!("{d}{name}"), (pkg.into(), ver.into()));
        }
    }

    fn package<'f>(&mut self, name: &str, ver: &str, files: impl Iterator<Item = &'f str>) {
        for f in files {
            if let Some((dir, file)) = f.trim_start_matches('/').rsplit_once('/') {
                self.own(dir, file, name, ver);
            }
        }
        self.all.push((name.into(), ver.into()));
    }

    /// One directory per package, named `name-version-release`, with a `files` list after `%FILES%`.
    fn pacman(&mut self) {
        // Held while packages are added or removed: their directories come before their files.
        self.busy |= self.root.join(PACMAN_LOCK).exists();
        for e in self.list(PACMAN) {
            let d = file_name(&e);
            let Some((name, ver)) = pacman_name(&d) else { continue };
            let Ok(t) = read(&e.join("files")) else {
                self.whole = false;
                continue;
            };
            let files = t.lines().skip_while(|l| *l != "%FILES%").skip(1).take_while(|l| !l.is_empty());
            self.package(name, &ver, files);
        }
    }

    /// Versions in `status`, one stanza per package; files in `info/<package>[:arch].list`.
    fn dpkg(&mut self) {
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

    /// One stanza per package: `P:` name, `V:` version, then `F:` a directory and `R:` each file in it.
    fn apk(&mut self) {
        let Some(t) = APK.iter().map(|p| self.text(p)).find(|t| !t.is_empty()) else { return };
        let (mut name, mut ver, mut dir) = ("", "", "");
        for l in t.lines() {
            match l.split_at_checked(2) {
                Some(("P:", v)) => name = v,
                Some(("V:", v)) => {
                    ver = v;
                    self.all.push((name.into(), ver.into()));
                }
                Some(("F:", v)) => dir = v,
                Some(("R:", v)) => self.own(dir, v, name, ver),
                _ => {}
            }
        }
    }

    fn rpm(&mut self) {
        let Some(db) = rpm::open(self.root) else {
            self.whole &= !rpm::there(self.root);
            return;
        };
        self.busy |= db.at_work();
        let whole = rpm::packages(&db, |name, ver, files| {
            for (dir, file) in files {
                self.own(dir.trim_matches('/'), file, name, ver);
            }
            self.all.push((name.into(), ver.into()));
        });
        self.whole &= whole.is_some();
    }
}

fn field<'t>(stanza: &'t str, k: &str) -> Option<&'t str> {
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

/// Reads every database under `root`; a machine has one, or none (then nothing is owned). Programs are the files in a
/// `bin` or `sbin` directory, or in one of `extra` (directories named otherwise, such as `/usr/bin/core_perl`).
pub fn scan(root: &Path, extra: &[String]) -> Db {
    let extra = extra.iter().map(|e| e.trim_start_matches('/')).collect();
    let mut s =
        Scan { root, extra, dirs: HashMap::new(), owners: Owners::new(), all: Vec::new(), whole: true, busy: false };
    s.pacman();
    s.dpkg();
    s.apk();
    s.rpm();
    let with: HashSet<&(String, String)> = s.owners.values().collect();
    s.all.retain(|p| !with.contains(p));
    Db { owners: s.owners, bare: s.all, whole: s.whole, busy: s.busy }
}
