//! Which package owns a program, and its version, read straight from the package manager's own database (`pkg/db.rs`).
//! `pacman -Qo` costs 15 ms per file; reading every package's file list costs tens of ms, so the owners of programs
//! (files in a `bin` or `sbin` directory, in a `PATH` directory, or in the directory of an app's binary once one was
//! asked for, such as `/usr/lib/firefox`) are cached in `$XDG_CACHE_HOME/lsinstalled/pkgs` until a package is
//! installed, removed or upgraded: each database moves the stamp of a file or a directory then.

mod all;
pub mod bypath;
pub(crate) mod db;
mod index;
pub mod nix;
pub(crate) mod rpm;
mod sqlite;

use crate::sys::prelude::*;
use crate::sys::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
pub use all::{PART, all, blind, moved, unread};
use db::{Db, Owners, dir_key};
use index::{Index, Source};

/// The most directories indexed besides `bin` and `sbin`: each file asked about by path may bring one, and every entry
/// of every package is compared with them.
const DIRS: usize = 64;
const SEP: char = '\x1f';

/// Whether a database was met that could not be read whole.
static PARTIAL: AtomicBool = AtomicBool::new(false);

pub fn partial() -> bool {
    PARTIAL.load(Ordering::Relaxed)
}

/// (package, version)
pub type Owner = Option<(String, String)>;

/// The package and version that own each of `paths` (programs as `cmds` found them), in order. The cache is
/// searched where it lies (`pkg/index.rs`); it is rebuilt when a package changed since it was written.
pub fn owners(paths: &[&str]) -> Vec<Owner> {
    if paths.iter().all(|p| p.is_empty()) {
        return vec![None; paths.len()];
    }
    cached(|index, now| owners_or_targets(Path::new("/"), paths, crate::cmds::path_dirs(), index, now))
}

/// The state of the package databases, taken before anything is read, and when.
struct Now {
    began: Duration,
    stamps: String,
}

impl Now {
    fn at(root: &Path) -> Self {
        Now { began: crate::cache::now(), stamps: stamps(root) }
    }
}

/// What `f` finds with the cache, and the cache saved when `f` made it again. When a package changed, one process makes
/// it and those that came meanwhile wait and use it.
fn cached<T>(f: impl Fn(Option<Index>, &Now) -> (T, Option<String>)) -> T {
    const FILE: &str = "lsinstalled/pkgs";
    let root = Path::new("/");
    let load = || crate::cache::open_own(FILE).and_then(|(f, len)| Index::open(Source::File(f, len)));
    let (mut now, mut index) = (Now::at(root), load());
    let current = index.as_ref().is_some_and(|i| i.stamps == now.stamps);
    let none = all::blank(&now.stamps);
    let turn = (!current && !none).then(|| crate::cache::turn(FILE));
    if turn.is_some() {
        (now, index) = (Now::at(root), load());
    }
    let (found, new) = f(index, &now);
    if let Some(t) = new {
        crate::cache::save(FILE, t.as_bytes());
    }
    found
}

/// `owners_at`, and for a link that no package owns (Debian's `/usr/bin/awk`, made by update-alternatives; Alpine's
/// `/bin/ls`, made by busybox) the owner of the file it ends at, which is what runs.
fn owners_or_targets(
    root: &Path,
    paths: &[&str],
    path: &[String],
    mut index: Option<Index>,
    now: &Now,
) -> (Vec<Owner>, Option<String>) {
    let (mut found, mut new) = owners_at(root, paths, path, index.as_mut(), now);
    for (o, p) in found.iter_mut().zip(paths).filter(|(o, p)| o.is_none() && !p.is_empty()) {
        *o = bypath::owner(p);
    }
    let target = |p: &str| {
        let t = fs::symlink_metadata(p).ok()?.is_symlink().then(|| fs::canonicalize(p).ok())??;
        packaged(&format!("/{}", t.strip_prefix(root).ok()?.to_str()?)).then(|| t.to_str().map(str::to_owned))?
    };
    let links: Vec<(usize, String)> = (0..paths.len())
        .filter(|&i| found[i].is_none() && !paths[i].is_empty())
        .filter_map(|i| Some((i, target(paths[i])?)))
        .collect();
    if !links.is_empty() {
        let targets: Vec<&str> = links.iter().map(|l| &l.1[..]).collect();
        let made = new.as_deref().and_then(|t| Index::open(Source::Text(t)));
        let (more, newer) = match made {
            // Made just now, it holds for later stamps than those of `now`.
            Some(mut i) => {
                let then = Now { began: now.began, stamps: i.stamps.clone() };
                owners_at(root, &targets, path, Some(&mut i), &then)
            }
            None => owners_at(root, &targets, path, index.as_mut(), now),
        };
        links.iter().zip(more).for_each(|(l, o)| found[l.0] = o);
        new = newer.or(new);
    }
    (found, new)
}

