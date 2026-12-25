//! How often each item was picked, in `$XDG_STATE_HOME/lanza/history`: one `count<TAB>key` line per item.

use lsinstalled::item::{Action, Item};
use std::{
    collections::HashMap,
    fmt::Write,
    io,
    path::{Path, PathBuf},
};

fn path() -> Option<PathBuf> {
    Some(lsinstalled::cache::base("XDG_STATE_HOME", ".local/state")?.join("lanza/history"))
}

/// Empty when there is none yet. One that is there and cannot be read is an error: written over, it would be lost.
fn load(p: &Path) -> io::Result<HashMap<String, u32>> {
    match lsinstalled::cache::mine(p) {
        Ok((b, _)) => Ok(parse(&String::from_utf8_lossy(&b))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(HashMap::new()),
        Err(e) => Err(e),
    }
}

fn parse(text: &str) -> HashMap<String, u32> {
    text.lines().filter_map(|l| l.split_once('\t')).filter_map(|(n, k)| Some((k.to_owned(), n.parse().ok()?))).collect()
}

/// Sets each item's pick count. Programs carry no key of their own (one allocation fewer per program, which counts
/// with 300 000 of them): they are found by name.
pub fn apply(items: &mut [Item]) {
    set(&path().and_then(|p| load(&p).ok()).unwrap_or_default(), items);
}

fn set(h: &HashMap<String, u32>, items: &mut [Item]) {
    let by_name: HashMap<&str, u32> = h.iter().filter_map(|(k, &n)| Some((k.strip_prefix("cmd:")?, n))).collect();
    for it in items {
        let n = if matches!(it.action, Action::Cmd { .. }) { by_name.get(it.name.as_str()) } else { h.get(&it.key) };
        it.uses = n.copied().unwrap_or(0);
    }
}

/// The sum of picks at which the history forgets: every count is halved and the zeros go. A favorite of years would else
/// need as many picks of another to lose its place, and the file would only grow. No dates are kept.
const CAP: u32 = 1000;

fn forget(h: &mut HashMap<String, u32>) {
    if h.values().fold(0, |s: u32, &n| s.saturating_add(n)) > CAP {
        h.retain(|_, n| {
            *n /= 2;
            *n > 0
        });
    }
}

/// Adds one pick of `key`. Written to a temporary file and renamed, so a crash never leaves half a file.
pub fn bump(key: &str) -> io::Result<()> {
    path().map_or(Ok(()), |p| bump_in(&p, key))
}

fn bump_in(p: &Path, key: &str) -> io::Result<()> {
    let mut h = load(p)?;
    let n = h.entry(key.to_owned()).or_default();
    *n = n.saturating_add(1);
    forget(&mut h);
    let mut rows: Vec<_> = h.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let text: String = rows.iter().fold(String::new(), |mut s, (k, n)| {
        let _ = writeln!(s, "{n}\t{k}");
        s
    });
    lsinstalled::cache::replace(p, text.as_bytes())
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_counts_and_skips_bad_lines() {
        let h = super::parse("3\tapp:brave.desktop\njunk\nx\tcmd:ls\n1\tcmd:htop\n");
        assert_eq!(h.len(), 2);
        assert_eq!(h["app:brave.desktop"], 3);
    }

    #[test]
    fn a_pick_never_loses_the_others() {
        use std::{fs, os::unix::fs::PermissionsExt as _};
        let d = std::env::temp_dir().join(format!("lanza-history-{}", std::process::id()));
        let p = d.join("history");
        fs::create_dir(&d).unwrap();
        fs::write(&p, "300\tapp:firefox.desktop\n").unwrap();
        // As versions before the first release left it under Debian's and Fedora's umask, 002.
        fs::set_permissions(&p, fs::Permissions::from_mode(0o664)).unwrap();
        super::bump_in(&p, "cmd:vi").unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "300\tapp:firefox.desktop\n1\tcmd:vi\n");
        fs::remove_file(&p).unwrap();
        std::os::unix::fs::symlink(&d, &p).unwrap();
        assert!(super::bump_in(&p, "cmd:vi").is_err() && p.is_symlink(), "there and not readable: not written over");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn forgets_old_favorites_and_keeps_their_order() {
        let mut h = super::parse("600\ta\n399\tb\n1\tc\n");
        super::forget(&mut h);
        assert_eq!(h["a"], 600, "1000 in all: kept");
        h.insert("d".into(), 1);
        super::forget(&mut h);
        assert_eq!((h["a"], h["b"], h.len()), (300, 199, 2), "one pick each: gone");
        super::forget(&mut super::parse("4294967295\ta\n4294967295\tb\n"));
    }

    #[test]
    fn counts_reach_apps_by_key_and_programs_by_name() {
        use lsinstalled::item::{Action, Item};
        let h = super::parse("3\tapp:brave.desktop\n2\tcmd:htop\n");
        let app = Action::App { exec: String::new(), terminal: false, dir: None, file: String::new() };
        let mut v = vec![
            Item::new("Brave".into(), String::new(), "", "app:brave.desktop".into(), app),
            Item::new("htop".into(), String::new(), "", String::new(), Action::Cmd { dir: 0 }),
            Item::new("ls".into(), String::new(), "", String::new(), Action::Cmd { dir: 0 }),
        ];
        super::set(&h, &mut v);
        assert_eq!(v.iter().map(|i| i.uses).collect::<Vec<_>>(), [3, 2, 0]);
        assert_eq!(v[1].history_key(), "cmd:htop");
    }
}
