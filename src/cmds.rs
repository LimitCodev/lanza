//! The commands mode: every executable in `PATH`, once each, by name.
//!
//! A scan stats every entry of every `PATH` directory (3400 on a desktop Arch, 8 ms). The names are kept in
//! `$XDG_CACHE_HOME/lsinstalled/cmds` with the stamp of each directory: adding, removing or renaming a program moves its
//! directory's ctime, and a package upgrade renames. What a stamp cannot see is a file changing mode in place, so the
//! entries that failed the test (not executable, dangling links) are kept apart and tested again on every start.
//! `which` checks the one program asked about, so what lsinstalled reports as installed is never stale.

use std::{
    collections::HashSet,
    env,
    fmt::Write,
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
};

const MAGIC: &str = "lsinstalled-cmds 3";
const SEP: char = '\x1f';

/// The directories of `PATH` in order, each once: session scripts often prepend the same ones again.
pub fn path_dirs() -> Vec<String> {
    // Lossy: an entry that is not UTF-8 is lost alone; `env::var` would fail for the whole of PATH.
    let path = env::var_os("PATH").unwrap_or_default();
    let path = path.to_string_lossy();
    let mut seen = HashSet::new();
    path.split(':').filter(|d| !d.is_empty() && seen.insert(*d)).map(str::to_owned).collect()
}

/// A file this user can run, following links (/usr/bin is full of them), as `command -v` decides. Executable by owner,
/// group and others settles it in one stat (an owner without the bit cannot run a file that others can); otherwise the
/// kernel answers for this user and its groups (`cupsd` is 0700 root, `dumpcap` 0750 root:wireshark: there, but not
/// runnable).
fn runnable(p: &Path) -> bool {
    fs::metadata(p).is_ok_and(|m| {
        let mode = m.permissions().mode();
        m.is_file()
            && (mode & 0o111 == 0o111
                || mode & 0o111 != 0 && rustix::fs::access(p, rustix::fs::Access::EXEC_OK).is_ok())
    })
}

/// The same for a file about to be named in an answer: the kernel is always asked, as a file with every bit may still be
/// on a mount that runs nothing.
fn runs(p: &Path) -> bool {
    fs::metadata(p).is_ok_and(|m| m.is_file()) && rustix::fs::access(p, rustix::fs::Access::EXEC_OK).is_ok()
}

/// What a scan saw, as (index in `PATH`, name): entries that run, and entries that did not, to test again later.
#[derive(Default, Debug, PartialEq)]
struct Found {
    names: Vec<(usize, String)>,
    rejected: Vec<(usize, String)>,
    /// Directories that are there and could not be read: a sandbox, or mode 0711. Their stamp would vouch for an empty
    /// list for ever, so each start tries them again.
    unread: Vec<usize>,
}

fn stamps(dirs: &[String]) -> Vec<String> {
    dirs.iter().map(|d| crate::cache::stamp(Path::new(d))).collect()
}

fn scan_dirs(dirs: &[String]) -> Found {
    let mut f = Found::default();
    let mut seen = HashSet::new();
    for (i, dir) in dirs.iter().enumerate() {
        let Ok(rd) = fs::read_dir(dir) else {
            if fs::metadata(dir).is_ok_and(|m| m.is_dir()) {
                f.unread.push(i);
            }
            continue;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if seen.contains(&name) {
                continue;
            }
            // Directories never turn into programs without a rename, which the stamp sees.
            if runnable(&e.path()) {
                seen.insert(name.clone());
                f.names.push((i, name));
            } else if !e.file_type().is_ok_and(|t| t.is_dir()) {
                f.rejected.push((i, name));
            }
        }
    }
    // Stored by name, so loading needs no sort.
    f.names.sort_unstable_by(|a, b| a.1.cmp(&b.1));
    f
}

/// `stamps` are from before the scan: taken after it, a program installed meanwhile would be in the stamp and not in
/// the list, and stay unseen until that directory changed again.
fn render(dirs: &[String], stamps: &[String], f: &Found) -> Option<String> {
    let names = f.names.iter().chain(&f.rejected).map(|(_, n)| n);
    if dirs.iter().chain(names).any(|s| s.contains([SEP, '\n', '\r'])) {
        return None;
    }
    let mut t = format!("{MAGIC}\n{}\n", dirs.join(":"));
    for (d, s) in dirs.iter().zip(stamps) {
        let _ = writeln!(t, "D{SEP}{d}{SEP}{s}");
    }
    for i in &f.unread {
        let _ = writeln!(t, "U{SEP}{i}");
    }
    for (i, n) in &f.names {
        let _ = writeln!(t, "X{SEP}{i}{SEP}{n}");
    }
    for (i, n) in &f.rejected {
        let _ = writeln!(t, "N{SEP}{i}{SEP}{n}");
    }
    Some(t + "E\n")
}