/// `owners` under `root`, with `PATH` directories `path` and the cache; also the new cache text when it had to be
/// rebuilt.
fn owners_at(
    root: &Path,
    paths: &[&str],
    path: &[String],
    mut index: Option<&mut Index>,
    now: &Now,
) -> (Vec<Owner>, Option<String>) {
    let mut dirs: HashMap<&Path, Option<String>> = HashMap::new();
    let keys: Vec<Option<String>> = paths
        .iter()
        .map(|p| {
            let p = Path::new(p);
            let d = dirs.entry(p.parent()?).or_insert_with_key(|d| dir_key(root, d)).as_ref()?;
            Some(format!("{d}{}", p.file_name()?.to_string_lossy()))
        })
        .collect();
    let want: HashSet<&str> = keys.iter().flatten().map(String::as_str).collect();
    if want.is_empty() {
        return (vec![None; paths.len()], None);
    }
    // Directories to index besides those named `bin` or `sbin`: `PATH`'s (`/usr/bin/core_perl`) and those of the
    // paths asked for (`/usr/lib/firefox`), resolved, however the caller spelled them (`/usr/lib64/systemd`).
    let parents = keys.iter().flatten().filter_map(|k| Some(k.rsplit_once('/')?.0.to_owned()));
    let extra = others(path.iter().cloned().chain(parents));
    if let Some(t) = index.as_mut().filter(|i| usable(i, &extra, now)).and_then(|i| i.owners(&want)) {
        return (keys.iter().map(|k| t.get(k.as_deref()?).cloned()).collect(), None);
    }
    let (db, new, keep) = rebuild(root, extra, index.map_or(&[], |i| &i.dirs), now);
    (keys.iter().map(|k| db.owners.get(k.as_deref()?).cloned()).collect(), keep.then_some(new))
}

/// Whether the cache holds for `now` and has the directories `extra`.
fn usable(i: &Index, extra: &[String], now: &Now) -> bool {
    i.stamps == now.stamps && extra.iter().all(|e| i.dirs.contains(e))
}

/// An installed package.
#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    pub name: String,
    pub version: String,
    /// Its other installed versions, in no order: rpm keeps a few kernels side by side.
    pub others: Vec<String>,
    /// Its programs, as indexed (directories resolved), sorted; empty for a library, a font or a metapackage.
    pub programs: Vec<String>,
}

/// The installed package of each name, case aside, in order: how `ripgrep` finds `rg`, and how `zlib`, which has no
/// program, is known to be there. And whether the databases were read whole: if not, one not found may be installed.
pub fn named(names: &[&str]) -> (Vec<Option<Package>>, bool) {
    if names.is_empty() {
        return (Vec::new(), true);
    }
    cached(|index, now| named_at(Path::new("/"), names, crate::cmds::path_dirs(), index, now))
}

type Named = (Vec<Option<Package>>, bool);

fn named_at(
    root: &Path,
    names: &[&str],
    path: &[String],
    mut index: Option<Index>,
    now: &Now,
) -> (Named, Option<String>) {
    let extra = others(path.iter().cloned());
    let program = programs(root, &extra);
    let find = |i: &mut Index| names.iter().map(|n| Some(merge(i.named(n)?, &program))).collect::<Option<Vec<_>>>();
    if let Some(found) = index.as_mut().filter(|i| usable(i, &extra, now)).and_then(find) {
        return ((found, true), None);
    }
    let (db, new, keep) = rebuild(root, extra, index.as_ref().map_or(&[], |i| &i.dirs), now);
    let found = Index::open(Source::Text(&new)).and_then(|mut i| find(&mut i));
    // A search that failed found nothing out: it must not say that they are not there.
    let whole = db.whole && found.is_some();
    ((found.unwrap_or_else(|| vec![None; names.len()]), whole), keep.then_some(new))
}

/// Whether an indexed file is a program: in a `bin`, or in one of `extra`, those of `PATH`. The cache also has directories
/// indexed for one file asked for (`/usr/lib`).
fn programs(root: &Path, extra: &[String]) -> impl Fn(&String) -> bool + use<> {
    let on_path: Vec<String> =
        extra.iter().filter_map(|d| dir_key(root, &root.join(d.trim_start_matches('/')))).collect();
    move |p| {
        let d = &p[..=p.rfind('/').unwrap_or(0)];
        d.ends_with("/bin/") || d.ends_with("/sbin/") || on_path.iter().any(|o| o == d)
    }
}

