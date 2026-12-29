//! The packages of Nix by their names. Its database is not read: what a profile holds is told by the profile itself, a directory of
//! links into `/nix/store` with a list beside them, and what else is there by the names in the store.

use super::{Package, bypath::store};
use crate::cache::bytes;
use crate::cmds::{path_dirs, told};
use crate::sys::prelude::*;
use crate::sys::{collections::HashSet, env, fs, path::Path, sync::OnceLock};
use crate::{offpath::key, out};

const STORE: &str = "/nix/store/";
/// The most read of a profile's list; one with 60 packages has 100 KB.
const MAX: u64 = 1 << 24;
/// The profiles of this user and of the system, for when `PATH` leaves them out. The last but one is there only while NixOS runs, and the
/// last also on its disk.
const PROFILES: [&str; 6] = [
    "$HOME/.nix-profile/bin",
    "$HOME/.local/state/nix/profiles/profile/bin",
    "/etc/profiles/per-user/$USER/bin",
    "/nix/var/nix/profiles/default/bin",
    "/run/current-system/sw/bin",
    "/nix/var/nix/profiles/system/sw/bin",
];

/// A package of a profile.
#[derive(Debug, PartialEq)]
struct Held {
    name: String,
    version: String,
    /// Its directory in the store.
    dir: String,
    /// One of its programs, where the profile has it.
    program: Option<String>,
}

impl Held {
    /// The package that `p` of the store is of.
    fn of(p: &str, program: Option<String>) -> Option<Self> {
        let ((name, version), d) = (store(p)?, p[STORE.len()..].split('/').next()?);
        Some(Self { name, version, dir: format!("{STORE}{d}"), program })
    }
}

/// The package `name` of a profile, case aside, with the programs it has there.
pub fn named(name: &str) -> Option<Package> {
    static ALL: OnceLock<Vec<Held>> = OnceLock::new();
    let all = ALL.get_or_init(|| if fs::metadata(STORE).is_ok() { held() } else { Vec::new() });
    // A list, and a link, outlive what they name.
    let of = all.iter().filter(|h| h.name.eq_ignore_ascii_case(name) && Path::new(&h.dir).exists());
    merge(&of.collect::<Vec<_>>())
}

/// Where `p` leads, when that is in the store: anyone can make a list or a directory of links elsewhere.
fn real(p: &str) -> Option<String> {
    told(fs::canonicalize(p))?.to_str().filter(|r| r.starts_with(STORE)).map(str::to_owned)
}

/// Where the program `p` of a profile ends. Link by link, which takes a quarter of the time of resolving it whole: a profile's lead straight
/// to the package, or to another profile, whose `bin` is a link itself when one package alone has programs there.
fn end(p: String) -> Option<String> {
    // One that does not start at `/` stays in its package.
    let link = |p: &str| fs::read_link(p).ok()?.to_str().filter(|t| t.starts_with('/')).map(str::to_owned);
    let mut end = p;
    // More than the kernel follows.
    for _ in 0..40 {
        let (dir, name) = end.rsplit_once('/')?;
        end = match link(&end).or_else(|| Some(format!("{}/{name}", link(dir)?))) {
            Some(t) => t,
            None => return Some(end),
        };
    }
    None
}

fn held() -> Vec<Held> {
    let home = env::var("HOME").unwrap_or_default();
    let user = env::var("USER").ok().or_else(|| Some(home.rsplit_once('/')?.1.to_owned())).unwrap_or_default();
    let known = PROFILES.iter().map(|p| p.replace("$HOME", &home).replace("$USER", &user));
    let (mut all, mut seen) = (Vec::new(), Vec::new());
    for dir in path_dirs().iter().cloned().chain(known) {
        let Some(profile) = dir.trim_end_matches('/').rsplit_once('/').map(|d| d.0) else { continue };
        let inside = real(&dir);
        let at = inside.clone().unwrap_or_else(|| dir.clone());
        if !seen.contains(&at) {
            // Elsewhere, as in `~/bin`, only a link can lead to the store.
            let files = fs::read_dir(&at).into_iter().flatten().flatten();
            let files = files.filter(|e| inside.is_some() || e.file_type().is_ok_and(|t| t.is_symlink()));
            // `.git-wrapped` is what the script `git` starts.
            let names = files.filter_map(|e| e.file_name().into_string().ok()).filter(|n| !n.starts_with('.'));
            let mut names: Vec<String> = names.collect();
            names.sort_unstable();
            all.extend(names.iter().filter_map(|n| Held::of(&end(format!("{at}/{n}"))?, Some(format!("{dir}/{n}")))));
            seen.push(at);
        }
        // Those that bring no program are only in the list, which `nix profile` writes in one form and `nix-env` in the other.
        for list in ["manifest.json", "manifest.nix"].map(|f| format!("{profile}/{f}")) {
            let text = real(&list).and_then(|r| bytes(Path::new(&r), MAX)).unwrap_or_default();
            all.extend(listed(&String::from_utf8_lossy(&text)));
        }
    }
    all
}

/// The packages whose directories a profile's list names, each as a text of its own.
fn listed(text: &str) -> impl Iterator<Item = Held> {
    let dirs = text.split("\"/nix/store/").skip(1).filter_map(|t| t.split_once('"')).map(|t| t.0);
    dirs.filter(|d| !d.contains('/') && !recipe(d)).filter_map(|d| Held::of(&format!("{STORE}{d}"), None))
}

