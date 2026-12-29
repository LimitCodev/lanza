//! Packages of managers that give each one a directory of its own, so that a file's path names its package: Flatpak, Nix,
//! snap and Homebrew. Nothing here needs a list of files, so nothing is cached. Only where the manager keeps them: anyone can
//! make directories of that shape elsewhere, and a program there would pass for a package's.

use super::Owner;
use crate::cache::{base, try_bytes};
use crate::cmds::told;
use crate::sys::prelude::*;
use crate::sys::{
    fs,
    path::{Path, PathBuf},
};

/// The most read of a file that tells a version; the real ones hold a few KB.
const MAX: u64 = 1 << 20;
/// Where snaps are mounted; the second on distributions that keep `/` to themselves (Fedora, Arch).
const SNAP: [&str; 2] = ["/snap", "/var/lib/snapd/snap"];
const CELLAR: &str = "/home/linuxbrew/.linuxbrew/Cellar";

/// The installations of Flatpak: the system's and the user's.
fn flatpaks() -> Vec<PathBuf> {
    let user = base("XDG_DATA_HOME", ".local/share").map(|d| d.join("flatpak"));
    [PathBuf::from("/var/lib/flatpak")].into_iter().chain(user).collect()
}

/// The package of the file `p`, its version empty when the package gives none.
pub fn owner(p: &str) -> Owner {
    owner_in(p, flatpaks, &SNAP.map(PathBuf::from), Path::new(CELLAR))
}

fn owner_in(p: &str, flatpaks: impl Fn() -> Vec<PathBuf>, snaps: &[PathBuf], cellar: &Path) -> Owner {
    // Before following links: every program of every snap is a link to `snap` itself.
    if let Some(o) = snap_owner(p, snaps) {
        return Some(o);
    }
    let real = told(fs::canonicalize(p))?;
    store(real.to_str()?).or_else(|| flatpak(&real, flatpaks)).or_else(|| keg(&real, cellar))
}

/// Whether `dir`, resolved, is `known`, which may be reached through a link (`/home` is one on Fedora Silverblue).
fn is(dir: &Path, known: &Path) -> bool {
    told(fs::canonicalize(known)).is_some_and(|k| *k == *dir)
}

/// `/snap/bin/firefox`, `/snap/bin/lxd.lxc`, the link `/snap/bin/lxc` to that one, and `.desktop` files, named
/// `firefox_firefox.desktop`.
fn snap_owner(p: &str, snaps: &[PathBuf]) -> Owner {
    let (dir, file) = p.rsplit_once('/')?;
    if let Some(mount) = dir.strip_suffix("/bin").filter(|d| snaps.iter().any(|m| **m == *Path::new(d))) {
        let to = told(fs::read_link(p))?;
        let to = to.to_str()?.rsplit('/').next()?;
        let name = if to == "snap" { file } else { to }.split('.').next()?;
        return Some((name.into(), snap_version(Path::new(mount), name)?));
    }
    let name = file.split_once('_').filter(|_| dir == "/var/lib/snapd/desktop/applications")?.0;
    Some((name.into(), snaps.iter().find_map(|m| snap_version(m, name))?))
}

fn snap_version(mount: &Path, name: &str) -> Option<String> {
    let t = told(try_bytes(&mount.join(name).join("current/meta/snap.yaml"), MAX))?;
    let t = String::from_utf8_lossy(&t);
    let v = t.lines().find_map(|l| l.strip_prefix("version:")).unwrap_or_default();
    Some(v.trim().trim_matches(['"', '\'']).into())
}

/// `/nix/store/<32 characters>-ripgrep-14.1.1/bin/rg`. Nix's own rule: the version starts after the first dash that no
/// letter follows. The programs of a package split in parts are in the one called `bin`.
pub(super) fn store(p: &str) -> Owner {
    let (hash, name) = p.strip_prefix("/nix/store/")?.split('/').next()?.split_at_checked(32)?;
    let name = name.strip_prefix('-').filter(|_| hash.bytes().all(|b| b.is_ascii_alphanumeric()))?;
    let name = name.strip_suffix("-bin").unwrap_or(name);
    let dash = name.match_indices('-').find(|(i, _)| name[i + 1..].starts_with(|c: char| !c.is_ascii_alphabetic()));
    let (name, ver) = dash.map_or((name, ""), |(i, _)| (&name[..i], &name[i + 1..]));
    Some((name.into(), ver.into()))
}

