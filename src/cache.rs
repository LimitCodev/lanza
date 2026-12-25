//! What the caches under `$XDG_CACHE_HOME` share: where they live, how a file's state is told apart, and reads and writes
//! that another user's file cannot turn against this one. Each cache checks its own stamps on load; any mismatch means
//! scanning again, never stale data.

use std::{
    fs,
    io::{self, Read as _, Write as _},
    os::unix::fs::{DirBuilderExt as _, MetadataExt, OpenOptionsExt as _},
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// The most a cache may hold; the largest known, 300 000 programs, takes 6 MB.
const MAX: u64 = 64 << 20;

/// `$XDG_CACHE_HOME/<name>`, or `~/.cache/<name>`; `name` starts with the program's own directory.
pub fn path(name: &str) -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
        Some(v) => PathBuf::from(v),
        None => PathBuf::from(std::env::var_os("HOME")?).join(".cache"),
    };
    Some(base.join(name))
}

/// What identifies the state of a file or directory: inode, ctime in ns and size; `-` when it does not exist. ctime
/// moves with every change, the ones of mtime included, and unlike mtime nothing can set it back: tar, rsync and
/// `cp -p` do that to mtime, and chmod never moves it.
///
/// Take it before reading what it stands for: a change during the read then moves it.
pub fn stamp(p: &Path) -> String {
    fs::metadata(p).map_or_else(|_| "-".into(), |m| format!("{}.{}.{}.{}", m.ino(), m.ctime(), m.ctime_nsec(), m.len()))
}

/// The time, for `fresh`. Read once per scan, before its stamps: where the kernel has no fast clock a reading costs 2 us,
/// and a start checks a hundred stamps.
pub fn now() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default()
}

/// Whether `stamp`, taken after `began`, saw a change so recent that another could leave the same stamp: the kernel's
/// clock for files ticks every few ms, and some file systems keep whole seconds. Nothing may be saved under it.
pub fn fresh(stamp: &str, began: Duration) -> bool {
    let mut f = stamp.split('.').skip(1).map_while(|n| n.parse().ok());
    let (Some(s), Some(ns)) = (f.next(), f.next()) else { return false };
    let margin = Duration::from_millis(if ns == 0 { 2000 } else { 20 });
    Duration::new(s, ns as u32) + margin > began
}

/// Opens `p` when it is a regular file of at most `max` bytes. Without blocking: opening a FIFO nobody writes to would
/// wait for ever, and `/dev/zero` never ends.
fn open(p: &Path, max: u64) -> io::Result<(fs::File, fs::Metadata)> {
    let flags = rustix::fs::OFlags::NONBLOCK.bits() as i32;
    let f = fs::File::options().read(true).custom_flags(flags).open(p)?;
    let m = f.metadata()?;
    if m.is_file() && m.len() <= max { Ok((f, m)) } else { Err(io::ErrorKind::InvalidData.into()) }
}

fn read(f: fs::File, m: &fs::Metadata, max: u64) -> io::Result<Vec<u8>> {
    let mut b = Vec::with_capacity(m.len() as usize + 1);
    f.take(max).read_to_end(&mut b)?;
    Ok(b)
}

/// The text of `p`, a file anyone may have written, when it is a regular one of at most `max` bytes.
pub fn text(p: &Path, max: u64) -> Option<String> {
    let (f, m) = open(p, max).ok()?;
    String::from_utf8(read(f, &m, max).ok()?).ok()
}

/// The bytes of `p`, a file of this program's own: a cache, the launcher's history. Only when this user or root wrote it
/// and nobody else can: its stamps prove nothing against another user, who can read them too.
pub fn own(p: &Path) -> Option<Vec<u8>> {
    let (f, m) = open(p, MAX).ok()?;
    let trusted = (m.uid() == 0 || m.uid() == rustix::process::geteuid().as_raw()) && m.mode() & 0o022 == 0;
    trusted.then(|| read(f, &m, MAX).ok())?
}

/// The text of the cache `name`, or nothing.
pub fn load(name: &str) -> Option<String> {
    String::from_utf8(own(&path(name)?)?).ok()
}

/// Writes the cache `name`. A failure only means the next start scans again.
pub fn save(name: &str, bytes: &[u8]) {
    if let Some(p) = path(name) {
        let _ = replace(&p, bytes);
    }
}

/// The most a process waits for another that makes the same cache: many times what it takes, and no more than a caller
/// would forgive when that one is stopped.
const TURN: Duration = Duration::from_secs(1);

