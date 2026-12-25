//! Apps from `.desktop` files (Desktop Entry spec 1.5): where they live, which to show, their name in the user's language.

use crate::{
    cmds,
    item::{Action, Item},
};
use std::{
    collections::HashSet,
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Default, Debug, PartialEq)]
pub struct App {
    pub name: String,
    pub generic: String,
    pub keywords: String,
    pub exec: String,
    pub try_exec: String,
    pub terminal: bool,
    pub dir: Option<String>,
}

/// The locale for messages, as the first of `LC_ALL`, `LC_MESSAGES`, `LANG` that is set: `es_PE.UTF-8`, `C`, or empty.
pub fn locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| env::var(k).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default()
}

/// Locale keys to try, best first. `es_PE.UTF-8` gives `es_PE`, `es` (spec: `lang_COUNTRY@MOD`, `lang_COUNTRY`, `lang@MOD`, `lang`).
pub fn locales(var: &str) -> Vec<String> {
    let (base, modi) = match var.split_once('@') {
        Some((b, m)) => (b, Some(m)),
        None => (var, None),
    };
    let base = base.split('.').next().unwrap_or("");
    let (lang, country) = match base.split_once('_') {
        Some((l, c)) => (l, Some(c)),
        None => (base, None),
    };
    if lang.is_empty() || lang == "C" || lang == "POSIX" {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let (Some(c), Some(m)) = (country, modi) {
        out.push(format!("{lang}_{c}@{m}"));
    }
    if let Some(c) = country {
        out.push(format!("{lang}_{c}"));
    }
    if let Some(m) = modi {
        out.push(format!("{lang}@{m}"));
    }
    out.push(lang.to_owned());
    out
}

fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut it = v.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') | None => out.push('\\'),
            // Not a string escape: left for the Exec quoting rules (`\"` inside quotes).
            Some(n) => out.extend(['\\', n]),
        }
    }
    out
}

/// The `[Desktop Entry]` group of one file, or `None` when it is not an app to show.
pub fn parse(text: &str, locs: &[String], desktops: &[String]) -> Option<App> {
    let mut a = App::default();
    let (mut name, mut generic, mut keywords) = ((usize::MAX, ""), (usize::MAX, ""), (usize::MAX, ""));
    // The untranslated values, kept searchable under another locale: agents and scripts ask in English.
    let mut untranslated = ["", "", ""];
    let (mut in_group, mut is_app, mut hidden) = (false, false, false);
    let (mut only, mut not) = (None, None);
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            if in_group {
                break;
            }
            in_group = line == "[Desktop Entry]";
            continue;
        }
        let Some((k, v)) = line.split_once('=').filter(|_| in_group && !line.starts_with('#')) else { continue };
        let (k, v) = (k.trim_end(), v.trim_start());
        let (key, loc) = match k.split_once('[') {
            Some((k, l)) => (k, Some(l.trim_end_matches(']'))),
            None => (k, None),
        };
        let rank = match loc {
            None => locs.len(),
            Some(l) => match locs.iter().position(|x| x == l) {
                Some(i) => i,
                None => continue,
            },
        };
        let slot = match key {
            "Name" => Some((0, &mut name)),
            "GenericName" => Some((1, &mut generic)),
            "Keywords" => Some((2, &mut keywords)),
            _ => None,
        };
        if let Some((i, slot)) = slot {
            if loc.is_none() {
                untranslated[i] = v;
            }
            better(slot, rank, v);
            continue;
        }
        match key {
            _ if loc.is_some() => {}
            "Type" => is_app = v == "Application",
            "Exec" => a.exec = unescape(v),
            "TryExec" => a.try_exec = unescape(v),
            "Path" if !v.is_empty() => a.dir = Some(unescape(v)),
            "Terminal" => a.terminal = v == "true",
            "NoDisplay" | "Hidden" => hidden |= v == "true",
            "OnlyShowIn" => only = Some(v),
            "NotShowIn" => not = Some(v),
            _ => {}
        }
    }
    let shown_in = |list: &str| list.split(';').any(|d| !d.is_empty() && desktops.iter().any(|x| x == d));
    if !is_app
        || hidden
        || a.exec.is_empty()
        || name.1.is_empty()
        || only.is_some_and(|l| !shown_in(l))
        || not.is_some_and(shown_in)
    {
        return None;
    }
    (a.name, a.generic) = (unescape(name.1), unescape(generic.1));
    a.keywords = unescape(keywords.1).replace(';', " ");
    for (c, shown) in untranslated.into_iter().zip([name.1, generic.1, keywords.1]) {
        if c != shown {
            a.keywords.push(' ');
            a.keywords.push_str(&unescape(c).replace(';', " "));
        }
    }
    Some(a)
}

/// Keeps `v` when its locale ranks better than the value already in `slot`.
fn better<'a>(slot: &mut (usize, &'a str), rank: usize, v: &'a str) {
    if rank < slot.0 {
        *slot = (rank, v);
    }
}

/// `$XDG_DATA_HOME/applications` first, then each of `$XDG_DATA_DIRS`: the first file with an id wins.
pub fn dirs() -> Vec<PathBuf> {
    let var = |k| env::var(k).ok().filter(|v: &String| !v.is_empty());
    let home = var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| format!("{h}/.local/share"))).into_iter();
    let sys = var("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let sys: Vec<String> = sys.split(':').filter(|d| !d.is_empty()).map(str::to_owned).collect();
    // Each directory once: flatpak and session scripts often add theirs to XDG_DATA_DIRS more than once.
    let mut seen = HashSet::new();
    home.chain(sys).filter(|d| seen.insert(d.clone())).map(|d| PathBuf::from(d).join("applications")).collect()
}