/// `<installation>/app/<id>/<arch>/<branch>/<commit>/export/bin/<id>`: the commit's directory holds a file `deploy`.
fn flatpak(real: &Path, known: impl Fn() -> Vec<PathBuf>) -> Owner {
    let d = real.ancestors().find(|d| d.file_name().is_some_and(|n| n.len() == 64) && file(&d.join("deploy")))?;
    let installation = d.ancestors().nth(5)?;
    if !known().iter().any(|k| is(installation, k)) {
        return None;
    }
    Some((d.ancestors().nth(3)?.file_name()?.to_str()?.into(), deployed(d)?))
}

/// The version of the Flatpak at `d`, as `flatpak list` gives it. `deploy` is a `GVariant`: names and texts end with
/// a NUL, and this name, 16 bytes long at a multiple of 8, needs no filling before its text.
fn deployed(d: &Path) -> Option<String> {
    const KEY: &[u8] = b"appdata-version\0";
    let b = told(try_bytes(&d.join("deploy"), MAX))?;
    let at = b.windows(KEY.len()).position(|w| w == KEY).map(|i| i + KEY.len());
    let v = at.and_then(|i| b.get(i..)?.split(|c| *c == 0).next()).unwrap_or_default();
    Some(String::from_utf8_lossy(v).into_owned())
}

/// `<prefix>/Cellar/<formula>/<version>/bin/x`: each version leaves a receipt.
fn keg(real: &Path, cellar: &Path) -> Owner {
    // The path first: every file no package owns comes through here.
    let (prefix, rest) = real.to_str()?.split_once("/Cellar/")?;
    let mut f = rest.split('/');
    let (name, ver) = (f.next()?, f.next()?);
    let receipt = format!("{prefix}/Cellar/{name}/{ver}/INSTALL_RECEIPT.json");
    let known = || is(Path::new(&format!("{prefix}/Cellar")), cellar);
    (file(Path::new(&receipt)) && known()).then(|| (name.into(), ver.into()))
}

/// The package called `name`, for those that bring no program or none on `PATH`: what it is, and its versions.
pub fn named(name: &str) -> Option<(String, Vec<String>)> {
    named_in(name, &flatpaks(), &SNAP.map(PathBuf::from), Path::new(CELLAR))
}

fn named_in(name: &str, flatpaks: &[PathBuf], snaps: &[PathBuf], cellar: &Path) -> Option<(String, Vec<String>)> {
    // `..` is a directory of all of these.
    if name.is_empty() || name.starts_with('.') || name.contains('/') {
        return None;
    }
    for (kind, what) in [("app", format!("Flatpak app: flatpak run {name}")), ("runtime", "Flatpak runtime".into())] {
        let dirs = flatpaks.iter().map(|f| f.join(kind).join(name));
        // <arch>/<branch>/active, a link to the commit in use; `current`, to the <arch>/<branch> that `flatpak run` starts.
        let all = dirs.clone().flat_map(|d| list(&d)).flat_map(|arch| list(&arch));
        let found = first(dirs.map(|d| d.join("current")), all, |b| deployed(&b.join("active")));
        if !found.is_empty() {
            return Some((what, found));
        }
    }
    if let Some(v) = snaps.iter().find_map(|m| snap_version(m, name)) {
        return Some(("snap".into(), vec![v]));
    }
    let used = fs::canonicalize(cellar.with_file_name("opt").join(name)).ok();
    let real = fs::canonicalize(cellar).unwrap_or_default();
    let kegs = first(used.into_iter(), list(&cellar.join(name)).into_iter(), |d| keg(&d.join("x"), &real).map(|k| k.1));
    (!kegs.is_empty()).then(|| ("Homebrew formula".into(), kegs))
}

fn file(p: &Path) -> bool {
    told(fs::metadata(p)).is_some_and(|m| m.is_file())
}

fn list(d: &Path) -> Vec<PathBuf> {
    fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect()
}

/// The versions at the paths of `used`, which run when nothing else is said, and then the others, each once.
fn first(
    used: impl Iterator<Item = PathBuf>,
    all: impl Iterator<Item = PathBuf>,
    version: impl Fn(&Path) -> Option<String>,
) -> Vec<String> {
    let mut found: Vec<String> = used.filter_map(|p| version(&p)).collect();
    let mut rest: Vec<String> = all.filter_map(|p| version(&p)).filter(|v| !found.contains(v)).collect();
    rest.sort();
    rest.dedup();
    found.append(&mut rest);
    found
}

#[cfg(test)]
mod tests;
