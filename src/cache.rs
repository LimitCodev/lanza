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

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::unix::fs::PermissionsExt as _, thread::sleep};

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
}
