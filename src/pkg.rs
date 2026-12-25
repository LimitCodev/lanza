//! Which package owns a program, and its version, read straight from the package manager's own database (`pkg/db.rs`).
//! `pacman -Qo` costs 15 ms per file; reading every package's file list costs tens of ms, so the owners of programs
//! (files in a `bin` or `sbin` directory, in a `PATH` directory, or in the directory of an app's binary once one was
//! asked for, such as `/usr/lib/firefox`) are cached in `$XDG_CACHE_HOME/lsinstalled/pkgs` until a package is
//! installed, removed or upgraded: each database moves the stamp of a file or a directory then.

pub mod bypath;
mod db;
mod rpm;
mod sqlite;

pub use db::unread;
use db::{Db, Owners, dir_key};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    time::Duration,
};

const MAGIC: &str = "lsinstalled-pkgs 5";
/// The most directories indexed besides `bin` and `sbin`: each file asked about by path may bring one, and every entry
/// of every package is compared with them.
const DIRS: usize = 64;
/// In place of a program's path, for a package without programs.
const BARE: &str = "P";
const SEP: char = '\x1f';

/// (package, version)
pub type Owner = Option<(String, String)>;

/// The package and version that own each of `paths` (programs as `cmds` found them), in order. The cache is read in
/// one pass that keeps only these paths; it is rebuilt when a package changed since it was written.
pub fn owners(paths: &[&str]) -> Vec<Owner> {
    if paths.iter().all(|p| p.is_empty()) {
        return vec![None; paths.len()];
    }
    cached(|text| owners_or_targets(Path::new("/"), paths, &crate::cmds::path_dirs(), text))
}

/// What `f` finds with the cache's text, and the cache saved when `f` made it again. When a package changed, one process
/// makes it and those that came meanwhile wait and use it.
fn cached<T>(f: impl Fn(&str) -> (T, Option<String>)) -> T {
    const FILE: &str = "lsinstalled/pkgs";
    let load = || crate::cache::load(FILE).unwrap_or_default();
    let (mut text, st) = (load(), db::stamps(Path::new("/")));
    let current = text.lines().take(2).eq([MAGIC, &st.join(&SEP.to_string())]);
    let turn = (!current && st.iter().any(|s| s != "-")).then(|| crate::cache::turn(FILE));
    if turn.is_some() {
        text = load();
    }
    let (found, new) = f(&text);
    if let Some(t) = new {
        crate::cache::save(FILE, t.as_bytes());
    }
    found
}

/// `owners_at`, and for a link that no package owns (Debian's `/usr/bin/awk`, made by update-alternatives; Alpine's
/// `/bin/ls`, made by busybox) the owner of the file it ends at, which is what runs.
fn owners_or_targets(root: &Path, paths: &[&str], path: &[String], text: &str) -> (Vec<Owner>, Option<String>) {
    let (mut found, mut new) = owners_at(root, paths, path, text);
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
        let (more, newer) = owners_at(root, &targets, path, new.as_deref().unwrap_or(text));
        links.iter().zip(more).for_each(|(l, o)| found[l.0] = o);
        new = newer.or(new);
    }
    (found, new)
}

/// `owners` under `root`, with `PATH` directories `path` and the cache's `text`; also the new cache text when it had
/// to be rebuilt.
fn owners_at(root: &Path, paths: &[&str], path: &[String], text: &str) -> (Vec<Owner>, Option<String>) {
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
    let cached = cached_dirs(text);
    let (began, st) = (crate::cache::now(), stamps(root));
    let covered = extra.iter().all(|e| cached.contains(&e.as_str()));
    if let Some(t) = covered.then(|| lookup(text, &st, &want)).flatten() {
        return (keys.iter().map(|k| t.get(k.as_deref()?).cloned()).collect(), None);
    }
    let (db, new, keep) = rebuild(root, extra, &cached, &st, began);
    (keys.iter().map(|k| db.owners.get(k.as_deref()?).cloned()).collect(), keep.then_some(new))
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
    cached(|text| named_at(Path::new("/"), names, &crate::cmds::path_dirs(), text))
}

type Named = (Vec<Option<Package>>, bool);

fn named_at(root: &Path, names: &[&str], path: &[String], text: &str) -> (Named, Option<String>) {
    let (began, st) = (crate::cache::now(), stamps(root));
    let (mut new, mut keep, mut all_read) = (String::new(), false, true);
    let (cached, extra) = (cached_dirs(text), others(path.iter().cloned()));
    let covered = extra.iter().all(|e| cached.contains(&e.as_str()));
    let whole = covered && text.lines().take(2).eq([MAGIC, st.as_str()]) && text.ends_with("\nE\n");
    // A program is in a `bin` or on `PATH`; the cache also has directories indexed for one file asked for (`/usr/lib`).
    let on_path: Vec<String> =
        extra.iter().filter_map(|d| dir_key(root, &root.join(d.trim_start_matches('/')))).collect();
    let program = |p: &str| {
        let d = &p[..=p.rfind('/').unwrap_or(0)];
        d.ends_with("/bin/") || d.ends_with("/sbin/") || on_path.iter().any(|o| o == d)
    };
    let text = if whole {
        text
    } else {
        let db;
        (db, new, keep) = rebuild(root, extra, &cached, &st, began);
        all_read = db.whole;
        &new
    };
    let mut found: Vec<Option<Package>> = vec![None; names.len()];
    for l in text.lines().skip(3) {
        let mut f = l.split(SEP);
        let (Some(p), Some(n), Some(v)) = (f.next(), f.next(), f.next()) else { continue };
        for i in (0..names.len()).filter(|&i| names[i].eq_ignore_ascii_case(n)) {
            let new = || Package { name: n.into(), version: v.into(), others: Vec::new(), programs: Vec::new() };
            let e = found[i].get_or_insert_with(new);
            if v != e.version && !e.others.iter().any(|o| o == v) {
                e.others.push(v.into());
            }
            if p != BARE && program(p) {
                e.programs.push(p.into());
            }
        }
    }
    found.iter_mut().flatten().for_each(|p| p.programs.sort());
    ((found, all_read), keep.then_some(new))
}

