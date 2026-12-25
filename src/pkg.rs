//! Which package owns a program, and its version, read straight from the package manager's own database: pacman's
//! `var/lib/pacman/local` and dpkg's `var/lib/dpkg`. `pacman -Qo` costs 15 ms per file; reading every package's file
//! list costs tens of ms, so the owners of programs (files in a `bin` or `sbin` directory, in a `PATH` directory, or
//! in the directory of an app's binary once one was asked for, such as `/usr/lib/firefox`) are cached in
//! `$XDG_CACHE_HOME/lsinstalled/pkgs` until a package is installed, removed or upgraded: both databases add or remove an
//! entry in a directory then, which moves its mtime.

use std::{
    collections::{HashMap, HashSet},
    fmt::Write as _,
    fs,
    path::Path,
};

const MAGIC: &str = "lsinstalled-pkgs 3";
/// In place of a program's path, for a package without programs.
const BARE: &str = "P";
const SEP: char = '\x1f';
const PACMAN: &str = "var/lib/pacman/local";
const DPKG_INFO: &str = "var/lib/dpkg/info";
const DPKG_STATUS: &str = "var/lib/dpkg/status";

/// Program path, its directory resolved (`/bin/ls` and `/usr/bin/ls` are one file on a merged `/usr`) ->
/// (package, version).
type Owners = HashMap<String, (String, String)>;
/// (package, version) of the installed packages that own no program.
type Bare = Vec<(String, String)>;

/// The package and version that own each of `paths` (programs as `cmds` found them), in order. The cache is read in
/// one pass that keeps only these paths; it is rebuilt when a package changed since it was written.
pub fn owners(paths: &[&str]) -> Vec<Option<(String, String)>> {
    let text = crate::cache::path("lsinstalled/pkgs").and_then(|p| fs::read_to_string(p).ok()).unwrap_or_default();
    let (found, new) = owners_at(Path::new("/"), paths, &crate::cmds::path_dirs(), &text);
    if let Some(t) = new {
        crate::cache::save("lsinstalled/pkgs", t.as_bytes());
    }
    found
}

/// `owners` under `root`, with `PATH` directories `path` and the cache's `text`; also the new cache text when it had
/// to be rebuilt.
fn owners_at(
    root: &Path,
    paths: &[&str],
    path: &[String],
    text: &str,
) -> (Vec<Option<(String, String)>>, Option<String>) {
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
    // paths asked for (`/usr/lib/firefox`).
    let parents =
        paths.iter().filter_map(|p| Some(format!("/{}", Path::new(p).parent()?.strip_prefix(root).ok()?.to_str()?)));
    let extra = others(path.iter().cloned().chain(parents));
    let cached = cached_dirs(text);
    let st = stamps(root);
    let covered = extra.iter().all(|e| cached.contains(&e.as_str()));
    if let Some(t) = covered.then(|| lookup(text, &st, &want)).flatten() {
        return (keys.iter().map(|k| t.get(k.as_deref()?).cloned()).collect(), None);
    }
    let (table, new) = rebuild(root, extra, &cached, &st);
    (keys.iter().map(|k| table.get(k.as_deref()?).cloned()).collect(), new)
}

/// An installed package.
#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    pub name: String,
    pub version: String,
    /// Its programs, as indexed (directories resolved), sorted; empty for a library, a font or a metapackage.
    pub programs: Vec<String>,
}

/// The installed package of each name, case aside, in order: how `ripgrep` finds `rg`, and how `zlib`, which has no
/// program, is known to be there.
pub fn named(names: &[&str]) -> Vec<Option<Package>> {
    if names.is_empty() {
        return Vec::new();
    }
    let text = crate::cache::path("lsinstalled/pkgs").and_then(|p| fs::read_to_string(p).ok()).unwrap_or_default();
    let (found, new) = named_at(Path::new("/"), names, &crate::cmds::path_dirs(), &text);
    if let Some(t) = new {
        crate::cache::save("lsinstalled/pkgs", t.as_bytes());
    }
    found
}

