//! The parsed `.desktop` files kept between runs in `$XDG_CACHE_HOME/lanza/apps`, so a start reads one file and
//! stats each directory and `.desktop` file instead of reading and parsing them all (1.1-1.6 ms with 80 files).
//!
//! The cache is used only when nothing it was built from changed:
//! - the key: locale, `XDG_CURRENT_DESKTOP` and the data directories;
//! - every directory walked, subdirectories included: inode and mtime in ns, so a file added, removed or renamed in
//!   any of them shows; a missing directory is stamped too, so creating it shows;
//! - every `.desktop` file read: inode, mtime in ns and size, so an edit in place shows.
//!
//! It is written to a temporary file and renamed, so two lanzas starting at once never read half a cache.

use crate::desktop::{App, Entry, Scan};
use std::{
    fs,
    io::Write,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

const MAGIC: &str = "lanza-apps 1";
const SEP: char = '\x1f';

fn path() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
        Some(v) => PathBuf::from(v),
        None => PathBuf::from(std::env::var_os("HOME")?).join(".cache"),
    };
    Some(base.join("lanza/apps"))
}

/// Everything besides the files themselves that changes what a scan returns.
pub fn key(dirs: &[PathBuf]) -> String {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let dirs: Vec<_> = dirs.iter().map(|d| d.to_string_lossy()).collect();
    clean(&format!("{}{SEP}{desktop}{SEP}{}", crate::msg::locale(), dirs.join(":")))
}

/// What identifies the state of a file or directory: `-` when it does not exist.
pub fn stamp(p: &Path) -> String {
    fs::metadata(p).map_or_else(|_| "-".into(), |m| format!("{}.{}.{}.{}", m.ino(), m.mtime(), m.mtime_nsec(), m.len()))
}

/// The cached entries, when the cache exists, matches `key` and every stamp still holds.
pub fn load(key: &str) -> Option<Vec<Entry>> {
    parse(&fs::read_to_string(path()?).ok()?, key, |p| stamp(Path::new(p)))
}

fn parse(text: &str, key: &str, stamp: impl Fn(&str) -> String) -> Option<Vec<Entry>> {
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

/// Writes the cache; a failure only means the next start scans again.
pub fn save(key: &str, s: &Scan) {
    let (Some(p), Some(text)) = (path(), render(key, s)) else { return };
    let tmp = p.with_extension(format!("tmp{}", std::process::id()));
    let ok = p.parent().is_some_and(|d| fs::create_dir_all(d).is_ok())
        && fs::File::create(&tmp).and_then(|mut f| f.write_all(text.as_bytes())).is_ok()
        && fs::rename(&tmp, &p).is_ok();
    if !ok {
        let _ = fs::remove_file(&tmp);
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
        let e = parse(&text, "k", stamps).unwrap();
        assert_eq!(
            (e[0].id.as_str(), e[0].app.exec.as_str(), e[0].app.dir.as_deref()),
            ("brave.desktop", "brave %U", Some("/tmp"))
        );
        assert_eq!(e[0].app, scan().entries[0].app);
    }

    #[test]
    fn any_change_invalidates() {
        let text = render("k", &scan()).unwrap();
        assert!(parse(&text, "other key", stamps).is_none(), "key");
        assert!(parse(&text, "k", |p| if p == "/a" { "1.2.3.9".into() } else { stamps(p) }).is_none(), "directory");
        assert!(parse(&text, "k", |p| if p == "/a" { stamps(p) } else { "-".into() }).is_none(), "file removed");
        assert!(parse(&text.replace(MAGIC, "lanza-apps 0"), "k", stamps).is_none(), "format");
        let cut = text.rfind("A\x1f").unwrap();
        assert!(parse(&text[..cut], "k", stamps).is_none(), "cut at a line boundary");
    }

    #[test]
    fn values_with_separators_are_not_cached() {
        let mut s = scan();
        s.entries[0].app.name = "a\nb".into();
        assert!(render("k", &s).is_none());
    }
}