/// Waits while another process makes the cache `name`; the caller then loads it again, and makes it if it still must. For
/// the many calls agents start at once after an upgrade, which would each do the same work. The turn lasts until the
/// file returned is dropped; the kernel ends it when the process dies. `None`, where there is no place for a cache or the
/// wait took too long, means going on without: the answer never depends on the turn.
pub fn turn(name: &str) -> Option<fs::File> {
    use rustix::fs::{FlockOperation as Op, OFlags, flock};
    let p = path(name)?.with_extension("lock");
    private_dir(&p).ok()?;
    let flags = (OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32;
    let f =
        fs::File::options().write(true).create(true).truncate(false).mode(0o600).custom_flags(flags).open(p).ok()?;
    if flock(&f, Op::NonBlockingLockExclusive).is_ok() {
        return Some(f);
    }
    // Shared from here: when the maker is done all go on at once.
    let (start, mut nap) = (Instant::now(), 1);
    while start.elapsed() < TURN {
        match flock(&f, Op::NonBlockingLockShared) {
            Ok(()) => return Some(f),
            Err(rustix::io::Errno::WOULDBLOCK) => sleep(Duration::from_millis(nap)),
            Err(_) => return None,
        }
        nap = (nap * 2).min(16);
    }
    None
}

/// Makes the directory of `p`, for this user alone, and fails when it is another's.
fn private_dir(p: &Path) -> io::Result<()> {
    let dir = p.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    let mine = fs::metadata(dir)?.uid() == rustix::process::geteuid().as_raw();
    if mine { Ok(()) } else { Err(io::ErrorKind::PermissionDenied.into()) }
}

/// Writes `p` through a temporary file and a rename, so a reader sees the old file or the new one, never half of one.
/// Readable by this user alone: it tells what is installed and what was launched. The temporary file must not exist, so
/// a link planted under its name is not followed, and in another user's directory (root with `HOME` kept by sudo)
/// nothing is written.
pub fn replace(p: &Path, bytes: &[u8]) -> io::Result<()> {
    private_dir(p)?;
    // The time too: containers that share a cache directory have the same process ids.
    let tmp = p.with_extension(format!("tmp{}.{}", std::process::id(), now().as_nanos()));
    let mut f = fs::File::options().write(true).create_new(true).mode(0o600).open(&tmp)?;
    let done = f.write_all(bytes).and_then(|()| fs::rename(&tmp, p));
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;

    #[test]
    fn a_stamp_moves_with_what_mtime_hides_and_says_when_it_is_too_fresh() {
        let p = std::env::temp_dir().join(format!("lsinstalled-stamp-{}", std::process::id()));
        fs::write(&p, "a").unwrap();
        assert!(fresh(&stamp(&p), now()), "just written");
        sleep(Duration::from_millis(30));
        let (began, old) = (now(), stamp(&p));
        assert!(!fresh(&old, began));
        assert!(fresh("1.100.0.5", Duration::new(101, 0)), "whole seconds: a wider margin");
        assert!(!fresh("1.100.5.5", Duration::new(101, 0)));
        assert_eq!(stamp(&p), old);
        let mtime = fs::metadata(&p).unwrap().modified().unwrap();
        fs::write(&p, "b").unwrap();
        fs::File::options().write(true).open(&p).unwrap().set_modified(mtime).unwrap();
        sleep(Duration::from_millis(30));
        let back = stamp(&p);
        assert_ne!(back, old, "same size, mtime put back, as tar and rsync do");
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        sleep(Duration::from_millis(30));
        assert_ne!(stamp(&p), back, "chmod");
        fs::remove_file(&p).unwrap();
        assert_eq!(stamp(&p), "-");
        assert!(!fresh("-", now()), "a missing directory can be cached: creating it moves the stamp");
    }

    #[test]
    fn reads_only_regular_files_of_a_sane_size_and_trusts_only_its_own() {
        let d = std::env::temp_dir().join(format!("lsinstalled-own-{}", std::process::id()));
        let (f, fifo, link) = (d.join("sub/f"), d.join("sub/fifo"), d.join("sub/zero"));
        replace(&f, b"hello").unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().mode() & 0o777;
        assert_eq!((mode(&d.join("sub")), mode(&f)), (0o700, 0o600));
        assert_eq!(own(&f).as_deref(), Some(&b"hello"[..]));
        assert_eq!((text(&f, 5).as_deref(), text(&f, 4)), (Some("hello"), None), "too long");
        rustix::fs::mknodat(
            rustix::fs::CWD,
            &fifo,
            rustix::fs::FileType::Fifo,
            rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
            0,
        )
        .unwrap();
        std::os::unix::fs::symlink("/dev/zero", &link).unwrap();
        assert_eq!((text(&fifo, 9), text(&link, 9), own(&fifo)), (None, None, None), "neither waits nor fills memory");
        fs::set_permissions(&f, fs::Permissions::from_mode(0o620)).unwrap();
        assert_eq!(own(&f), None, "others can write it");
        replace(&f, b"new").unwrap();
        assert_eq!(own(&f).as_deref(), Some(&b"new"[..]), "replaced, private again");
        assert_eq!(fs::read_dir(d.join("sub")).unwrap().count(), 3, "no temporary file left");
        fs::remove_dir_all(&d).unwrap();
    }
}