/// One answer from all that is held under one name. The first version is that of the first profile on `PATH`.
fn merge(of: &[&Held]) -> Option<Package> {
    let all: HashSet<&str> = of.iter().map(|h| &h.version[..]).collect();
    // `1.3.1-man` beside `1.3.1` is a part of it, that Nix has in a directory of its own.
    let part = |v: &str| {
        v.rsplit_once('-').is_some_and(|(v, p)| all.contains(v) && p.bytes().all(|b| b.is_ascii_alphabetic()))
    };
    let mut told = HashSet::new();
    let mut versions = of.iter().map(|h| &h.version[..]).filter(|v| !v.is_empty() && !part(v) && told.insert(*v));
    let version = versions.next().unwrap_or_default().into();
    let others = versions.map(Into::into).collect();
    // The same program may be in `bin` and in `sbin`, or in two profiles.
    let mut told = HashSet::new();
    let programs =
        of.iter().filter_map(|h| h.program.as_ref()).filter(|p| told.insert(&p[p.rfind('/').unwrap_or(0)..]));
    Some(Package { name: of.first()?.name.clone(), version, others, programs: programs.cloned().collect() })
}

/// For each of `names`, which no profile holds: that the store has it, as what others need or what was used once. One with programs
/// before the others, and of these the newest. `None` without names, a store, or leave to list it. It is gone through once: a system
/// has tens of thousands of entries there.
pub fn stored(names: &[&str]) -> Option<Vec<Option<String>>> {
    if names.is_empty() {
        return None;
    }
    let mut found: Vec<Vec<String>> = vec![Vec::new(); names.len()];
    for d in fs::read_dir(STORE).ok()?.flatten().filter_map(|e| e.file_name().into_string().ok()) {
        for i in (0..names.len()).filter(|i| is(&d, names[*i])) {
            found[i].push(format!("{STORE}{d}"));
        }
    }
    let say = |mut dirs: Vec<String>| {
        dirs.retain(|d| Path::new(d).is_dir());
        let best = dirs.iter().max_by_key(|d| (Path::new(d).join("bin").is_dir(), key(&d[STORE.len() + 33..])))?;
        let more = if dirs.len() > 1 { format!(", +{} more", dirs.len() - 1) } else { String::new() };
        Some(format!("in the Nix store, in no profile seen here: {}{more}", out::name(best)))
    };
    Some(found.into_iter().map(say).collect())
}

/// `<hash>-ripgrep-15.1.0.drv`: how to build it, not what was built.
fn recipe(d: &str) -> bool {
    d.strip_suffix(".drv").is_some()
}

/// Whether the entry `d` of the store is of a package called `name`.
fn is(d: &str, name: &str) -> bool {
    // Most are not: told without making a text of each.
    d.get(33..33 + name.len()).is_some_and(|n| n.eq_ignore_ascii_case(name))
        && !recipe(d)
        && store(&format!("{STORE}{d}")).is_some_and(|o| o.0.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "ms53k7z85zlaa29firfhh81sxyr5haz3";

    #[test]
    fn what_the_two_lists_name() {
        let env = format!(
            "[{{ out = {{ outPath = \"/nix/store/{HASH}-nix-2.36.1\"; }}; drvPath = \"/nix/store/{HASH}-nix-2.36.1.drv\";\n\
             meta = {{ position = \"/nix/store/{HASH}-source/x.nix:3\"; }}; }}]"
        );
        let profile = format!(
            "{{\"elements\":{{\"rg\":{{\"originalUrl\":\"path:/nix/store/{HASH}-source\",\
             \"storePaths\":[\"/nix/store/{HASH}-ripgrep-15.1.0\",\"/nix/store/{HASH}-ripgrep-15.1.0-man\"]}}}}}}"
        );
        let of = |t: &str| listed(t).map(|h| format!("{} {}", h.name, h.version)).collect::<Vec<_>>();
        assert_eq!(of(&env), ["nix 2.36.1"]);
        assert_eq!(of(&profile), ["ripgrep 15.1.0", "ripgrep 15.1.0-man"]);
        assert_eq!(of("{\"/nix/store/"), [""; 0], "cut short");
    }

    #[test]
    fn one_answer_for_each_name() {
        let held = |v: &str, p: Option<&str>| Held::of(&format!("{STORE}{HASH}-{v}/x"), p.map(str::to_owned)).unwrap();
        let of = |all: &[Held]| {
            let p = merge(&all.iter().collect::<Vec<_>>()).unwrap();
            (format!("{} {}", p.name, p.version), p.others.join(" "), p.programs.join(" "))
        };
        let curl = [
            held("curl-8.23.0", Some("/p/bin/curl")),
            held("curl-8.23.0", Some("/p/sbin/curl")),
            held("curl-8.23.0-man", None),
            held("curl", None),
            held("curl-8.9.1", None),
            held("curl-8.9.1-2", None),
            held("curl-8.23.0", None),
        ];
        assert_eq!(curl[0].dir, format!("{STORE}{HASH}-curl-8.23.0"));
        assert_eq!(of(&curl), ("curl 8.23.0".into(), "8.9.1 8.9.1-2".into(), "/p/bin/curl".into()));
        assert_eq!(of(&[held("less-710-man", None)]).0, "less 710-man", "the only part there");
        assert_eq!(of(&[held("hook", None)]).0, "hook ");
        assert!(merge(&[]).is_none());
    }

    #[test]
    fn names_in_the_store() {
        let is = |d: &str, n| is(&format!("{HASH}-{d}"), n);
        assert!(is("zlib-1.3.1", "zlib") && is("zlib-1.3.1-dev", "ZLIB") && is("hook", "hook"));
        assert!(!is("zlib-ng-2.1", "zlib") && !is("zlib-1.3.1.drv", "zlib") && !is("zli", "zlib"));
        assert!(!is("é-1", "e") && !super::is("short", "x") && !super::is(".links", ""));
    }
}