/// Whether a package can put a file at `p`. The rest (a home, `/tmp`, `/usr/local`, a project's `node_modules/.bin`) is
/// owned by none.
fn packaged(p: &str) -> bool {
    !p.starts_with("/usr/local/")
        && ["/usr/", "/bin/", "/sbin/", "/lib", "/opt/", "/etc/"].iter().any(|d| p.starts_with(d))
}

/// The directories among `dirs` that `scan` must be told about: not named `bin` or `sbin`, and where a package can put
/// a file. Indexing any other would rebuild the cache for each new one, and an agent may bring one per session.
fn others(dirs: impl Iterator<Item = String>) -> Vec<String> {
    let named = |d: &str| d.ends_with("/bin") || d.ends_with("/sbin");
    // `/usr/bin/` is `/usr/bin`.
    let dirs = dirs.map(|d| d.trim_end_matches('/').to_owned());
    dirs.filter(|d| !named(d) && packaged(d) && !d.contains([':', '\n', '\r'])).collect()
}

fn cached_dirs(text: &str) -> Vec<&str> {
    match text.lines().take(3).collect::<Vec<_>>()[..] {
        [MAGIC, _, d] => d.split(':').filter(|d| !d.is_empty()).collect(),
        _ => Vec::new(),
    }
}

/// Scans for `extra` and the `cached` directories, and renders the new cache; the last value says whether to keep it.
/// The cached directories stay while they exist: asking for one app's directory does not drop another's, until there are
/// `DIRS`; then it starts over with those asked for. A call that asks for more than that is answered and not kept.
fn rebuild(root: &Path, mut extra: Vec<String>, cached: &[&str], st: &str, began: Duration) -> (Db, String, bool) {
    let there = |d: &&&str| root.join(d.trim_start_matches('/')).is_dir();
    let mut all: Vec<String> = cached.iter().filter(there).map(|d| (*d).to_owned()).chain(extra.clone()).collect();
    for v in [&mut extra, &mut all] {
        v.sort();
        v.dedup();
    }
    let extra = if all.len() > DIRS { extra } else { all };
    let (mut db, st, steady) = steady(st, || stamps(root), || db::scan(root, &extra));
    db.whole &= steady;
    let text = render(&st, &extra, &db);
    let empty = db.owners.is_empty() && db.bare.is_empty();
    let recent = st.split(SEP).any(|s| crate::cache::fresh(s, began));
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

/// The entries of the cache `text` for the paths in `want`, or `None` when it is not a whole cache for stamp `st`.
fn lookup(text: &str, st: &str, want: &HashSet<&str>) -> Option<Owners> {
    if !text.lines().take(2).eq([MAGIC, st]) || !text.ends_with("\nE\n") {
        return None;
    }
    // After the line of directories, which the caller checked.
    let lines = text.strip_suffix("E\n")?.splitn(4, '\n').nth(3)?;
    // For a whole list, one pass beats that many searches.
    if want.len() > 200 {
        let entry = |l: &str| {
            let (p, rest) = l.split_once(SEP).filter(|l| want.contains(l.0))?;
            let (n, v) = rest.split_once(SEP)?;
            Some((p.to_owned(), (n.to_owned(), v.to_owned())))
        };
        return Some(lines.lines().filter_map(entry).collect());
    }
    let entry = |p: &&str| {
        let (n, v) = find(lines, &format!("{p}{SEP}"))?.split_once(SEP)?;
        Some(((*p).to_owned(), (n.to_owned(), v.to_owned())))
    };
    Some(want.iter().filter_map(entry).collect())
}

/// The rest of the line that starts with `key`, among `lines` in order: halving it 13 times instead of reading 4000.
fn find<'t>(mut lines: &'t str, key: &str) -> Option<&'t str> {
    while !lines.is_empty() {
        let mid = lines.as_bytes()[..lines.len() / 2].iter().rposition(|&c| c == b'\n').map_or(0, |i| i + 1);
        let end = mid + lines[mid..].find('\n')?;
        let line = &lines[mid..end];
        if let Some(rest) = line.strip_prefix(key) {
            return Some(rest);
        }
        lines = if line < key { &lines[end + 1..] } else { &lines[..mid] };
    }
    None
}

fn render(st: &str, extra: &[String], db: &Db) -> String {
    let mut lines = Vec::with_capacity(db.owners.len() + db.bare.len());
    let bare = db.bare.iter().map(|(n, v)| (BARE, n, v));
    for (p, n, v) in db.owners.iter().map(|(p, (n, v))| (&p[..], n, v)).chain(bare) {
        if ![p, n, v].iter().any(|s| s.contains([SEP, '\n', '\r'])) {
            lines.push(format!("{p}{SEP}{n}{SEP}{v}\n"));
        }
    }
    // In order, for `find`.
    lines.sort_unstable();
    format!("{MAGIC}\n{st}\n{}\n{}E\n", extra.join(":"), lines.concat())
}

#[cfg(test)]
mod tests;