/// The programs in a cache for `dirs`, with the rejected entries that pass now added; `None` when any stamp moved.
fn parse(text: &str, dirs: &[String], stamp: impl Fn(&str) -> String, ok: impl Fn(&str) -> bool) -> Option<Found> {
    let mut lines = text.lines();
    if lines.next()? != MAGIC || lines.next()? != dirs.join(":") {
        return None;
    }
    let mut f = Found::default();
    for line in lines {
        let mut x = line.split(SEP);
        let entry = |i: &str, n: &str| Some((i.parse::<usize>().ok().filter(|&i| i < dirs.len())?, n.to_owned()));
        match (x.next(), x.next(), x.next(), x.next()) {
            (Some("E"), None, ..) => return Some(f),
            (Some("D"), Some(d), Some(s), None) if stamp(d) == s => {}
            (Some("U"), Some(i), None, _) if fs::read_dir(dirs.get(i.parse::<usize>().ok()?)?).is_err() => {}
            (Some("X"), Some(i), Some(n), None) => f.names.push(entry(i, n)?),
            (Some("N"), Some(i), Some(n), None) => {
                let e = entry(i, n)?;
                if ok(&format!("{}/{n}", dirs[e.0])) {
                    f.names.push(e);
                }
            }
            _ => return None,
        }
    }
    None
}

/// Every program in `PATH` as (name, index in `path_dirs()`), once each and from the first directory that has it,
/// sorted by name. The index, not the path: the launcher never needs the path, and 3300 of them cost 0.1 ms.
pub fn scan() -> Vec<(String, usize)> {
    let dirs = path_dirs();
    let cached = crate::cache::load("lsinstalled/cmds")
        .and_then(|t| parse(&t, &dirs, |d| crate::cache::stamp(Path::new(d)), |p| runnable(Path::new(p))));
    let mut f = cached.unwrap_or_else(|| {
        let (began, stamps) = (crate::cache::now(), stamps(&dirs));
        let f = scan_dirs(&dirs);
        if let Some(t) = render(&dirs, &stamps, &f).filter(|_| !stamps.iter().any(|s| crate::cache::fresh(s, began))) {
            crate::cache::save("lsinstalled/cmds", t.as_bytes());
        }
        f
    });
    // Names come sorted and unique, unless a rejected entry runs now: it may sit in an earlier directory than a
    // program of the same name, and PATH order wins. (300 000 names: 25 ms of sorting saved when nothing changed.)
    if !f.names.is_sorted_by(|a, b| a.1 < b.1) {
        f.names.sort_unstable_by(|a, b| (&a.1, a.0).cmp(&(&b.1, b.0)));
        f.names.dedup_by(|a, b| a.1 == b.1);
    }
    f.names.into_iter().map(|(i, n)| (n, i)).collect()
}

/// Where `name`, found by `scan` in `dirs[dir]` (`dirs` from `path_dirs`), runs from now: there when it still runs,
/// else wherever `PATH` finds it, since a cache cannot see a mode change in place.
pub fn verify(name: &str, dirs: &[String], dir: usize) -> Option<String> {
    let p = format!("{}/{name}", dirs.get(dir)?);
    if runnable(Path::new(&p)) { Some(p) } else { which(name) }
}

/// Where `prog` runs from: itself when it holds a `/`, else the first `PATH` directory that has it; the `TryExec`
/// test and the answer to "is it installed".
pub fn which(prog: &str) -> Option<String> {
    if prog.contains('/') {
        return runs(prog.as_ref()).then(|| prog.to_owned());
    }
    path_dirs().into_iter().map(|d| format!("{d}/{prog}")).find(|p| runs(Path::new(p)))
}

/// Every file named `name` in `dirs`, in order, and whether this user can run it: the first that runs is what
/// `name` starts; a later one that runs is shadowed; one that does not is there but not for this user. A file reached
/// twice counts once: on a merged `/usr`, `/bin` and `/usr/bin` are one directory.
pub fn copies(name: &str, dirs: &[String]) -> Vec<(String, bool)> {
    let paths = dirs.iter().map(|d| format!("{d}/{name}"));
    let mut seen = HashSet::new();
    paths
        .filter(|p| fs::metadata(p).is_ok_and(|m| m.is_file() && seen.insert((m.dev(), m.ino()))))
        .map(|p| (runs(Path::new(&p)), p))
        .map(|(r, p)| (p, r))
        .collect()
}

