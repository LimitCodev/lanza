//! The programs in the directories of `PATH`: those no package owns, and those that do not run. Every file that can be run
//! is looked at, also one that another of its name hides or whose name is not text.

use super::{Kind, Row, check::Audit};
use crate::sys::prelude::*;
use crate::sys::{
    collections::HashSet,
    fs,
    io::ErrorKind,
    os::unix::fs::{MetadataExt as _, PermissionsExt as _},
    path::PathBuf,
};
use crate::{cmds, pkg, why};

pub fn audit(a: &mut Audit) {
    let mut paths = Vec::new();
    let mut seen = HashSet::new();
    for d in cmds::path_dirs() {
        // On a merged `/usr`, `/bin` and `/usr/bin` are one.
        if fs::metadata(d).is_ok_and(|m| !seen.insert((m.dev(), m.ino()))) {
            continue;
        }
        match fs::read_dir(d) {
            Ok(entries) => {
                for e in entries {
                    match e {
                        Ok(e) if cmds::runnable(&e.path()) => paths.push(e.path()),
                        Ok(_) => {}
                        Err(_) => a.whole = false,
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                let note = "this user cannot see what programs it has".into();
                a.rows.push(Row { kind: Kind::Unread, path: d.clone(), package: None, note });
            }
            Err(_) => {}
        }
    }
    let texts: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
    let owners = pkg::owners(&texts.iter().map(String::as_str).collect::<Vec<_>>());
    for ((file, path), owner) in paths.iter().zip(&texts).zip(owners) {
        if let Some(why) = why::broken(path) {
            let note = format!("there, but {why}");
            a.rows.push(Row { kind: Kind::Noexec, path: path.clone(), package: owner.clone(), note });
        }
        if owner.is_none() {
            a.rows.push(Row { kind: Kind::Unowned, path: path.clone(), package: None, note: beside(file, path) });
        }
    }
}

/// What to know of a program that is nobody's: whether it runs as another user, who can write to it, and which one it
/// hides or is hidden by.
fn beside(file: &PathBuf, path: &str) -> String {
    let mut notes = Vec::new();
    if let Ok(m) = fs::metadata(file) {
        let mode = m.permissions().mode();
        for (bit, who, id) in [(0o4000, "user", m.uid()), (0o2000, "group", m.gid())] {
            if mode & bit != 0 {
                notes.push(format!("runs as {who} {id} whoever starts it"));
            }
        }
        if mode & 0o002 != 0 {
            notes.push("anyone can write to it".into());
        }
    }
    let name = path.rsplit('/').next().unwrap_or_default();
    let copies: Vec<String> = cmds::copies(name, cmds::path_dirs()).into_iter().filter(|c| c.1).map(|c| c.0).collect();
    match copies.split_first() {
        Some((first, rest)) if first == path && !rest.is_empty() => notes.push(format!("hides {}", rest.join(" "))),
        Some((first, _)) if first != path => notes.push(format!("hidden by {first}")),
        _ => {}
    }
    notes.join("; ")
}
