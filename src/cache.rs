//! What the caches under `$XDG_CACHE_HOME` share: where they live, how a file's state is told apart, and reads and writes
//! that another user's file cannot turn against this one. Each cache checks its own stamps on load; any mismatch means
//! scanning again, never stale data.

use crate::sys::prelude::*;
use crate::sys::{
    call, fs,
    io::{self, Read as _, Write as _},
    os::unix::fs::{DirBuilderExt as _, MetadataExt, OpenOptionsExt as _},
    path::{Path, PathBuf},
    root,
    sync::atomic::{AtomicBool, Ordering},
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// The most a cache may hold; the largest known, 300 000 programs, takes 6 MB.
const MAX: u64 = 64 << 20;

/// The directory in the variable `xdg`, or `~/<under>`. One that is not absolute counts as not set, as the XDG rules say:
/// with an empty `HOME`, files would go wherever the caller stood.
pub fn base(xdg: &str, under: &str) -> Option<PathBuf> {
    let dir = |v| crate::sys::env::var_os(v).map(PathBuf::from).filter(|p| p.is_absolute());
    dir(xdg).or_else(|| Some(dir("HOME")?.join(under)))
}

/// `$XDG_CACHE_HOME/<name>`, or `~/.cache/<name>`; `name` starts with the program's own directory.
pub fn path(name: &str) -> Option<PathBuf> {
    // One of the system in `--root` could say anything, and what is learned of it is not of this one.
    if root::dir().is_some() {
        return None;
    }
    asker(name)
}

/// The same for whoever asks, with `--root` as well: to be used in `root::outside`.
pub fn asker(name: &str) -> Option<PathBuf> {
    Some(base("XDG_CACHE_HOME", ".cache")?.join(name))
}

/// What identifies the state of a file or directory: inode, ctime in ns and size; `-` when it does not exist. ctime
/// moves with every change, the ones of mtime included, and unlike mtime nothing can set it back: tar, rsync and
/// `cp -p` do that to mtime, and chmod never moves it.
///
/// Take it before reading what it stands for: a change during the read then moves it.
pub fn stamp(p: &Path) -> String {
    fs::metadata(p).map_or("-".into(), |m| stamp_of(&m))
}

pub fn stamp_of(m: &fs::Metadata) -> String {
    let mut s = String::with_capacity(64);
    for (dot, n) in [("", m.ino() as i64), (".", m.ctime()), (".", m.ctime_nsec()), (".", m.len() as i64)] {
        s += dot;
        number(&mut s, n);
    }
    s
}

/// `n` in decimal at the end of `s`. A start makes four hundred of these: `format!` took a tenth of its instructions.
fn number(s: &mut String, n: i64) {
    let (mut b, mut at, mut rest) = ([0; 20], 20, n.unsigned_abs());
    while rest > 0 || at == 20 {
        at -= 1;
        b[at] = b'0' + (rest % 10) as u8;
        rest /= 10;
    }
    s.push_str(if n < 0 { "-" } else { "" });
    s.extend(b[at..].iter().map(|&d| char::from(d)));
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
pub fn open(p: &Path, max: u64) -> io::Result<(fs::File, fs::Metadata)> {
    let f = fs::File::options().read(true).custom_flags(call::NONBLOCK).open(p)?;
    let m = f.metadata()?;
    if m.is_file() && m.len() <= max { Ok((f, m)) } else { Err(io::ErrorKind::InvalidData.into()) }
}

fn read(f: fs::File, m: &fs::Metadata, max: u64) -> io::Result<Vec<u8>> {
    let mut b = Vec::with_capacity(m.len() as usize + 1);
    f.take(max).read_to_end(&mut b)?;
    Ok(b)
}

/// The bytes of `p`, a file anyone may have written, when it is a regular one of at most `max` bytes.
pub fn bytes(p: &Path, max: u64) -> Option<Vec<u8>> {
    try_bytes(p, max).ok()
}

/// The same, and why not.
pub fn try_bytes(p: &Path, max: u64) -> io::Result<Vec<u8>> {
    let (f, m) = open(p, max)?;
    read(f, &m, max)
}

/// The bytes of `p`, a file of this program's own, when this user or root owns it, and its mode.
pub fn mine(p: &Path) -> io::Result<(Vec<u8>, u32)> {
    let (f, m) = open(p, MAX)?;
    if !my(&m) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok((read(f, &m, MAX)?, m.mode()))
}

/// The cache `name`, open, and its length: `own`, for one that is not read whole.
pub fn open_own(name: &str) -> Option<(fs::File, u64)> {
    let (f, m) = open(&path(name)?, MAX).ok()?;
    (my(&m) && m.mode() & 0o022 == 0).then_some((f, m.len()))
}

/// Whether this user or root owns the file.
fn my(m: &fs::Metadata) -> bool {
    m.uid() == 0 || m.uid() == call::geteuid()
}

/// The bytes of the cache `p`, only when nobody else can write it: its stamps prove nothing against another user, who can
/// read them too.
pub fn own(p: &Path) -> Option<Vec<u8>> {
    mine(p).ok().filter(|(_, mode)| mode & 0o022 == 0).map(|(b, _)| b)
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
    // Asked for again after waiting in vain: once is enough for one process.
    static GAVE_UP: AtomicBool = AtomicBool::new(false);
    if GAVE_UP.load(Ordering::Relaxed) {
        return None;
    }
    let p = path(name)?.with_extension("lock");
    private_dir(&p).ok()?;
    let flags = call::NOFOLLOW | call::NONBLOCK;
    let f =
        fs::File::options().write(true).create(true).truncate(false).mode(0o600).custom_flags(flags).open(p).ok()?;
    if call::lock(&f, true).is_ok() {
        return Some(f);
    }
    // Shared from here: when the maker is done all go on at once.
    let (start, mut nap) = (Instant::now(), 1);
    while start.elapsed() < TURN {
        match call::lock(&f, false) {
            Ok(()) => return Some(f),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => sleep(Duration::from_millis(nap)),
            Err(_) => return None,
        }
        nap = (nap * 2).min(16);
    }
    GAVE_UP.store(true, Ordering::Relaxed);
    None
}

/// Makes the directory of `p`, for this user alone, and fails when it is another's.
fn private_dir(p: &Path) -> io::Result<()> {
    let dir = p.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    let mine = fs::metadata(dir)?.uid() == call::geteuid();
    if mine { Ok(()) } else { Err(io::ErrorKind::PermissionDenied.into()) }
}

/// Writes `p` through a temporary file and a rename, so a reader sees the old file or the new one, never half of one.
/// Readable by this user alone: it tells what is installed and what was launched. The temporary file must not exist, so
/// a link planted under its name is not followed, and in another user's directory (root with `HOME` kept by sudo)
/// nothing is written.
pub fn replace(p: &Path, bytes: &[u8]) -> io::Result<()> {
    private_dir(p)?;
    sweep(p);
    // The time too: containers that share a cache directory have the same process ids.
    let tmp = p.with_extension(format!("tmp{}.{}", crate::sys::process::id(), now().as_nanos()));
    let mut f = fs::File::options().write(true).create_new(true).mode(0o600).open(&tmp)?;
    let done = f.write_all(bytes).and_then(|()| fs::rename(&tmp, p));
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}

/// Removes the temporary files of `p` that writers killed halfway left, a minute after their last change.
fn sweep(p: &Path) {
    let (Some(dir), Some(name)) = (p.parent(), p.file_stem()) else { return };
    let start = format!("{}.tmp", name.display());
    let old = |m: fs::Metadata| m.modified().is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() > 60));
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        // Only names `replace` makes, `<process>.<time>`: a copy someone kept beside is not ours.
        let ours = |n: &str| {
            let (pid, time) = n.strip_prefix(&start)?.split_once('.')?;
            Some([pid, time].iter().all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())))
        };
        if ours(&e.file_name().to_string_lossy()) == Some(true) && e.metadata().is_ok_and(old) {
            let _ = fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests;
