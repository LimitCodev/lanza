//! The parsed `.desktop` files kept between runs in `$XDG_CACHE_HOME/lsinstalled/apps`, so a start reads one file and
//! stats each directory and `.desktop` file instead of reading and parsing them all (1.1-1.6 ms with 80 files).
//!
//! The cache is used only when nothing it was built from changed:
//! - the key: locale, `XDG_CURRENT_DESKTOP` and the data directories;
//! - every directory walked, subdirectories included: inode and ctime in ns, so a file added, removed or renamed in
//!   any of them shows; a missing directory is stamped too, so creating it shows;
//! - every `.desktop` file read: inode, ctime in ns and size, so an edit in place shows.
//!
//! It is written to a temporary file and renamed, so two lsinstalled processes starting at once never read half a cache.

use crate::sys::prelude::*;
use crate::sys::{
    path::{Path, PathBuf},
    time::Duration,
};
use crate::{
    cache,
    desktop::{App, Entry, Scan},
};

const MAGIC: &str = "lsinstalled-apps 3";
const SEP: char = '\x1f';

/// Everything besides the files themselves that changes what a scan returns.
pub fn key(dirs: &[PathBuf]) -> String {
    let desktop = crate::sys::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let dirs: Vec<_> = dirs.iter().map(|d| d.to_string_lossy()).collect();
    clean(&format!("{}{SEP}{desktop}{SEP}{}", crate::locale::locale(), dirs.join(":")))
}

/// The cached entries that `want` accepts by id, name, generic name and keywords, when the cache exists, matches `key` and
/// every stamp still holds.
pub fn load(key: &str, want: impl Fn([&str; 4]) -> bool) -> Option<Vec<Entry>> {
    parse(&cache::load("lsinstalled/apps")?, key, want, |p| cache::stamp(Path::new(p)))
}

fn parse(
    text: &str,
    key: &str,
    want: impl Fn([&str; 4]) -> bool,
    stamp: impl Fn(&str) -> String,
) -> Option<Vec<Entry>> {
    let mut lines = text.lines();
    if lines.next()? != MAGIC || lines.next()? != key {
        return None;
    }
    let mut out = Vec::new();
    for line in lines {
        let f: Vec<&str> = line.split(SEP).collect();
        match f[..] {
            // The last line: without it the file was cut short.
            ["E"] => return Some(out),
            ["S", p, s] if stamp(p) == s => {}
            ["A", id, _, name, generic, keywords, _, _, _, _] if !want([id, name, generic, keywords]) => {}
            ["A", id, file, name, generic, keywords, exec, try_exec, dir, terminal] => out.push(Entry {
                id: id.into(),
                file: file.into(),
                app: App {
                    name: name.into(),
                    generic: generic.into(),
                    keywords: keywords.into(),
                    exec: exec.into(),
                    try_exec: try_exec.into(),
                    terminal: terminal == "1",
                    dir: (!dir.is_empty()).then(|| dir.into()),
                },
            }),
            _ => return None,
        }
    }
    None
}

fn render(key: &str, s: &Scan) -> Option<String> {
    let mut t = format!("{MAGIC}\n{key}\n");
    for (p, st) in &s.stamps {
        t += &line(&["S", p, st])?;
    }
    for Entry { id, file, app: a } in &s.entries {
        let dir = a.dir.as_deref().unwrap_or("");
        let term = if a.terminal { "1" } else { "0" };
        t += &line(&["A", id, file, &a.name, &a.generic, &a.keywords, &a.exec, &a.try_exec, dir, term])?;
    }
    Some(t + "E\n")
}

/// One record; `None` when a value holds a separator or a newline, and then nothing is cached at all.
fn line(fields: &[&str]) -> Option<String> {
    if fields.iter().any(|f| f.contains([SEP, '\n', '\r'])) {
        return None;
    }
    Some(fields.join(&SEP.to_string()) + "\n")
}

fn clean(s: &str) -> String {
    s.replace(['\n', '\r'], " ")
}

/// Writes the cache of a scan started at `began`; nothing when a value cannot be stored or a stamp vouches for nothing.
pub fn save(key: &str, s: &Scan, began: Duration) {
    let keep = !s.unlisted && !s.stamps.iter().any(|(_, st)| cache::fresh(st, began));
    if let Some(text) = render(key, s).filter(|_| keep) {
        cache::save("lsinstalled/apps", text.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan() -> Scan {
        let app = App { name: "Brave".into(), exec: "brave %U".into(), dir: Some("/tmp".into()), ..App::default() };
        let mut s = Scan::default();
        s.entries.push(Entry { id: "brave.desktop".into(), file: "/a/brave.desktop".into(), app });
        s.stamps = vec![("/a".into(), "1.2.3.4".into()), ("/a/brave.desktop".into(), "5.6.7.8".into())];
        s
    }

    fn stamps(p: &str) -> String {
        if p == "/a" { "1.2.3.4" } else { "5.6.7.8" }.into()
    }

    #[test]
    fn round_trips_when_nothing_changed() {
        let text = render("k", &scan()).unwrap();
        let e = parse(&text, "k", |_| true, stamps).unwrap();
        assert_eq!(
            (e[0].id.as_str(), e[0].app.exec.as_str(), e[0].app.dir.as_deref()),
            ("brave.desktop", "brave %U", Some("/tmp"))
        );
        assert_eq!(e[0].app, scan().entries[0].app);
        assert!(parse(&text, "k", |[_, name, ..]| name != "Brave", stamps).unwrap().is_empty(), "one not asked for");
    }

    #[test]
    fn any_change_invalidates() {
        let text = render("k", &scan()).unwrap();
        assert!(parse(&text, "other key", |_| true, stamps).is_none(), "key");
        assert!(
            parse(&text, "k", |_| true, |p| if p == "/a" { "1.2.3.9".into() } else { stamps(p) }).is_none(),
            "directory"
        );
        assert!(
            parse(&text, "k", |_| true, |p| if p == "/a" { stamps(p) } else { "-".into() }).is_none(),
            "file removed"
        );
        assert!(parse(&text.replace(MAGIC, "lsinstalled-apps 0"), "k", |_| true, stamps).is_none(), "format");
        let cut = text.rfind("A\x1f").unwrap();
        assert!(parse(&text[..cut], "k", |_| true, stamps).is_none(), "cut at a line boundary");
    }

    #[test]
    fn values_with_separators_are_not_cached() {
        let mut s = scan();
        s.entries[0].app.name = "a\nb".into();
        assert!(render("k", &s).is_none());
    }
}