/// One answer from all that is installed under one name: the first version, and the others beside it.
fn merge(found: Vec<(String, String, Vec<String>)>, program: impl Fn(&String) -> bool) -> Option<Package> {
    let mut all: Option<Package> = None;
    for (name, version, programs) in found {
        let new = || Package { name, version: version.clone(), others: Vec::new(), programs: Vec::new() };
        let p = all.get_or_insert_with(new);
        if version != p.version && !p.others.contains(&version) {
            p.others.push(version);
        }
        p.programs.extend(programs.into_iter().filter(|f| program(f)));
    }
    if let Some(p) = &mut all {
        p.programs.sort();
    }
    all
}

/// Whether a package can put a file at `p`. The rest (a home, `/tmp`, `/usr/local`, a project's `node_modules/.bin`) is
/// owned by none, or by one that its path names (`bypath`).
fn packaged(p: &str) -> bool {
    const NONE: [&str; 5] = ["/usr/local/", "/var/home/", "/var/tmp/", "/var/lib/flatpak/", "/var/lib/snapd/"];
    const SOME: [&str; 9] = ["/usr/", "/bin/", "/sbin/", "/lib", "/opt/", "/etc/", "/boot/", "/srv/", "/var/"];
    let under = |dirs: &[&str]| dirs.iter().any(|d| p.starts_with(d));
    !under(&NONE) && under(&SOME)
}

/// Whether a package can have `p`, or what it leads to.
pub fn could_have(p: &str) -> bool {
    packaged(p) || fs::canonicalize(p).is_ok_and(|p| p.to_str().is_some_and(packaged))
}

/// The directories among `dirs` that `scan` must be told about: not named `bin` or `sbin`, and where a package can put
/// a file. Indexing any other would rebuild the cache for each new one, and an agent may bring one per session.
fn others(dirs: impl Iterator<Item = String>) -> Vec<String> {
    let named = |d: &str| d.ends_with("/bin") || d.ends_with("/sbin");
    // `/usr/bin/` is `/usr/bin`.
    let dirs = dirs.map(|d| d.trim_end_matches('/').to_owned());
    dirs.filter(|d| !named(d) && packaged(&format!("{d}/")) && !d.contains([':', '\n', '\r'])).collect()
}

/// Scans for `extra` and the `cached` directories, and renders the new cache; the last value says whether to keep it.
/// The cached directories stay while they exist: asking for one app's directory does not drop another's, until there are
/// `DIRS`; then it starts over with those asked for. A call that asks for more than that is answered and not kept.
fn rebuild(root: &Path, mut extra: Vec<String>, cached: &[String], now: &Now) -> (Db, String, bool) {
    let there = |d: &&String| root.join(d.trim_start_matches('/')).is_dir();
    let mut all: Vec<String> = cached.iter().filter(there).cloned().chain(extra.clone()).collect();
    for v in [&mut extra, &mut all] {
        v.sort();
        v.dedup();
    }
    let extra = if all.len() > DIRS { extra } else { all };
    let (mut db, st, steady) = steady(&now.stamps, || stamps(root), || db::scan(root, &extra));
    db.whole &= steady;
    PARTIAL.fetch_or(!db.whole, Ordering::Relaxed);
    let text = index::render(&st, &extra, &db);
    let empty = db.owners.is_empty() && db.bare.is_empty();
    let recent = st.split(SEP).any(|s| crate::cache::fresh(s, now.began));
    let keep = db.whole && !(db.busy || empty || recent || extra.len() > DIRS);
    (db, text, keep)
}

/// What `scan` says and the stamps it holds for, `st` being those from before it; and whether nothing changed meanwhile.
/// Else it is read again, twice at most: a database read while it is written mixes two states of it, and a package in
/// both can be missing from the mix.
fn steady<T>(st: &str, stamps: impl Fn() -> String, scan: impl Fn() -> T) -> (T, String, bool) {
    let mut st = st.to_owned();
    for _ in 0..2 {
        let (found, now) = (scan(), stamps());
        if now == st {
            return (found, st, true);
        }
        st = now;
    }
    let found = scan();
    let same = stamps() == st;
    (found, st, same)
}

fn stamps(root: &Path) -> String {
    db::stamps(root).join(&SEP.to_string())
}

#[cfg(test)]
mod tests;
