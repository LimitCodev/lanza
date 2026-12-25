//! The list of programs of each `PATH` directory, and the cache that keeps them. One list per directory, not one for the
//! whole of `PATH`: a terminal, the window manager and an agent each have their own `PATH`, mostly of the same directories,
//! and a program added to `~/.local/bin` says nothing about `/usr/bin`.

use super::runnable;
use crate::needle::{self, Asked};
use crate::sys::prelude::*;
use crate::sys::{borrow::Cow, collections::HashSet, fmt::Write as _, fs, os::unix::fs::MetadataExt as _, path::Path};

const MAGIC: &str = "lsinstalled-cmds 4";
const SEP: char = '\x1f';
/// The most directories kept. One a session adds to `PATH` and drops leaves its list behind while it exists.
const KEEP: usize = 64;

/// What one directory holds, sorted by name: `X` a program, `N` an entry that did not run, to test again later.
struct List<'a> {
    dir: &'a str,
    stamp: String,
    body: Cow<'a, str>,
}

/// Every program in `dirs` as (index in `dirs`, name), sorted by name, each from the first directory where it runs; and
/// the new text of the cache when `text`, the one there was, lacked a list. Only names that may fit `asked` are given.
pub fn scan(dirs: &[String], text: &str, asked: &Asked) -> (Vec<(usize, String)>, Option<String>) {
    let began = crate::cache::now();
    let old = sections(text);
    let (mut names, mut lists, mut added) = (Vec::new(), Vec::new(), false);
    for (i, dir) in dirs.iter().enumerate() {
        // Taken before the scan: after it, a program installed meanwhile would be in the stamp and not in the list, and
        // stay unseen until the directory changed again.
        let stamp = crate::cache::stamp(Path::new(dir));
        if stamp == "-" || same(&lists, &stamp, dir) {
            continue;
        }
        let body = if let Some(o) = old.iter().find(|o| o.0 == dir && o.1 == stamp) {
            Cow::Borrowed(o.2)
        } else {
            // There and not readable (a sandbox, mode 0711): nothing is kept, so each start tries it again.
            let Some((body, whole)) = read(dir) else { continue };
            let keep = whole && !dir.contains([SEP, '\n', '\r']) && !crate::cache::fresh(&stamp, began);
            added |= keep;
            if !keep {
                take(i, dir, &body, asked, &mut names);
                continue;
            }
            Cow::Owned(body)
        };
        take(i, dir, &body, asked, &mut names);
        lists.push(List { dir, stamp, body });
    }
    // Almost in order already, one sorted run per directory: merging them is most of the work.
    names.sort_by(|a: &(usize, String), b| (&a.1, a.0).cmp(&(&b.1, b.0)));
    names.dedup_by(|a, b| a.1 == b.1);
    (names, added.then(|| render(&lists, &old)))
}

/// Whether the directory `dir`, with this `stamp`, is one of `lists` under another name, as `/bin` and `/usr/bin` are on
/// a merged `/usr`. Its programs are all there already.
fn same(lists: &[List], stamp: &str, dir: &str) -> bool {
    let dev = |d: &str| fs::metadata(d).ok().map(|m| (m.dev(), m.ino()));
    lists.iter().any(|l| l.stamp == stamp && dev(l.dir) == dev(dir))
}

/// The lists in `text` as (directory, stamp, body); none when it is not a whole cache.
fn sections(text: &str) -> Vec<(&str, &str, &str)> {
    let whole = text.strip_prefix(MAGIC).and_then(|t| t.strip_suffix("\nE\n"));
    let part = |s| {
        let (head, body) = str::split_once(s, '\n').unwrap_or((s, ""));
        let (dir, stamp) = head.split_once(SEP)?;
        Some((dir, stamp, body))
    };
    let Some(t) = whole else { return Vec::new() };
    // A search for one byte is several times faster than for the three that start a list.
    let mut starts: Vec<usize> = t.match_indices(SEP).map(|m| m.0).filter(|&i| t[..i].ends_with("\nD")).collect();
    starts.push(t.len() + 2);
    starts.windows(2).filter_map(|w| part(&t[w[0] + 1..w[1] - 2])).collect()
}

