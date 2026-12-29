//! The programs in the directories of `PATH`: those no package owns, and those that do not run. Every file that can be run
//! is looked at.

use super::{
    Kind, Row, caps,
    check::Audit,
    dirs::{NOBODY, strangers},
};
use crate::sys::prelude::*;
use crate::sys::{
    call, fs,
    os::unix::fs::{FileExt as _, MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _},
    path::Path,
};
use crate::{cmds, out, pkg, why};

pub fn audit(a: &mut Audit) {
    let cmds::Files { mut paths, shut, cut } = cmds::every(cmds::path_dirs());
    paths.retain(|p| cmds::runnable(p));
    a.whole &= cut.is_none();
    for path in shut {
        let note = "this user cannot see what programs it has".into();
        a.rows.push(Row { kind: Kind::Unread, path, package: None, note });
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

/// Why the kernel starts `file` as whoever asks, though its mode says as its owner.
fn refused(file: &Path) -> Option<&'static str> {
    let mut head = [0; 2];
    // It may be another file by now, and a pipe would never answer.
    let read =
        fs::File::options().read(true).custom_flags(call::NONBLOCK).open(file).and_then(|f| f.read_at(&mut head, 0));
    if read.is_ok() && head == *b"#!" {
        return Some("the kernel does not do for a script");
    }
    call::mounted(file, call::NOSUID).then_some("its mount does not allow")
}

/// What the mark of setuid or setgid does: nothing for a user that has no number in this container.
fn marked(who: &str, id: u32, known: bool, refused: Option<&str>) -> String {
    match refused {
        _ if !known => format!("marked to run as a {who} that is not known here, which the kernel does not do"),
        None => format!("runs as {who} {id} whoever starts it"),
        Some(why) => format!("marked to run as {who} {id}, which {why}"),
    }
}

/// What `file` gives to whoever starts it, or lets anyone do to it.
pub fn rights(file: &Path) -> Vec<String> {
    let mut notes = Vec::new();
    if let Ok(m) = fs::metadata(file) {
        let mode = m.permissions().mode();
        for (bit, who, id) in [(0o4000, "user", m.uid()), (0o2000, "group", m.gid())] {
            if mode & bit != 0 {
                let known = id != NOBODY || strangers(Path::new("/")).is_none();
                notes.push(marked(who, id, known, refused(file)));
            }
        }
        if let Some((powers, whose)) = caps::of(file) {
            notes.push(match refused(file) {
                None => format!("runs with {powers} whoever starts it{whose}"),
                Some(why) => format!("marked to run with {powers}{whose}, which {why}"),
            });
        }
        if mode & 0o002 != 0 {
            notes.push("anyone can write to it".into());
        }
    }
    notes
}

/// What to know of a program that is nobody's: whether it runs as another user or with powers of root, who can write to it, and
/// which one it hides or is hidden by.
pub fn beside(file: &Path, path: &str) -> String {
    let mut notes = rights(file);
    let name = path.rsplit('/').next().unwrap_or_default();
    let copies: Vec<String> = cmds::copies(name, cmds::path_dirs()).into_iter().filter(|c| c.1).map(|c| c.0).collect();
    // The same directory under another name, as Fedora's `/usr/local/sbin`, hides nothing.
    let dir = |p: &str| fs::metadata(p.rsplit_once('/')?.0).ok().map(|m| (m.dev(), m.ino()));
    let own = |first: &str| first == path || dir(first).is_some_and(|d| dir(path) == Some(d));
    let names = |all: &[String]| all.iter().map(|c| out::name(c)).collect::<Vec<_>>().join(" ");
    match copies.split_first() {
        Some((first, rest)) if own(first) && !rest.is_empty() => notes.push(format!("hides {}", names(rest))),
        Some((first, _)) if !own(first) => notes.push(format!("hidden by {}", out::name(first))),
        _ => {}
    }
    notes.join("; ")
}

#[cfg(test)]
#[test]
fn whom_a_marked_program_runs_as() {
    assert_eq!(marked("user", 0, true, None), "runs as user 0 whoever starts it");
    assert_eq!(marked("group", 5, true, Some("x")), "marked to run as group 5, which x");
    let unknown = "marked to run as a user that is not known here, which the kernel does not do";
    assert_eq!(marked("user", 65534, false, None), unknown);
}
