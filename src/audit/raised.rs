//! Programs that run with more rights than whoever starts them, wherever they are: setuid, setgid and file capabilities
//! outside `PATH` are what someone leaves to come back as root. Only `--deep` looks, as nothing but a look at every file tells:
//! `chmod u+s` moves no time of the directory.

use super::{Kind, Row, caps, check::Audit, mounts::mounts, programs::rights};
use crate::sys::prelude::*;
use crate::sys::{
    call, fs, io,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    thread,
};
use crate::{cmds::told, out, pkg};

/// Where the layers of containers and the snapshots are, each a whole system with its `su`: `*` is the name of one. A file that is
/// not inside one is told as any other.
const STORES: [&str; 12] = [
    "/.local/share/containers/storage/overlay/*/diff/",
    "/.local/share/containers/storage/overlay/*/merged/",
    "/var/lib/containers/storage/overlay/*/diff/",
    "/var/lib/containers/storage/overlay/*/merged/",
    "/var/lib/docker/overlay2/*/diff/",
    "/var/lib/docker/overlay2/*/merged/",
    "/var/lib/docker/rootfs/overlayfs/*/",
    "/var/lib/containerd/io.containerd.snapshotter.v1.overlayfs/snapshots/*/fs/",
    "/run/containerd/io.containerd.runtime.v2.task/*/",
    "/var/lib/machines/*/",
    "/.snapshots/*/snapshot/",
    "/.zfs/snapshot/*/",
];
/// How many directories there must be to share before the work is: one of them may hold nearly everything.
const SHARES: usize = 1000;

const NOT_A_DIRECTORY: i32 = 20;

/// What a search found.
#[derive(Default)]
pub struct Found {
    pub programs: Vec<PathBuf>,
    /// Directories that were looked into, and those and the files that this user cannot look at.
    pub seen: usize,
    pub shut: usize,
}

/// Adds to `a` those that no package brought and are not among its programs yet; `all` tells those of containers one by one.
/// Returns what to say of the search, and whether there was one.
pub fn audit(a: &mut Audit, all: bool) -> (String, bool) {
    let Some(m) = mounts() else {
        return (
            "; programs that run with more rights not looked for: /proc does not say what is mounted".into(),
            false,
        );
    };
    let found = search(m.starts, &m.points);
    let unowned = a.rows.iter().filter(|r| r.kind == Kind::Unowned);
    let known: Vec<PathBuf> = unowned.filter_map(|r| told(fs::canonicalize(&r.path))).collect();
    let mut stores: Vec<(String, usize)> = Vec::new();
    let mut paths: Vec<(PathBuf, String)> = Vec::new();
    for p in found.programs.into_iter().filter(|p| !known.contains(p)) {
        let text = p.display().to_string();
        match store(&text) {
            Some(at) if !all => match stores.iter_mut().find(|s| s.0 == at) {
                Some((_, n)) => *n += 1,
                None => stores.push((at.into(), 1)),
            },
            _ => paths.push((p, text)),
        }
    }
    let owners = pkg::owners(&paths.iter().map(|p| p.1.as_str()).collect::<Vec<_>>());
    let mut unsure = Vec::new();
    for ((file, path), owner) in paths.into_iter().zip(owners) {
        if owner.is_none() {
            let mut note = rights(&file).join("; ");
            if note.is_empty() {
                note = "ran with more rights when it was found, and cannot be looked at now".into();
            }
            a.rows.push(Row { kind: Kind::Unowned, path, package: None, note });
        } else if a.dpkg > 0 || !a.unmoded.is_empty() || caps::of(&file).is_some() {
            // Where the mode is recorded, a change of it is told as `altered`. Capabilities only rpm records, and not of every file.
            unsure.push(path);
        }
    }
    for (path, n) in stores {
        let note = format!("has {n} marked to run with more rights than whoever starts them: --all tells each");
        a.rows.push(Row { kind: Kind::Unowned, path, package: None, note });
    }
    let mut t = format!("; programs that run with more rights looked for in {} directories", found.seen);
    if !m.left.is_empty() {
        t = t + ", not in " + &m.left.join(" ");
    }
    if found.shut > 0 {
        t = format!("{t}, nor in {} that this user cannot look at", found.shut);
    }
    if !unsure.is_empty() {
        unsure.sort();
        t = t
            + "; of a package, which may not record whether they should: "
            + &unsure.iter().map(|p| out::name(p)).collect::<Vec<_>>().join(" ");
    }
    (t, true)
}