/// Adds the programs of the list `body` of `dir`, with the rejected entries that run now.
fn take(i: usize, dir: &str, body: &str, asked: &Asked, names: &mut Vec<(usize, String)>) {
    for l in needle::lines(body, asked) {
        match l.split_at_checked(1) {
            Some(("X", n)) => names.push((i, n.into())),
            Some(("N", n)) if runnable(Path::new(&format!("{dir}/{n}"))) => names.push((i, n.into())),
            _ => {}
        }
    }
}

/// The list of `dir`, and whether it can be kept: a name with a line break in it cannot. `None` when it cannot be read.
fn read(dir: &str) -> Option<(String, bool)> {
    let (mut runs, mut rest, mut whole) = (Vec::new(), Vec::new(), true);
    for e in fs::read_dir(dir).ok()? {
        let Ok(e) = e else {
            whole = false;
            continue;
        };
        let name = e.file_name().to_string_lossy().into_owned();
        if name.contains(['\n', '\r']) {
            whole = false;
        } else if runnable(&e.path()) {
            runs.push(name);
        } else if !e.file_type().is_ok_and(|t| t.is_dir()) {
            // Directories never turn into programs without a rename, which the stamp sees.
            rest.push(name);
        }
    }
    runs.sort_unstable();
    let mut t = String::with_capacity(runs.len() * 12);
    for (k, n) in runs.iter().map(|n| ('X', n)).chain(rest.iter().map(|n| ('N', n))) {
        let _ = writeln!(t, "{k}{n}");
    }
    Some((t, whole))
}

