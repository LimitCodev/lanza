//! `--search` and `--all`: apps and `PATH` programs ranked together, the way the launcher does, exact names first.
//! Every path is checked on the spot, so a stale cache never shows a program that is gone.

use crate::{
    cmds, desktop, exec,
    item::{Action, Item},
    out, pkg, rank,
};
use std::io::{self, Write};

const CAP: usize = 20;

/// The programs of `list` whose name can match `toks`. A program matches by its name alone and most names cannot, so no item is
/// built for them. Folding an ASCII name is lowercasing it; other names go to `rank::tier` as they are.
pub fn programs(list: &[(String, usize)], toks: &[String]) -> impl Iterator<Item = Item> {
    let has = |hay: &[u8], t: &[u8]| t.is_empty() || hay.windows(t.len()).any(|w| w.eq_ignore_ascii_case(t));
    let may = move |n: &str| !n.is_ascii() || toks.iter().all(|t| has(n.as_bytes(), t.as_bytes()));
    let item =
        |(c, dir): &(String, usize)| Item::new(c.clone(), String::new(), "", String::new(), Action::Cmd { dir: *dir });
    list.iter().filter(move |(c, _)| may(c)).map(item)
}

/// The program an app starts, when it is there.
pub fn app_path(it: &Item) -> Option<String> {
    let Action::App { exec: e, file, .. } = &it.action else { return None };
    exec::argv(e, &it.name, file).first().and_then(|p| cmds::which(p))
}

/// An app's desktop file id.
pub fn app_id(it: &Item) -> Option<&str> {
    it.key.strip_prefix("app:")
}

/// Prints the matches for `words` (all of them when empty), at most `CAP` unless `all`, and returns how many matched.
pub fn run(o: &mut impl Write, words: &str, all: bool, json: bool) -> io::Result<usize> {
    let toks = rank::tokens(words);
    let items: Vec<Item> = desktop::scan().into_iter().chain(programs(&cmds::scan(), &toks)).collect();
    let whole = toks.join(" ");
    let mut found = rank::filter(&items, &toks);
    found.sort_by_key(|&i| items[i as usize].fname() != whole);
    let dirs = cmds::path_dirs();
    let mut rest = found.iter().map(|&i| &items[i as usize]);
    let hits: Vec<(&Item, Option<String>)> = rest
        .by_ref()
        .filter_map(|it| match it.action {
            // Gone since the list was cached: not shown.
            Action::Cmd { dir } => Some((it, Some(cmds::verify(&it.name, &dirs, dir)?))),
            _ => Some((it, app_path(it))),
        })
        .take(if all { usize::MAX } else { CAP })
        .collect();
    let more = rest.count();
    let owners = pkg::owners(&hits.iter().filter_map(|h| h.1.as_deref()).collect::<Vec<_>>());
    let mut owners = owners.iter();
    if !json {
        writeln!(o, "kind\tname\tpath\tpackage\tversion\tid")?;
    }
    for (it, path) in &hits {
        let owner = path.as_ref().and_then(|_| owners.next()?.as_ref());
        let app = matches!(it.action, Action::App { .. });
        let mut f = vec![
            ("kind", Some(if app { "app" } else { "cmd" })),
            ("name", Some(&it.name[..])),
            ("path", path.as_deref()),
            ("package", owner.map(|p| &p.0[..])),
            ("version", owner.map(|p| &p.1[..])),
            ("id", app_id(it)),
        ];
        if !json {
            writeln!(o, "{}", out::tsv(&f))?;
            continue;
        }
        if let Action::App { exec: e, terminal, file, .. } = &it.action {
            let terminal = if *terminal { "true" } else { "false" };
            f.extend([
                ("generic", Some(&it.sub[..])),
                ("exec", Some(e)),
                ("file", Some(file)),
                ("terminal", Some(terminal)),
            ]);
        }
        writeln!(o, "{}", out::json(&f))?;
    }
    // Said, not left to inference: an empty list or a cut one reads as "that is all" only to one who knows the rules.
    if !json && hits.is_empty() {
        writeln!(o, "# no match: {}", out::tsv(&[("", Some(words))]))?;
    } else if !json && more > 0 {
        writeln!(o, "# {more} more: lsinstalled --search --all {}", out::tsv(&[("", Some(words))]))?;
    }
    Ok(hits.len())
}
