//! `--root DIR`: from `enter` on, every path is one of the system in DIR, an image or a disk, as for a process that had it as its
//! root. The kernel does it (`openat2`): a link of that system, to `/etc` or to `../..`, leads to what it has there and never out.
//! Nothing can be written then.
#![allow(unsafe_code)]

use super::{
    call::{self, Res, again, nr, path, syscall},
    fs::File,
    io::{Error, ErrorKind},
    limits,
    path::Path,
    stat::Stat,
    sync::OnceLock,
};
use alloc::{borrow::ToOwned as _, format, string::String};
use core::sync::atomic::{AtomicI32, Ordering::Relaxed};

const DIRECTORY: i32 = 0o200000;
/// Only its place: enough to ask about a file, and allowed for one that cannot be read.
const PLACE: i32 = 0o10_000_000;
const NOT_KNOWN: i32 = 38;
const NOT_ALLOWED: i32 = 1;
pub(super) const READ_ONLY: Error = Error::Os(30);

/// The most read of one file at once. A list of packages takes a few megabytes, and one of a stranger's could take all the memory.
pub(super) const MOST: u64 = 256 << 20;

/// The directory, open; less than 0 without one.
static ROOT: AtomicI32 = AtomicI32::new(-1);
static DIR: OnceLock<String> = OnceLock::new();

/// Takes `dir` as the root, for an `audit` or for less, or says why not.
pub fn enter(dir: &str, audit: bool) -> Result<(), String> {
    let fd = call::open(Path::new(dir), PLACE | DIRECTORY, 0).map_err(|e| match e.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => format!("no such directory: {dir}"),
        ErrorKind::PermissionDenied => format!("this user cannot go into {dir}"),
        _ => format!("{dir}: {e}"),
    })?;
    match beneath(fd, Path::new("/"), PLACE) {
        Ok(f) => call::close(f),
        Err(Error::Os(NOT_KNOWN | NOT_ALLOWED)) => {
            return Err("--root needs openat2, which this kernel (before Linux 5.6) or a sandbox does not allow".into());
        }
        Err(e) => return Err(format!("{dir}: {e}")),
    }
    // Without it nothing could be read, nor known of the capabilities of a program.
    let same = |s: Stat| call::fstat(fd).is_ok_and(|r| (r.dev, r.ino) == (s.dev, s.ino));
    if !call::stat(Path::new(&own(fd)), true).is_ok_and(same) {
        return Err("--root needs /proc of this machine, which is not there".into());
    }
    limits::set(audit).map_err(|e| format!("--root cannot limit what it may cost: {e}"))?;
    DIR.get_or_init(|| dir.to_owned());
    ROOT.store(fd, Relaxed);
    Ok(())
}

/// What `enter` was given.
pub fn dir() -> Option<&'static str> {
    DIR.get().map(|d| &d[..])
}

/// `f`, with paths of this machine: what is asked of the kernel that runs this, and not of the system looked at.
pub fn outside<T>(f: impl FnOnce() -> T) -> T {
    let root = ROOT.swap(-1, Relaxed);
    let r = f();
    ROOT.store(root, Relaxed);
    r
}

pub(super) fn inside() -> Option<i32> {
    Some(ROOT.load(Relaxed)).filter(|r| *r >= 0)
}

/// The place of `p`, or of the link that it is, inside `root`.
pub(super) fn place(root: i32, p: &Path, follow: bool) -> Res<File> {
    beneath(root, p, PLACE | if follow { 0 } else { call::NOFOLLOW }).map(File)
}

/// Opens `p` with `root` as its root.
pub(super) fn beneath(root: i32, p: &Path, flags: i32) -> Res<i32> {
    const IN_ROOT: u64 = 0x10;
    /// Something was moved while the kernel went up a `..`: it could not tell whether that led out.
    const MOVED: Error = Error::Os(11);
    // `struct open_how`: how to open it, the mode of a new file, and how to follow the path.
    let how = [u64::from(flags.cast_unsigned()), 0, IN_ROOT];
    let (at, size) = (how.as_ptr() as usize, size_of_val(&how));
    // SAFETY: a text ended by a NUL, and `how` with its size, both alive for the call.
    let ask = || path(p, |p| again(|| unsafe { syscall(nr::OPENAT2, [root as usize, p, at, size, 0, 0]) }));
    let mut r = ask();
    for _ in 0..100 {
        if r != Err(MOVED) {
            break;
        }
        r = ask();
    }
    r.map(|fd| fd as i32)
}

/// Opens the file or directory `p` to read it, and nothing else: what a stranger's system has in the place of a file may be a pipe that
/// nobody writes to, or a device that does something when it is opened.
pub(super) fn open(root: i32, p: &Path, flags: i32) -> Res<File> {
    let at = place(root, p, flags & call::NOFOLLOW == 0)?;
    match call::fstat(at.0)?.mode >> 12 {
        4 => {}
        _ if flags & DIRECTORY != 0 => return Err(Error::Os(20)),
        0o10 => {}
        0o12 => return Err(Error::Os(40)),
        _ => return Err(ErrorKind::InvalidData.into()),
    }
    // What was just looked at, and not what may have its name by now.
    call::open(Path::new(&own(at.0)), flags & !call::NOFOLLOW, 0).map(File)
}

/// A path of this machine to what is open at `fd`.
pub(super) fn own(fd: i32) -> String {
    format!("/proc/self/fd/{fd}")
}

/// Whether what is at `p` can be run by some user, or gone into by this one if it is a directory: who runs it in that system is not
/// who asks here.
pub(super) fn may_run(root: i32, p: &Path) -> Res<()> {
    const DENIED: Error = Error::Os(13);
    let m = call::fstat(place(root, p, true)?.0)?;
    if m.mode >> 12 == 4 {
        return place(root, &p.join("."), true).map(drop);
    }
    if m.mode & 0o111 == 0 { Err(DENIED) } else { Ok(()) }
}

/// The environment there: that of a system just started, and the language of who asks here.
pub(super) fn var(name: &str) -> Result<&'static str, bool> {
    match name {
        "PATH" => Ok("/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"),
        "HOME" => Ok("/root"),
        "XDG_DATA_DIRS" => Ok("/usr/local/share:/usr/share:/var/lib/flatpak/exports/share:/var/lib/snapd/desktop"),
        _ => Err(name.starts_with("LANG") || name.starts_with("LC_")),
    }
}
