//! Where on this machine a program could be, by what is mounted: disks, and not what the kernel makes up, nor what is on
//! another machine, which can make whoever asks wait for ever.

use crate::sys::prelude::*;
use crate::sys::{
    call, fs,
    path::{Path, PathBuf},
    root,
};

/// What a search of everything has to know.
#[derive(Default)]
pub struct Mounts {
    /// Where to begin: each file system once, though it is mounted in several places.
    pub starts: Vec<PathBuf>,
    /// Every place where something is mounted: a search of what is around it stops there.
    pub points: Vec<Vec<u8>>,
    /// What is not looked at and could have programs, with its type.
    pub left: Vec<String>,
}

/// They keep files of this machine without a disk of their own.
const KEPT: [&str; 9] = ["aufs", "devtmpfs", "ecryptfs", "overlay", "ramfs", "tmpfs", "ubifs", "virtiofs", "zfs"];
/// No file in them gives rights: made by the kernel, or FAT, which has no place for such a mark. Any type that is not known here is told.
const NEVER: [&str; 27] = [
    "autofs",
    "binder",
    "binfmt_misc",
    "bpf",
    "cgroup",
    "cgroup2",
    "configfs",
    "debugfs",
    "devpts",
    "efivarfs",
    "exfat",
    "fusectl",
    "hugetlbfs",
    "mqueue",
    "msdos",
    "nfsd",
    "nsfs",
    "proc",
    "pstore",
    "resctrl",
    "rpc_pipefs",
    "securityfs",
    "selinuxfs",
    "smackfs",
    "sysfs",
    "tracefs",
    "vfat",
];

struct Mount<'a> {
    id: &'a [u8],
    parent: &'a [u8],
    device: &'a [u8],
    /// What of the device is mounted, and where.
    part: PathBuf,
    point: PathBuf,
    kind: String,
}

/// `None` where the kernel does not say what is mounted.
pub fn mounts() -> Option<Mounts> {
    if root::dir().is_some() {
        // All of it, whatever it is on; only what a kernel makes up is left out, if one is running there.
        let made = ["/proc", "/sys"].into_iter().filter(|p| call::made_up(Path::new(p)));
        let points = made.map(|p| p.as_bytes().to_vec()).collect();
        return Some(Mounts { starts: vec!["/".into()], points, left: Vec::new() });
    }
    let types = fs::read("/proc/filesystems").unwrap_or_default();
    let m = read(&fs::read("/proc/self/mountinfo").ok()?, &String::from_utf8_lossy(&types));
    (!m.starts.is_empty()).then_some(m)
}

/// Out of the kernel's list of mounts (<https://man7.org/linux/man-pages/man5/proc_pid_mountinfo.5.html>) and that of the types it knows.
pub fn read(list: &[u8], types: &str) -> Mounts {
    let all: Vec<Mount> = list.split(|&c| c == b'\n').filter_map(mount).collect();
    let seen: Vec<&Mount> = all.iter().filter(|m| !hidden(m, &all)).collect();
    let mut m = Mounts::default();
    let mut searched = Vec::new();
    for s in &seen {
        let kind = s.kind.as_str();
        let disk = kind != "fuseblk" && types.lines().any(|t| t.strip_prefix('\t') == Some(kind));
        // The system itself, whatever it is on.
        if call::as_bytes(&s.point) == b"/" || KEPT.contains(&kind) || disk && !NEVER.contains(&kind) {
            searched.push(*s);
        } else if !NEVER.contains(&kind) {
            m.left.push(format!("{} ({kind})", s.point.display()));
        }
    }
    // The widest first: the others may be parts of it.
    let mut kept: Vec<&Mount> = Vec::new();
    let wide = |s: &Mount| call::as_bytes(&s.part).len();
    while let Some(i) = (0..searched.len()).min_by_key(|i| wide(searched[*i])) {
        let s = searched.remove(i);
        if !kept.iter().any(|k| reached(s, k, &seen)) {
            kept.push(s);
        }
    }
    m.starts = kept.iter().map(|k| k.point.clone()).collect();
    m.points = seen.iter().map(|s| call::as_bytes(&s.point).to_vec()).collect();
    m
}

fn mount(l: &[u8]) -> Option<Mount<'_>> {
    let f: Vec<&[u8]> = l.split(|&c| c == b' ').collect();
    // After six there may be more, until a hyphen.
    let end = f.iter().skip(6).position(|f| *f == b"-")?;
    let path = |b| call::as_path(&plain(b)).to_owned();
    let kind = String::from_utf8_lossy(f.get(7 + end)?).into_owned();
    Some(Mount { id: f[0], parent: f[1], device: f[2], part: path(f[3]), point: path(f[4]), kind })
}

/// Whether `p` is `base` or under it.
fn under(p: &Path, base: &Path) -> bool {
    p.strip_prefix(base).is_ok()
}

/// Whether another is mounted over `m`, or over a directory that leads to it.
fn hidden(m: &Mount, all: &[Mount]) -> bool {
    if all.iter().any(|n| n.parent == m.id && n.point == m.point) {
        return true;
    }
    let mut at = m;
    // No more steps than mounts, whatever the list says.
    for _ in all {
        if all.iter().any(|n| n.parent == at.parent && n.point != at.point && under(&at.point, &n.point)) {
            return true;
        }
        let Some(up) = all.iter().find(|n| n.id == at.parent) else { break };
        at = up;
    }
    false
}

/// Whether a search from `k` sees all that `m` has: the same files, and nothing mounted on the way to them or among them.
fn reached(m: &Mount, k: &Mount, seen: &[&Mount]) -> bool {
    let Some(rest) = (m.device == k.device).then(|| m.part.strip_prefix(&k.part).ok()).flatten() else { return false };
    let there = if call::as_bytes(rest).is_empty() { k.point.clone() } else { k.point.join(rest) };
    !seen
        .iter()
        .any(|n| n.id != k.id && under(&n.point, &k.point) && (under(&there, &n.point) || under(&n.point, &there)))
}

/// A path as it is: the kernel writes a space, a tab, a line's end and a backslash as `\040` and so on.
fn plain(b: &[u8]) -> Vec<u8> {
    let (mut o, mut b) = (Vec::with_capacity(b.len()), b);
    while let [c, rest @ ..] = b {
        let code = rest.first_chunk::<3>().filter(|d| *c == b'\\' && d.iter().all(|d| (b'0'..=b'7').contains(d)));
        if let Some(d) = code {
            o.push(d.iter().fold(0u8, |n, d| n << 3 | (d - b'0')));
            b = &rest[3..];
        } else {
            o.push(*c);
            b = rest;
        }
    }
    o
}