pub fn exists(prog: &str) -> bool {
    which(prog).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_in_path_order_with_runnable() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = std::env::temp_dir().join(format!("lsinstalled-copies-{}", std::process::id()));
        let dirs: Vec<String> = ["a", "b", "c"].map(|x| d.join(x).to_string_lossy().into_owned()).into();
        for (dir, mode) in dirs.iter().zip([0o600, 0o755, 0o755]) {
            fs::create_dir_all(dir).unwrap();
            fs::write(format!("{dir}/p"), "").unwrap();
            fs::set_permissions(format!("{dir}/p"), fs::Permissions::from_mode(mode)).unwrap();
        }
        fs::create_dir(format!("{}/q", dirs[0])).unwrap();
        let got = |n| {
            copies(n, &dirs)
                .into_iter()
                .map(|(p, r)| (p.replace(&dirs[0][..dirs[0].len() - 1], ""), r))
                .collect::<Vec<_>>()
        };
        assert_eq!(got("p"), [("a/p".into(), false), ("b/p".into(), true), ("c/p".into(), true)]);
        assert_eq!(got("q"), [], "a directory is not a program");
        std::os::unix::fs::symlink(&dirs[1], d.join("link")).unwrap();
        let merged = [dirs[1].clone(), d.join("link").to_string_lossy().into_owned()];
        assert_eq!(copies("p", &merged).len(), 1, "one file under two names of its directory, not a shadowed copy");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn cache_holds_until_a_directory_moves_and_retests_rejects() {
        let dirs = vec!["/a".to_owned(), "/b".to_owned()];
        let f = Found {
            names: vec![(0, "ls".into()), (1, "vim".into())],
            rejected: vec![(1, "script".into())],
            unread: vec![],
        };
        let t = render(&dirs, &stamps(&dirs), &f).unwrap();
        let st = |d: &str| crate::cache::stamp(Path::new(d));
        let names = |f: Found| f.names.into_iter().map(|(i, n)| format!("{i}:{n}")).collect::<Vec<_>>();
        assert_eq!(names(parse(&t, &dirs, st, |_| false).unwrap()), ["0:ls", "1:vim"]);
        assert_eq!(
            names(parse(&t, &dirs, st, |p| p == "/b/script").unwrap()),
            ["0:ls", "1:vim", "1:script"],
            "chmod +x"
        );
        assert!(parse(&t.replace("X\x1f1\x1f", "X\x1f9\x1f"), &dirs, st, |_| false).is_none(), "index out of PATH");
        assert!(parse(&t, &dirs, |_| "1.2.3.4".into(), |_| false).is_none(), "a directory changed");
        assert!(parse(&t, &dirs[..1], st, |_| false).is_none(), "PATH changed");
        assert!(parse(&t[..t.len() - 2], &dirs, st, |_| false).is_none(), "cut short");
    }

    /// The stamp `text` holds for `dir`: as if nothing had moved.
    fn t_stamp(text: &str, dir: &str) -> String {
        let line = format!("D{SEP}{dir}{SEP}");
        text.lines().find_map(|l| l.strip_prefix(&line)).unwrap().to_owned()
    }

    #[test]
    fn scans_executables_once_and_keeps_the_rest_to_retest() {
        let base = env::temp_dir().join(format!("lsinstalled-cmds-{}", std::process::id()));
        let (a, b) = (base.join("a"), base.join("b"));
        fs::create_dir_all(a.join("sub")).unwrap();
        fs::create_dir_all(&b).unwrap();
        let mk = |p: &Path, mode| {
            fs::write(p, "").unwrap();
            fs::set_permissions(p, fs::Permissions::from_mode(mode)).unwrap();
        };
        mk(&a.join("run"), 0o755);
        mk(&b.join("run"), 0o755);
        mk(&a.join("data"), 0o644);
        let dirs = [a.to_string_lossy().into_owned(), b.to_string_lossy().into_owned()];
        let f = scan_dirs(&dirs);
        assert_eq!(f.names, [(0, "run".to_owned())]);
        assert_eq!(f.rejected, [(0, "data".to_owned())]);
        // Group x but not owner x: the owner cannot run it, though "some x bit" would say so. Root can: the kernel
        // lets root run a file with any x bit (CI containers run as root).
        mk(&a.join("grp"), 0o610);
        mk(&a.join("own"), 0o700);
        let root = std::os::unix::fs::MetadataExt::uid(&fs::metadata(a.join("own")).unwrap()) == 0;
        assert_eq!(runnable(&a.join("grp")), root);
        assert!(runnable(&a.join("own")));
        mk(&a.join("oth"), 0o605);
        assert_eq!(runnable(&a.join("oth")), root, "others may run it, its owner may not");
        // A program installed during the scan: the stamps, taken before it, no longer hold.
        std::thread::sleep(std::time::Duration::from_millis(30));
        let (before, f) = (stamps(&dirs), scan_dirs(&dirs));
        mk(&b.join("late"), 0o755);
        let st = |d: &str| crate::cache::stamp(Path::new(d));
        assert!(parse(&render(&dirs, &before, &f).unwrap(), &dirs, st, |_| false).is_none(), "scanned again");
        // A directory that cannot be read is tried again on every start.
        fs::set_permissions(&b, fs::Permissions::from_mode(0o311)).unwrap();
        let f = scan_dirs(&dirs);
        assert_eq!(f.unread, if root { vec![] } else { vec![1] });
        let t = render(&dirs, &stamps(&dirs), &f).unwrap();
        assert!(parse(&t, &dirs, st, |_| false).is_some(), "still unreadable: the cache holds");
        fs::set_permissions(&b, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(root || parse(&t, &dirs, |d| t_stamp(&t, d), |_| false).is_none(), "readable now: scanned again");
        fs::remove_dir_all(&base).unwrap();
    }
}