/// The cache with `lists`, then those of `old` for directories outside this `PATH` that have not changed.
fn render(lists: &[List], old: &[(&str, &str, &str)]) -> String {
    let now: HashSet<&str> = lists.iter().map(|l| l.dir).collect();
    let others = old
        .iter()
        .filter(|o| !now.contains(o.0) && crate::cache::stamp(Path::new(o.0)) == o.1)
        .take(KEEP.saturating_sub(lists.len()));
    let mut t = String::from(MAGIC);
    for (dir, stamp, body) in lists.iter().map(|l| (l.dir, &l.stamp[..], &l.body[..])).chain(others.copied()) {
        let _ = write!(t, "\nD{SEP}{dir}{SEP}{stamp}\n{}", body.trim_end_matches('\n'));
    }
    t + "\nE\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::unix::fs::PermissionsExt as _, path::PathBuf, thread::sleep, time::Duration};

    struct Tmp(PathBuf);

    impl Tmp {
        fn new(name: &str, dirs: &[&str]) -> (Self, Vec<String>) {
            let base = std::env::temp_dir().join(format!("lsinstalled-{name}-{}", std::process::id()));
            for d in dirs {
                fs::create_dir_all(base.join(d)).unwrap();
            }
            let dirs = dirs.iter().map(|d| base.join(d).to_string_lossy().into_owned()).collect();
            (Tmp(base), dirs)
        }

        fn file(&self, p: &str, mode: u32) {
            fs::write(self.0.join(p), "").unwrap();
            fs::set_permissions(self.0.join(p), fs::Permissions::from_mode(mode)).unwrap();
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn settle() {
        sleep(Duration::from_millis(30));
    }

    /// What `scan` finds, as "index:name", and the new cache.
    fn list(dirs: &[String], text: &str) -> (String, Option<String>) {
        let (n, new) = scan(dirs, text, needle::ALL);
        (n.into_iter().map(|(i, n)| format!("{i}:{n}")).collect::<Vec<_>>().join(" "), new)
    }

    #[test]
    fn one_list_per_directory_and_only_the_changed_one_is_read_again() {
        let (t, dirs) = Tmp::new("lists", &["a", "b", "c"]);
        t.file("a/run", 0o755);
        t.file("a/data", 0o644);
        t.file("b/run", 0o755);
        t.file("b/ls", 0o755);
        assert_eq!(list(&dirs[..2], ""), ("1:ls 0:run".into(), None), "too recent to keep");
        settle();
        let (_, text) = list(&dirs[..2], "");
        let text = text.unwrap();
        assert_eq!(list(&dirs[..2], &text), ("1:ls 0:run".into(), None));
        // Another PATH of the same directories, in another order: nothing is read again.
        let turned = [dirs[1].clone(), dirs[0].clone()];
        assert_eq!(list(&turned, &text), ("0:ls 0:run".into(), None));
        // Seen in the text, not on disk: proof that the list of `a` is used and not made again.
        let marked = text.replace("Xrun\nNdata", "Xmark\nNdata");
        assert_ne!(marked, text);
        t.file("b/new", 0o755);
        settle();
        let (names, newer) = list(&dirs[..2], &marked);
        assert_eq!(names, "1:ls 0:mark 1:new 1:run");
        // A PATH without `a` keeps its list for the others, until `a` changes.
        t.file("c/x", 0o755);
        settle();
        let (names, third) = list(&dirs[2..], &newer.unwrap());
        assert_eq!((names.as_str(), third.as_ref().unwrap().contains("Xmark")), ("0:x", true));
        t.file("a/more", 0o755);
        t.file("c/y", 0o755);
        settle();
        assert!(!list(&dirs[2..], &third.unwrap()).1.unwrap().contains("Xmark"), "a list nobody can use is dropped");
    }

    #[test]
    fn what_a_stamp_cannot_see_is_tested_again() {
        let (t, dirs) = Tmp::new("retest", &["a", "b"]);
        t.file("a/late", 0o644);
        t.file("b/late", 0o755);
        t.file("b/off", 0o755);
        settle();
        let (names, text) = list(&dirs, "");
        assert_eq!(names, "1:late 1:off");
        fs::set_permissions(t.0.join("a/late"), fs::Permissions::from_mode(0o755)).unwrap();
        let text = text.unwrap();
        assert_eq!(list(&dirs, &text), ("0:late 1:off".into(), None), "chmod +x, and PATH order wins");
        let off = scan(&dirs, &text, &[vec!["off".into()]]).0;
        assert_eq!(off, [(1, "off".to_owned())], "a name not wanted is not given, tested again or not");
    }

    #[test]
    fn a_damaged_cache_counts_as_none() {
        let (t, dirs) = Tmp::new("damaged", &["a"]);
        t.file("a/x", 0o755);
        settle();
        let text = list(&dirs, "").1.unwrap();
        // A name may hold the separator, even after the letter that starts a list.
        t.file("a/xD\x1fy", 0o755);
        settle();
        let (names, odd) = list(&dirs, "");
        assert_eq!(names, "0:x 0:xD\x1fy");
        assert_eq!(list(&dirs, &odd.unwrap()), (names, None), "read back whole");
        for bad in [&text[..text.len() - 2], &text[1..], &text.replace(" 4\n", " 3\n"), "", "\nE\n", MAGIC] {
            assert_eq!(sections(bad).len(), 0, "{bad:?}");
        }
        assert_eq!(sections(&text).len(), 1);
    }

    #[test]
    fn a_directory_that_cannot_be_read_is_tried_again() {
        let (t, dirs) = Tmp::new("unread", &["a", "b"]);
        t.file("a/x", 0o755);
        t.file("b/y", 0o755);
        fs::set_permissions(&dirs[1], fs::Permissions::from_mode(0o311)).unwrap();
        settle();
        let root = crate::sys::call::geteuid() == 0;
        let (names, text) = list(&dirs, "");
        assert_eq!(names, if root { "0:x 1:y" } else { "0:x" });
        assert_eq!(list(&dirs, text.as_ref().unwrap()).1, None, "nothing new to write each time");
        fs::set_permissions(&dirs[1], fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(list(&dirs, &text.unwrap()).0, "0:x 1:y");
    }

    #[test]
    fn one_directory_under_two_names_is_read_once() {
        let (t, mut dirs) = Tmp::new("merged", &["a"]);
        t.file("a/x", 0o755);
        std::os::unix::fs::symlink("a", t.0.join("link")).unwrap();
        dirs.push(t.0.join("link").to_string_lossy().into_owned());
        settle();
        let (names, text) = list(&dirs, "");
        assert_eq!((names.as_str(), sections(&text.unwrap()).len()), ("0:x", 1));
    }
}