/// The place of containers or snapshots that the program at `p` is in, if it is inside one of them.
pub fn store(p: &str) -> Option<&str> {
    STORES.iter().find_map(|s| {
        let (place, inside) = s.split_once('*')?;
        // In any home, and in any disk.
        let at = p.find(place).filter(|at| *at == 0 || place.starts_with("/."))? + place.len();
        let name = p[at..].find('/')?;
        p[at + name..].starts_with(inside).then(|| &p[..at - 1])
    })
}

/// Looks under each of `starts`, and not where something else is mounted.
pub fn search(starts: Vec<PathBuf>, points: &[Vec<u8>]) -> Found {
    let (mut found, mut next) = (Found::default(), starts);
    // Level by level until there are enough to share.
    while !next.is_empty() && next.len() < SHARES {
        for d in core::mem::take(&mut next) {
            look(&d, points, &mut found, &mut next);
        }
    }
    let under = |i: usize| {
        let (mut found, mut next) = (Found::default(), vec![next[i].clone()]);
        while let Some(d) = next.pop() {
            look(&d, points, &mut found, &mut next);
        }
        let paths = found.programs.iter().flat_map(|p| [call::as_bytes(p), b"\0"].concat());
        [found.seen, found.shut].iter().flat_map(|n| n.to_ne_bytes()).chain(paths).collect()
    };
    for b in thread::split(next.len(), &under) {
        let (counts, paths) = b.split_at(2 * size_of::<usize>());
        let n = counts.as_chunks().0;
        found.seen += usize::from_ne_bytes(n[0]);
        found.shut += usize::from_ne_bytes(n[1]);
        // Each ends in a NUL, and after the last there is nothing.
        found.programs.extend(paths.split(|&c| c == 0).filter(|p| !p.is_empty()).map(|p| call::as_path(p).to_owned()));
    }
    found
}

/// Looks into the directory `d`: its programs with more rights go to `found`, and its directories to `next`.
fn look(d: &Path, points: &[Vec<u8>], found: &mut Found, next: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(d) {
        Ok(e) => e,
        // Removed meanwhile.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return,
        // A container has files mounted one by one: `/etc/hosts`, or a program.
        Err(e) if e.raw_os_error() == Some(NOT_A_DIRECTORY) => {
            file(d.to_owned(), found);
            return;
        }
        Err(_) => {
            found.shut += 1;
            return;
        }
    };
    found.seen += 1;
    let mut cut = false;
    for e in entries {
        let Ok(e) = e else {
            cut = true;
            continue;
        };
        let Ok(kind) = e.file_type() else {
            cut = true;
            continue;
        };
        let p = e.path();
        if kind.is_dir() {
            if !points.iter().any(|m| m == call::as_bytes(&p)) {
                next.push(p);
            }
        } else if kind.is_file() {
            file(p, found);
        }
    }
    found.shut += usize::from(cut);
}

/// Adds `p` to `found` if the kernel starts it with more than whoever asks has, or would on another mount.
fn file(p: PathBuf, found: &mut Found) {
    match fs::symlink_metadata(&p) {
        Ok(m) => {
            let mode = m.permissions().mode();
            // A group that may not run it has another meaning: a lock.
            let marked = mode & 0o4000 != 0 || mode & 0o2010 == 0o2010;
            if m.is_file() && mode & 0o111 != 0 && (marked || caps::of(&p).is_some()) {
                found.programs.push(p);
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        // As one with a path longer than the kernel takes.
        Err(_) => found.shut += 1,
    }
}
