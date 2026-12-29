//! The states given a name, one file each among the caches, the newest of them.

use super::record::State;
use crate::cache;
use crate::sys::prelude::*;
use crate::sys::{fs, path::PathBuf, root::outside, time::UNIX_EPOCH};

/// 40 KB each on a desktop.
const MOST: usize = 64;
/// The most of one by content: the largest seen takes 24 KB, and a stranger's image can have files without end.
const LARGEST: usize = 1 << 20;

fn path(id: &str) -> Option<PathBuf> {
    cache::asker(&format!("lsinstalled/states/{id}"))
}

/// Whether `n` is a file of ours: a state, or one that whoever wrote it did not live to rename.
fn ours(n: &str) -> bool {
    n.get(..16).is_some_and(is_id) && (n.len() == 16 || n[16..].starts_with(".tmp"))
}

/// Whether `s` is a name this program gives: whatever else is asked for never becomes a path.
pub fn is_id(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The state called `id`, when it is kept and still says what it said.
pub fn load(id: &str) -> Option<State> {
    let t = String::from_utf8(outside(|| cache::own(&path(id).filter(|_| is_id(id))?))?).ok()?;
    State::parse(&t).filter(|s| s.id() == id)
}

/// Keeps `s` and the newest others, or says why not.
pub fn save(s: &State) -> Result<(), &'static str> {
    let (id, text) = (s.id(), s.text());
    if s.by_content && text.len() > LARGEST {
        return Err("it takes more than 1 MB");
    }
    // Whoever makes two images can look for two with one id: in the place of the first, the second would pass for it.
    if s.by_content && load(&id).is_some_and(|k| k != *s) {
        return Err("another state with the same id is, which does not happen by chance");
    }
    outside(|| write(&id, &text))
        .ok_or("its file in the cache could not be written, set XDG_CACHE_HOME to a directory that can")
}

fn write(id: &str, text: &str) -> Option<()> {
    // Written again when it is there: it is the newest now.
    let p = path(id).filter(|p| cache::replace(p, text.as_bytes()).is_ok())?;
    let mut all: Vec<(u128, PathBuf)> = p
        .parent()
        .and_then(|d| fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| ours(&e.file_name().to_string_lossy()) && e.path() != p)
        .filter_map(|e| {
            Some((e.metadata().ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos(), e.path()))
        })
        .collect();
    // The clock may have been set back: this one stays, whatever the dates say.
    while all.len() >= MOST {
        let old = (0..all.len()).min_by_key(|&i| all[i].0).unwrap_or(0);
        let _ = fs::remove_file(all.swap_remove(old).1);
    }
    Some(())
}