fn named_at(root: &Path, names: &[&str], path: &[String], text: &str) -> (Vec<Option<Package>>, Option<String>) {
    let st = stamps(root);
    let mut new = None;
    let whole = text.lines().take(2).eq([MAGIC, st.as_str()]) && text.ends_with("\nE\n");
    let text = if whole {
        text
    } else {
        new = rebuild(root, others(path.iter().cloned()), &cached_dirs(text), &st).1;
        new.as_deref().unwrap_or_default()
    };
    let mut found: Vec<Option<Package>> = vec![None; names.len()];
    for l in text.lines().skip(3) {
        let mut f = l.split(SEP);
        let (Some(p), Some(n), Some(v)) = (f.next(), f.next(), f.next()) else { continue };
        for i in (0..names.len()).filter(|&i| names[i].eq_ignore_ascii_case(n)) {
            let new = || Package { name: n.into(), version: v.into(), programs: Vec::new() };
            let e = found[i].get_or_insert_with(new);
            if p != BARE {
                e.programs.push(p.into());
            }
        }
    }
    found.iter_mut().flatten().for_each(|p| p.programs.sort());
    (found, new)
}

/// The directories among `dirs` not named `bin` or `sbin`, which `scan` must be told about.
fn others(dirs: impl Iterator<Item = String>) -> Vec<String> {
    let named = |d: &str| d.ends_with("/bin") || d.ends_with("/sbin");
    dirs.filter(|d| !named(d) && !d.contains([':', '\n', '\r'])).collect()
}

fn cached_dirs(text: &str) -> Vec<&str> {
    match text.lines().take(3).collect::<Vec<_>>()[..] {
        [MAGIC, _, d] => d.split(':').filter(|d| !d.is_empty()).collect(),
        _ => Vec::new(),
    }
}

/// Scans for `extra` and the `cached` directories, and renders the new cache unless nothing is installed. The cached
/// directories are kept: asking for one app's directory never drops another's, so the list only grows, to the few
/// directories apps keep their binaries in.
fn rebuild(root: &Path, mut extra: Vec<String>, cached: &[&str], st: &str) -> (Owners, Option<String>) {
    extra.extend(cached.iter().map(|d| (*d).to_owned()));
    extra.sort();
    extra.dedup();
    let (table, bare) = scan(root, &extra);
    let new = (!table.is_empty() || !bare.is_empty()).then(|| render(st, &extra, &table, &bare));
    (table, new)
}

fn stamps(root: &Path) -> String {
    [PACMAN, DPKG_INFO, DPKG_STATUS].map(|p| crate::cache::stamp(&root.join(p))).join(&SEP.to_string())
}

/// `dir` resolved through symlinks, relative to `root`, between slashes: `/usr/bin/`.
fn dir_key(root: &Path, dir: &Path) -> Option<String> {
    let d = fs::canonicalize(dir).ok()?;
    let rel = d.strip_prefix(fs::canonicalize(root).ok()?).ok()?.display().to_string();
    Some(if rel.is_empty() { "/".into() } else { format!("/{rel}/") })
}

/// The entries of the cache `text` for the paths in `want`, or `None` when it is not a whole cache for stamp `st`.
fn lookup(text: &str, st: &str, want: &HashSet<&str>) -> Option<Owners> {
    let mut lines = text.lines();
    if lines.next()? != MAGIC || lines.next()? != st {
        return None;
    }
    lines.next()?; // the directories, checked by the caller
    let mut o = Owners::new();
    for l in lines {
        if l == "E" {
            return Some(o);
        }
        let (p, rest) = l.split_once(SEP)?;
        if want.contains(p) {
            let (n, v) = rest.split_once(SEP)?;
            o.insert(p.into(), (n.into(), v.into()));
        }
    }
    None
}

