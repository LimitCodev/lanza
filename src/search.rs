//! `--search` and `--all`: apps and `PATH` programs ranked together, the way the launcher does, exact names first.
//! Every path is checked on the spot, so a stale cache never shows a program that is gone.

use crate::sys::io::{self, Write};
use crate::sys::path::Path;
use crate::sys::prelude::*;
use crate::{
    cmds, desktop, exec,
    item::{Action, Item},
    needle, out, pkg, rank,
};

const CAP: usize = 20;

/// The programs of `list` whose name can match `toks`. A program matches by its name alone and most names cannot, so no
/// item is built for them.
pub fn programs(list: &[(String, usize)], toks: &[String]) -> impl Iterator<Item = Item> {
    let item =
        |(c, dir): &(String, usize)| Item::new(c.clone(), String::new(), "", String::new(), Action::Cmd { dir: *dir });
    list.iter().filter(move |(c, _)| needle::may(c, toks)).map(item)
}

/// The program an app's `Exec` line names, there or not.
pub fn app_program(it: &Item) -> Option<String> {
    let Action::App { exec: e, file, .. } = &it.action else { return None };
    exec::program(&exec::argv(e, &it.name, file)).map(str::to_owned)
}

/// Whether an app is started with variables of the loader that whoever asks does not have.
pub fn sets_loader(it: &Item) -> bool {
    let Action::App { exec: e, file, .. } = &it.action else { return false };
    exec::argv(e, &it.name, file).iter().any(|a| a.starts_with("LD_"))
}

/// The program an app starts, when it is there.
pub fn app_path(it: &Item) -> Option<String> {
    cmds::which(&app_program(it)?)
}

/// The files whose owners `owner` needs to tell the package of `it`: its `.desktop` file and the program it starts.
pub fn owned_as(it: &Item, path: Option<&str>) -> [String; 2] {
    let file = if let Action::App { file, .. } = &it.action { file.clone() } else { String::new() };
    [file, path.unwrap_or_default().into()]
}

/// The package of an app or program that runs `path`, from the owners of its two files. An app belongs to the package of
/// its `.desktop` file, else to that of its program (the spreadsheet of `libreoffice-calc` starts the `libreoffice` of
/// another package), unless that only runs others (flatpak, sh). When no package owns the program, none is named:
/// `path` may be another file of that name, earlier in `PATH`, and a package must not vouch for it.
pub fn owner(app: bool, path: Option<&str>, [file, prog]: [pkg::Owner; 2]) -> pkg::Owner {
    if path.is_some() && prog.is_none() {
        return None;
    }
    let base = path.and_then(|p| p.rsplit('/').next());
    let runner = app && matches!(base, Some("flatpak" | "snap" | "sh" | "bash" | "env"));
    file.or(prog.filter(|_| !runner))
}

/// An app's desktop file id.
pub fn app_id(it: &Item) -> Option<&str> {
    it.key.strip_prefix("app:")
}

/// Prints the matches for `words` (all of them when empty), at most `CAP` unless `all`, and returns how many matched.
pub fn run(o: &mut impl Write, words: &str, all: bool, json: bool) -> io::Result<usize> {
    let toks = rank::tokens(words);
    let asked = [toks];
    let toks = &asked[0];
    let items: Vec<Item> =
        desktop::matching(&asked).into_iter().chain(programs(&cmds::matching(&asked), toks)).collect();
    let found = rank::filter(&items, toks);
    let dirs = cmds::path_dirs();
    let mut rest = found.iter().map(|&i| &items[i as usize]);
    let hits: Vec<(&Item, Option<String>)> = rest
        .by_ref()
        .filter_map(|it| match it.action {
            // Gone since the list was cached: not shown.
            Action::Cmd { dir } => Some((it, Some(cmds::verify(&it.name, dirs, dir)?))),
            _ => Some((it, app_path(it))),
        })
        .take(if all { usize::MAX } else { CAP })
        .collect();
    let more = rest.count();
    let files: Vec<String> = hits.iter().flat_map(|(it, p)| owned_as(it, p.as_deref())).collect();
    let owners = pkg::owners(&files.iter().map(String::as_str).collect::<Vec<_>>());
    if !json {
        writeln!(o, "kind\tname\tpath\tpackage\tversion\tid")?;
    }
    let (mut owners, mut unowned) = (owners.into_iter(), false);
    for (it, path) in &hits {
        let app = matches!(it.action, Action::App { .. });
        let own = owner(app, path.as_deref(), [owners.next().flatten(), owners.next().flatten()]);
        let owner = own.as_ref();
        unowned |= owner.is_none() && owned_as(it, path.as_deref()).iter().any(|f| pkg::could_have(f));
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
    if let Some(b) = Some(()).filter(|()| unowned && !json).and_then(|()| pkg::blind(Path::new("/"))) {
        writeln!(o, "# {b}")?;
    }
    // Said, not left to inference: an empty list or a cut one reads as "that is all" only to one who knows the rules.
    if !json && hits.is_empty() {
        let words = out::tsv(&[("", Some(words))]);
        writeln!(o, "# no match: {words} (packages are not searched: ask for one by its name)")?;
    } else if !json && more > 0 {
        let again = format!("{}--search --all {}", out::root(), out::shell(words));
        writeln!(o, "# {more} more: lsinstalled {}", out::tsv(&[("", Some(&again))]))?;
    } else if more > 0 {
        // Beside the objects, which are all that stdout has. Nobody to tell when that fails.
        let _ = writeln!(io::stderr(), "lsinstalled: {more} more: add --all");
    }
    Ok(hits.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_package_vouches_only_for_a_program_some_package_owns() {
        let own = |f: Option<&str>, p: Option<&str>, path| {
            let o = |n: Option<&str>| n.map(|n| (n.to_owned(), "1".to_owned()));
            owner(true, path, [o(f), o(p)]).map(|o| o.0)
        };
        assert_eq!(own(Some("calc"), Some("office"), Some("/usr/bin/office")).as_deref(), Some("calc"));
        assert_eq!(own(None, Some("wine"), Some("/usr/bin/wine")).as_deref(), Some("wine"));
        assert_eq!(own(Some("scrcpy"), Some("bash"), Some("/bin/sh")).as_deref(), Some("scrcpy"));
        assert_eq!(own(None, Some("flatpak"), Some("/usr/bin/flatpak")), None);
        assert_eq!(own(Some("alacritty"), None, Some("/tmp/evil/alacritty")), None);
        assert_eq!(own(Some("gone"), None, None).as_deref(), Some("gone"), "its program is not there");
    }
}
