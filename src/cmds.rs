//! The commands mode: every executable in `PATH`, once each, by name.

use std::{collections::HashSet, env, fs, os::unix::fs::PermissionsExt};

/// The directories of `PATH` in order, each once: session scripts often prepend the same ones again.
pub fn path_dirs() -> Vec<String> {
    let path = env::var("PATH").unwrap_or_default();
    let mut seen = HashSet::new();
    path.split(':').filter(|d| !d.is_empty() && seen.insert(*d)).map(str::to_owned).collect()
}

pub fn scan() -> Vec<String> {
    let mut seen = HashSet::new();
    for dir in path_dirs() {
        let Ok(rd) = fs::read_dir(dir) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if seen.contains(&name) {
                continue;
            }
            // metadata() follows links: /usr/bin is full of them.
            if fs::metadata(e.path()).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0) {
                seen.insert(name);
            }
        }
    }
    let mut v: Vec<String> = seen.into_iter().collect();
    v.sort_unstable();
    v
}

/// Whether `prog` (a path, or a name looked up in `PATH`) is an executable file: the `TryExec` test.
pub fn exists(prog: &str) -> bool {
    let ok = |p: &std::path::Path| fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    if prog.contains('/') {
        return ok(prog.as_ref());
    }
    path_dirs().iter().any(|d| ok(&std::path::Path::new(d).join(prog)))
}
