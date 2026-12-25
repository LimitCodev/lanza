//! The commands mode: every executable in `PATH`, once each, by name.
//!
//! A scan stats every entry of every `PATH` directory (3400 on a desktop Arch, 8 ms). The names are kept in
//! `$XDG_CACHE_HOME/lsinstalled/cmds`, a list per directory (`cmds/lists.rs`) with its stamp: adding, removing or renaming a program moves its
//! directory's ctime, and a package upgrade renames. What a stamp cannot see is a file changing mode in place, so the
//! entries that failed the test (not executable, dangling links) are kept apart and tested again on every start.
//! `which` checks the one program asked about, so what lsinstalled reports as installed is never stale.

mod lists;

use crate::needle::{ALL, Asked};
use std::{
    collections::HashSet,
    env, fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
    sync::OnceLock,
};

/// The directories of `PATH` in order, each once: session scripts often prepend the same ones again. Split once per
/// process: every `TryExec` line asks for them.
pub fn path_dirs() -> &'static [String] {
    static DIRS: OnceLock<Vec<String>> = OnceLock::new();
    DIRS.get_or_init(split_path)
}

fn split_path() -> Vec<String> {
    // Lossy: an entry that is not UTF-8 is lost alone; `env::var` would fail for the whole of PATH.
    // Not set, the C library looks in these two.
    let path = env::var_os("PATH").unwrap_or_else(|| "/bin:/usr/bin".into());
    let path = path.to_string_lossy();
    let mut dirs: Vec<String> = Vec::new();
    // An empty entry is the current directory.
    for d in path.split(':').map(|d| if d.is_empty() { "." } else { d }) {
        if !dirs.iter().any(|x| x == d) {
            dirs.push(d.to_owned());
        }
    }
    dirs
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

/// Every program in `PATH` as (name, index in `path_dirs()`), once each and from the first directory that has it,
/// sorted by name. The index, not the path: the launcher never needs the path, and 3300 of them cost 0.1 ms.
pub fn scan() -> Vec<(String, usize)> {
    matching(ALL)
}

/// The same for the names that may fit `asked`, without a copy of the thousands that cannot.
pub fn matching(asked: &Asked) -> Vec<(String, usize)> {
    let text = crate::cache::load("lsinstalled/cmds").unwrap_or_default();
    let (names, new) = lists::scan(path_dirs(), &text, asked);
    if let Some(t) = new {
        crate::cache::save("lsinstalled/cmds", t.as_bytes());
    }
    names.into_iter().map(|(i, n)| (n, i)).collect()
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
    path_dirs().iter().map(|d| format!("{d}/{prog}")).find(|p| runs(Path::new(p)))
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
    fn runnable_is_for_this_user() {
        let d = env::temp_dir().join(format!("lsinstalled-runnable-{}", std::process::id()));
        fs::create_dir(&d).unwrap();
        let runs = |mode| {
            let p = d.join(format!("{mode:o}"));
            fs::write(&p, "").unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
            runnable(&p)
        };
        // Group x but not owner x: the owner cannot run it, though "some x bit" would say so. Root can: the kernel lets
        // root run a file with any x bit (CI containers run as root).
        let root = rustix::process::geteuid().is_root();
        assert_eq!((runs(0o610), runs(0o605)), (root, root), "others may run it, its owner may not");
        assert!(runs(0o700) && runs(0o755) && !runs(0o644));
        assert!(!runnable(&d), "a directory");
        fs::remove_dir_all(&d).unwrap();
    }
}
