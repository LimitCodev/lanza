//! The files that the places of `places.rs` lead to.

use crate::cmds::told;
use crate::state::content::{by_content, named};
use crate::sys::prelude::*;
use crate::sys::{call, fs, io::ErrorKind, path::Path};

/// The paths under `root` that `patterns` are of, for whoever has `home`. A directory that cannot be listed is one.
pub fn paths(root: &str, home: Option<&str>, patterns: &str) -> Vec<String> {
    let mut all = Vec::new();
    for p in patterns.split_whitespace() {
        let (start, rest) = match (p.strip_prefix('~'), p.strip_prefix("$RUN")) {
            (Some(rest), _) => match home {
                Some(h) => (h.to_owned(), rest),
                None => continue,
            },
            (_, Some(rest)) => (format!("{root}/run/user/{}", if by_content() { 0 } else { call::geteuid() }), rest),
            _ => (root.to_owned(), p),
        };
        let mut found = vec![start];
        for part in rest.split('/').skip(1) {
            found = match part.split_once('*') {
                None => found.iter().map(|d| format!("{d}/{part}")).collect(),
                Some((a, z)) => {
                    // A shell and cron pass over hidden names; what reads a directory by the end of each name does not.
                    let seen = |n: &String| a.starts_with('.') || !z.is_empty() || !n.starts_with('.');
                    let fits =
                        |n: &String| seen(n) && n.len() >= a.len() + z.len() && n.starts_with(a) && n.ends_with(z);
                    let names = |d: &String| match list(d) {
                        Some(names) => names.into_iter().filter(fits).map(|n| format!("{d}/{n}")).collect(),
                        None => vec![d.clone()],
                    };
                    found.iter().flat_map(names).collect()
                }
            };
        }
        all.extend(found);
    }
    all.sort();
    all.dedup();
    all
}

/// The names in `dir`, one that is not text with a mark in place of what is not; nothing when there is no such directory. `None` when this user cannot list it.
pub fn list(dir: &str) -> Option<Vec<String>> {
    let entries = match fs::read_dir(dir) {
        Err(e) if e.kind() == ErrorKind::PermissionDenied => return None,
        r => told(r),
    };
    let names = entries.into_iter().flatten().filter_map(told);
    Some(names.map(|e| named(Path::new(&e.file_name()))).collect())
}