fn render(st: &str, extra: &[String], o: &Owners, bare: &Bare) -> String {
    let mut t = format!("{MAGIC}\n{st}\n{}\n", extra.join(":"));
    let bare = bare.iter().map(|(n, v)| (BARE, n, v));
    for (p, n, v) in o.iter().map(|(p, (n, v))| (&p[..], n, v)).chain(bare) {
        if ![p, n, v].iter().any(|s| s.contains([SEP, '\n', '\r'])) {
            let _ = writeln!(t, "{p}{SEP}{n}{SEP}{v}");
        }
    }
    t + "E\n"
}

/// Reads both databases under `root`; a machine has one, or none (then nothing is owned). Programs are the files in a
/// `bin` or `sbin` directory, or in one of `extra` (directories named otherwise, such as `/usr/bin/core_perl`).
fn scan(root: &Path, extra: &[String]) -> (Owners, Bare) {
    let mut o = Owners::new();
    let mut all = Bare::new();
    // Each directory that holds programs resolved once; `None` for one that does not exist. Lines are tested as text
    // first: 380 000 of them on a desktop, a few thousand programs.
    let mut dirs: HashMap<String, Option<String>> = HashMap::new();
    let mut add = |files: &[&str], pkg: &str, ver: &str| {
        for f in files {
            let Some((parent, name)) = f.trim_start_matches('/').rsplit_once('/') else { continue };
            let named = matches!(parent.rsplit('/').next(), Some("bin" | "sbin"));
            if name.is_empty() || !named && !extra.iter().any(|e| e.trim_start_matches('/') == parent) {
                continue;
            }
            if !dirs.contains_key(parent) {
                dirs.insert(parent.into(), dir_key(root, &root.join(parent)));
            }
            if let Some(d) = &dirs[parent] {
                o.insert(format!("{d}{name}"), (pkg.into(), ver.into()));
            }
        }
    };
    // pacman: one directory per package, named `name-version-release`, with a `files` list after `%FILES%`.
    for e in fs::read_dir(root.join(PACMAN)).into_iter().flatten().flatten() {
        let d = e.file_name().to_string_lossy().into_owned();
        let mut p = d.rsplitn(3, '-');
        let (Some(rel), Some(ver), Some(name)) = (p.next(), p.next(), p.next()) else { continue };
        let Ok(t) = fs::read_to_string(e.path().join("files")) else { continue };
        let files: Vec<&str> =
            t.lines().skip_while(|l| *l != "%FILES%").skip(1).take_while(|l| !l.is_empty()).collect();
        let ver = format!("{ver}-{rel}");
        add(&files, name, &ver);
        all.push((name.into(), ver));
    }
    // dpkg: versions in `status`, one stanza per package; files in `info/<package>[:arch].list`.
    let status = fs::read_to_string(root.join(DPKG_STATUS)).unwrap_or_default();
    let mut vers = HashMap::new();
    for stanza in status.split("\n\n") {
        let field = |k: &str| stanza.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(": "));
        if let (Some(n), Some(v), Some(s)) = (field("Package"), field("Version"), field("Status"))
            && s.ends_with(" installed")
        {
            vers.insert(n, v);
        }
    }
    for e in fs::read_dir(root.join(DPKG_INFO)).into_iter().flatten().flatten() {
        let f = e.file_name().to_string_lossy().into_owned();
        let Some(pkg) = f.strip_suffix(".list").map(|s| s.split(':').next().unwrap_or(s)) else { continue };
        let (Some(ver), Ok(t)) = (vers.get(pkg), fs::read_to_string(e.path())) else { continue };
        add(&t.lines().collect::<Vec<_>>(), pkg, ver);
        all.push((pkg.into(), (*ver).into()));
    }
    let with: HashSet<&str> = o.values().map(|(n, _)| &n[..]).collect();
    all.retain(|(n, _)| !with.contains(&n[..]));
    (o, all)
}

#[cfg(test)]
mod tests;
