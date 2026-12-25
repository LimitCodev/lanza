//! What the caches under `$XDG_CACHE_HOME` share: where they live, how a file's state is told apart, and an
//! atomic write. Each cache checks its own stamps on load; any mismatch means scanning again, never stale data.

use std::{
    fs,
    io::Write,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

/// `$XDG_CACHE_HOME/<name>`, or `~/.cache/<name>`; `name` starts with the program's own directory.
pub fn path(name: &str) -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
        Some(v) => PathBuf::from(v),
        None => PathBuf::from(std::env::var_os("HOME")?).join(".cache"),
    };
    Some(base.join(name))
}

/// What identifies the state of a file or directory: inode, mtime in ns and size; `-` when it does not exist.
/// A directory's mtime moves when an entry is added, removed or renamed in it.
pub fn stamp(p: &Path) -> String {
    fs::metadata(p).map_or_else(|_| "-".into(), |m| format!("{}.{}.{}.{}", m.ino(), m.mtime(), m.mtime_nsec(), m.len()))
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