/// One `.desktop` file that parsed as an app to show, before the `TryExec` test.
pub struct Entry {
    pub id: String,
    pub file: String,
    pub app: App,
}

/// What a scan found: the entries, and the stamp of every directory and file it looked at, for `appcache`.
#[derive(Default)]
pub struct Scan {
    pub entries: Vec<Entry>,
    pub stamps: Vec<(String, String)>,
    /// A directory is there and could not be listed (a sandbox): good for this answer, not for a cache.
    pub unlisted: bool,
    seen: HashSet<String>,
}

/// Every app to show, sorted by name: from the cache when no directory or file changed since it was written, else
/// read from the `.desktop` files, and the cache rewritten.
pub fn scan() -> Vec<Item> {
    let dirs = dirs();
    let key = crate::appcache::key(&dirs);
    let entries = crate::appcache::load(&key).unwrap_or_else(|| {
        let (began, s) = (crate::cache::now(), scan_files(&dirs));
        crate::appcache::save(&key, &s, began);
        s.entries
    });
    let mut out: Vec<Item> = entries
        .into_iter()
        // Checked on every start: a program can be installed or removed without any .desktop file changing.
        .filter(|e| e.app.try_exec.is_empty() || cmds::exists(&e.app.try_exec))
        .map(|Entry { id, file, app: a }| {
            let action = Action::App { exec: a.exec, terminal: a.terminal, dir: a.dir, file };
            Item::new(a.name, a.generic, &a.keywords, format!("app:{id}"), action)
        })
        .collect();
    out.sort_by(|a, b| a.fname().cmp(b.fname()));
    out
}

/// Reads every `.desktop` file under `dirs`.
pub fn scan_files(dirs: &[PathBuf]) -> Scan {
    let locs = locales(&locale());
    let desktops: Vec<String> =
        env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().split(':').map(str::to_owned).collect();
    let mut s = Scan::default();
    for d in dirs {
        walk(d, d, &locs, &desktops, &mut s);
    }
    s
}

fn walk(base: &Path, dir: &Path, locs: &[String], desk: &[String], s: &mut Scan) {
    s.stamps.push((dir.to_string_lossy().into_owned(), crate::cache::stamp(dir)));
    let Ok(rd) = fs::read_dir(dir) else {
        s.unlisted |= dir.is_dir();
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            walk(base, &p, locs, desk, s);
            continue;
        }
        if p.extension().is_none_or(|x| x != "desktop") {
            continue;
        }
        // The desktop id: the path under applications/, with `/` as `-`. A hidden entry still claims its id.
        let id = p.strip_prefix(base).unwrap_or(&p).to_string_lossy().replace('/', "-");
        if !s.seen.insert(id.clone()) {
            continue;
        }
        let file = p.to_string_lossy().into_owned();
        s.stamps.push((file.clone(), crate::cache::stamp(&p)));
        let text = crate::cache::bytes(&p, 1 << 20).unwrap_or_default();
        let app = parse(&String::from_utf8_lossy(&text), locs, desk);
        s.entries.extend(app.map(|app| Entry { id, file, app }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BRAVE: &str = "[Desktop Entry]\nType=Application\nName=Brave Web Browser\nName[es]=Navegador Brave\n\
        GenericName=Web Browser\nGenericName[es]=Navegador web\nKeywords=internet;www;\nExec=brave %U\n\
        [Desktop Action new]\nName=Nueva ventana\nExec=brave --new-window\n";

    #[test]
    fn locales_from_lang() {
        assert_eq!(locales("es_PE.UTF-8"), ["es_PE", "es"]);
        assert_eq!(locales("sr_RS@latin"), ["sr_RS@latin", "sr_RS", "sr@latin", "sr"]);
        assert_eq!(locales("C.UTF-8"), Vec::<String>::new());
    }

    #[test]
    fn picks_best_locale_and_ignores_later_groups() {
        let a = parse(BRAVE, &locales("es_PE.UTF-8"), &[]).unwrap();
        assert_eq!((a.name.as_str(), a.generic.as_str()), ("Navegador Brave", "Navegador web"));
        // The untranslated name and generic name stay searchable: agents and scripts ask in English.
        assert_eq!((a.exec.as_str(), a.keywords.as_str()), ("brave %U", "internet www  Brave Web Browser Web Browser"));
        let c = parse(BRAVE, &[], &[]).unwrap();
        assert_eq!((c.name.as_str(), c.keywords.as_str()), ("Brave Web Browser", "internet www "));
    }

    #[test]
    fn hides_what_the_spec_hides() {
        let with = |extra: &str| {
            parse(&format!("[Desktop Entry]\nType=Application\nName=X\nExec=x\n{extra}"), &[], &["i3".into()])
        };
        assert!(with("").is_some());
        assert!(with("NoDisplay=true").is_none());
        assert!(with("Hidden=true").is_none());
        assert!(with("OnlyShowIn=GNOME;KDE;").is_none());
        assert!(with("OnlyShowIn=i3;").is_some());
        assert!(with("NotShowIn=i3;").is_none());
        assert!(parse("[Desktop Entry]\nType=Link\nName=X\nExec=x\n", &[], &[]).is_none());
    }

    #[test]
    fn unescapes_strings_but_keeps_exec_quoting() {
        assert_eq!(unescape(r#"a\sb\\c \"q\""#), r#"a b\c \"q\""#);
    }
}
