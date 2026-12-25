//! What the caches under `$XDG_CACHE_HOME` share: where they live, how a file's state is told apart, and an
//! atomic write. Each cache checks its own stamps on load; any mismatch means scanning again, never stale data.

use std::{
    fs,
    io::Write,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// `$XDG_CACHE_HOME/<name>`, or `~/.cache/<name>`; `name` starts with the program's own directory.
pub fn path(name: &str) -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
        Some(v) => PathBuf::from(v),
        None => PathBuf::from(std::env::var_os("HOME")?).join(".cache"),
    };
    Some(base.join(name))
}

/// What identifies the state of a file or directory: inode, ctime in ns and size; `-` when it does not exist. ctime moves
/// with every change, the ones of mtime included, and unlike mtime nothing can set it back: tar, rsync and `cp -p` do
/// that to mtime, and chmod never moves it.
pub fn stamp(p: &Path) -> String {
    fs::metadata(p).map_or_else(|_| "-".into(), |m| format!("{}.{}.{}.{}", m.ino(), m.ctime(), m.ctime_nsec(), m.len()))
}

/// Whether what `stamp` saw changed so little ago that another change could leave the same stamp: the kernel's clock for
/// files ticks every few ms, and some file systems keep whole seconds. Such a stamp vouches for nothing.
pub fn recent(stamp: &str) -> bool {
    let mut f = stamp.split('.').skip(1).map_while(|n| n.parse::<u64>().ok());
    let (Some(s), Some(ns)) = (f.next(), f.next()) else { return false };
    let margin = Duration::from_millis(if ns == 0 { 2000 } else { 20 });
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    Duration::new(s, ns as u32) + margin > now
}

/// Writes the cache `name` through a temporary file and a rename, so a reader sees the old file or the new one,
/// never half of one. A failure only means the next start scans again.
pub fn save(name: &str, bytes: &[u8]) {
    let Some(p) = path(name) else { return };
    let tmp = p.with_extension(format!("tmp{}", std::process::id()));
    let ok = p.parent().is_some_and(|d| fs::create_dir_all(d).is_ok())
        && fs::File::create(&tmp).and_then(|mut f| f.write_all(bytes)).is_ok()
        && fs::rename(&tmp, &p).is_ok();
    if !ok {
        let _ = fs::remove_file(&tmp);
    }
}
