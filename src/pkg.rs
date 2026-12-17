//! Which package owns a program, and its version, read straight from the package manager's own database: pacman's
//! `var/lib/pacman/local` and dpkg's `var/lib/dpkg`. `pacman -Qo` costs 15 ms per file; reading every package's file
//! list costs tens of ms, so the owners of programs (files in a `bin` or `sbin` directory) are cached in
//! `$XDG_CACHE_HOME/lanza/pkgs` until a package is installed, removed or upgraded: both databases add or remove an
//! entry in a directory then, which moves its mtime.

use std::{
    collections::{HashMap, HashSet},
    fmt::Write as _,
    fs,
    path::Path,
};

const MAGIC: &str = "lanza-pkgs 1";
const SEP: char = '\x1f';
const PACMAN: &str = "var/lib/pacman/local";
const DPKG_INFO: &str = "var/lib/dpkg/info";
const DPKG_STATUS: &str = "var/lib/dpkg/status";

/// Program path, its directory resolved (`/bin/ls` and `/usr/bin/ls` are one file on a merged `/usr`) ->
/// (package, version).
type Owners = HashMap<String, (String, String)>;

/// The package and version that own each of `paths` (programs as `cmds` found them), in order. The cache is read in
/// one pass that keeps only these paths; it is rebuilt when a package changed since it was written.
pub fn owners(paths: &[&str]) -> Vec<Option<(String, String)>> {
    let root = Path::new("/");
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
        return vec![None; paths.len()];
    }
    let extra: Vec<String> =
        crate::cmds::path_dirs().into_iter().filter(|d| !d.ends_with("/bin") && !d.ends_with("/sbin")).collect();
    let st = format!("{}{SEP}{}", stamps(root), extra.join(":"));
    let text = crate::cache::path("pkgs").and_then(|p| fs::read_to_string(p).ok()).unwrap_or_default();
    let table = lookup(&text, &st, &want).unwrap_or_else(|| {
        let o = scan(root, &extra);
        if !o.is_empty() {
            crate::cache::save("pkgs", render(&st, &o).as_bytes());
        }
        o
    });
    keys.iter().map(|k| table.get(k.as_deref()?).cloned()).collect()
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

fn render(st: &str, o: &Owners) -> String {
    let mut t = format!("{MAGIC}\n{st}\n");
    for (p, (n, v)) in o {
        if ![p, n, v].iter().any(|s| s.contains([SEP, '\n', '\r'])) {
            let _ = writeln!(t, "{p}{SEP}{n}{SEP}{v}");
        }
    }
    t + "E\n"
}

/// Reads both databases under `root`; a machine has one, or none (then nothing is owned). Programs are the files in a
/// `bin` or `sbin` directory, or in one of `extra` (`PATH` directories named otherwise, such as `/usr/bin/core_perl`).
fn scan(root: &Path, extra: &[String]) -> Owners {
    let mut o = Owners::new();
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
        add(&files, name, &format!("{ver}-{rel}"));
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
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn reads_pacman_and_dpkg_and_resolves_merged_usr() {
        let root = std::env::temp_dir().join(format!("lanza-pkg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let w = |p: &str, t: &str| {
            let p = root.join(p);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, t).unwrap();
        };
        fs::create_dir_all(root.join("usr/bin")).unwrap();
        fs::create_dir_all(root.join("usr/sbin")).unwrap();
        fs::create_dir_all(root.join("usr/lib/perl/x")).unwrap();
        symlink("usr/bin", root.join("bin")).unwrap();
        w(
            "var/lib/pacman/local/ripgrep-all-14.1.0-2/files",
            "%FILES%\nusr/\nusr/bin/\nusr/bin/rga\nusr/share/doc/x\n\n%BACKUP%\nusr/bin/no\n",
        );
        w("var/lib/pacman/local/broken/files", "%FILES%\nusr/bin/zz\n");
        w(
            "var/lib/dpkg/status",
            "Package: coreutils\nStatus: install ok installed\nVersion: 9.4-3\n\n\
             Package: perl\nVersion: 5.38\nStatus: install ok installed\n\n\
             Package: gone\nStatus: deinstall ok config-files\nVersion: 1\n",
        );
        w("var/lib/dpkg/info/coreutils:amd64.list", "/.\n/bin\n/bin/ls\n/usr/sbin/chroot\n");
        w("var/lib/dpkg/info/gone.list", "/usr/bin/gone\n");
        w("var/lib/dpkg/info/perl.list", "/usr/lib/perl/ptar\n/usr/lib/perl/x/no\n");
        let o = scan(&root, &["/usr/lib/perl".into()]);
        let at = |p: &str| {
            let (d, n) = p.rsplit_once('/').unwrap();
            o.get(&(dir_key(&root, &root.join(d)).unwrap() + n)).map(|(n, v)| format!("{n} {v}"))
        };
        assert_eq!(at("usr/bin/rga").as_deref(), Some("ripgrep-all 14.1.0-2"));
        assert_eq!(at("usr/bin/ls").as_deref(), Some("coreutils 9.4-3"), "dpkg lists /bin/ls; /bin is a link");
        assert_eq!(at("bin/ls"), at("usr/bin/ls"));
        assert_eq!(at("usr/lib/perl/ptar").as_deref(), Some("perl 5.38"), "a PATH directory not named bin");
        assert_eq!(o.len(), 4, "{o:?}: no docs, no %BACKUP%, no package that is not installed, no other dir");
        let st = stamps(&root);
        let all: HashSet<&str> = o.keys().map(String::as_str).collect();
        assert_eq!(lookup(&render(&st, &o), &st, &all).as_ref(), Some(&o));
        let one = HashSet::from(["/usr/bin/ls"]);
        assert_eq!(lookup(&render(&st, &o), &st, &one).map(|t| t.len()), Some(1), "keeps only what was asked");
        w("var/lib/pacman/local/new-1-1/files", "%FILES%\nusr/bin/new\n");
        assert_ne!(stamps(&root), st, "installing a package changes the stamp");
        assert_eq!(lookup(&render(&st, &o), &stamps(&root), &all), None);
        fs::remove_dir_all(&root).unwrap();
    }
}
