//! The commands mode: every executable in `PATH`, once each, by name.
//!
//! A scan stats every entry of every `PATH` directory (3400 on a desktop Arch, 8 ms). The names are kept in
//! `$XDG_CACHE_HOME/lanza/cmds` with the stamp of each directory: adding, removing or renaming a program moves its
//! directory's mtime, and a package upgrade renames. What a stamp cannot see is a file changing mode in place, so the
//! entries that failed the test (not executable, dangling links) are kept apart and tested again on every start.
//! `which` checks the one program asked about, so what lanza reports as installed is never stale.

use std::{collections::HashSet, env, fmt::Write, fs, os::unix::fs::PermissionsExt, path::Path};

const MAGIC: &str = "lanza-cmds 1";
const SEP: char = '\x1f';

/// The directories of `PATH` in order, each once: session scripts often prepend the same ones again.
pub fn path_dirs() -> Vec<String> {
    let path = env::var("PATH").unwrap_or_default();
    let mut seen = HashSet::new();
    path.split(':').filter(|d| !d.is_empty() && seen.insert(*d)).map(str::to_owned).collect()
}

/// An executable file, following links: /usr/bin is full of them.
fn runnable(p: &Path) -> bool {
    fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// What a scan saw: names that run, and the paths of the entries that did not, to test again later.
#[derive(Default, Debug, PartialEq)]
struct Found {
    names: Vec<String>,
    rejected: Vec<String>,
}

fn scan_dirs(dirs: &[String]) -> Found {
    let mut f = Found::default();
    let mut seen = HashSet::new();
    for dir in dirs {
        let Ok(rd) = fs::read_dir(dir) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if seen.contains(&name) {
                continue;
            }
            // Directories never turn into programs without a rename, which the stamp sees.
            if runnable(&e.path()) {
                seen.insert(name.clone());
                f.names.push(name);
            } else if !e.file_type().is_ok_and(|t| t.is_dir()) {
                f.rejected.push(format!("{dir}/{name}"));
            }
        }
    }
    f
}

fn render(dirs: &[String], f: &Found) -> Option<String> {
    let all = dirs.iter().chain(&f.names).chain(&f.rejected);
    if all.clone().any(|s| s.contains([SEP, '\n', '\r'])) {
        return None;
    }
    let mut t = format!("{MAGIC}\n{}\n", dirs.join(":"));
    for d in dirs {
        let _ = writeln!(t, "D{SEP}{d}{SEP}{}", crate::cache::stamp(Path::new(d)));
    }
    for n in &f.names {
        let _ = writeln!(t, "X{SEP}{n}");
    }
    for r in &f.rejected {
        let _ = writeln!(t, "N{SEP}{r}");
    }
    Some(t + "E\n")
}

/// The names in a cache for `dirs`, with the rejected entries that pass now added; `None` when any stamp moved.
fn parse(
    text: &str,
    dirs: &[String],
    stamp: impl Fn(&str) -> String,
    ok: impl Fn(&str) -> bool,
) -> Option<Vec<String>> {
    let mut lines = text.lines();
    if lines.next()? != MAGIC || lines.next()? != dirs.join(":") {
        return None;
    }
    let mut names = Vec::new();
    for line in lines {
        match line.split(SEP).collect::<Vec<_>>()[..] {
            ["E"] => return Some(names),
            ["D", d, s] if stamp(d) == s => {}
            ["X", n] => names.push(n.to_owned()),
            ["N", p] if ok(p) => names.extend(p.rsplit_once('/').map(|(_, n)| n.to_owned())),
            ["N", _] => {}
            _ => return None,
        }
    }
    None
}

/// Every program name in `PATH`, once each, sorted.
pub fn scan() -> Vec<String> {
    let dirs = path_dirs();
    let cached = crate::cache::path("cmds")
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| parse(&t, &dirs, |d| crate::cache::stamp(Path::new(d)), |p| runnable(Path::new(p))));
    let mut v = cached.unwrap_or_else(|| {
        let f = scan_dirs(&dirs);
        if let Some(t) = render(&dirs, &f) {
            crate::cache::save("cmds", t.as_bytes());
        }
        f.names
    });
    v.sort_unstable();
    v.dedup();
    v
}

/// Where `prog` runs from: itself when it holds a `/`, else the first `PATH` directory that has it; the `TryExec`
/// test and the answer to "is it installed".
pub fn which(prog: &str) -> Option<String> {
    if prog.contains('/') {
        return runnable(prog.as_ref()).then(|| prog.to_owned());
    }
    path_dirs().into_iter().map(|d| format!("{d}/{prog}")).find(|p| runnable(Path::new(p)))
}

pub fn exists(prog: &str) -> bool {
    which(prog).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_holds_until_a_directory_moves_and_retests_rejects() {
        let dirs = vec!["/a".to_owned(), "/b".to_owned()];
        let f = Found { names: vec!["ls".into(), "vim".into()], rejected: vec!["/b/script".into()] };
        let t = render(&dirs, &f).unwrap();
        let st = |d: &str| crate::cache::stamp(Path::new(d));
        assert_eq!(parse(&t, &dirs, st, |_| false).unwrap(), ["ls", "vim"]);
        assert_eq!(parse(&t, &dirs, st, |p| p == "/b/script").unwrap(), ["ls", "vim", "script"], "chmod +x shows");
        assert!(parse(&t, &dirs, |_| "1.2.3.4".into(), |_| false).is_none(), "a directory changed");
        assert!(parse(&t, &dirs[..1], st, |_| false).is_none(), "PATH changed");
        assert!(parse(&t[..t.len() - 2], &dirs, st, |_| false).is_none(), "cut short");
    }

    #[test]
    fn scans_executables_once_and_keeps_the_rest_to_retest() {
        let base = env::temp_dir().join(format!("lanza-cmds-{}", std::process::id()));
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
        assert_eq!(f.names, ["run"]);
        assert_eq!(f.rejected, [format!("{}/data", dirs[0])]);
        fs::remove_dir_all(&base).unwrap();
    }
}
