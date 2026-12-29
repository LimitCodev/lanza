//! What the note of an answer says beside it: the programs a package brings, where a link leads, what else to ask.

use super::Answer;
use crate::sys::prelude::*;
use crate::sys::{fs, io::ErrorKind, path::Path};
use crate::{cmds, item::Item, origin, out, pkg, rank, search};

/// What a package's `programs` amount to: the one program its name stands for, or a list to choose from.
pub fn brings(programs: &[String]) -> (Option<String>, String) {
    if programs.is_empty() {
        return (None, "no programs".into());
    }
    let base = |p: &str| p.rsplit('/').next().unwrap_or(p).to_owned();
    // Started by name: on `PATH`, runnable, and not hidden by another file of that name.
    let real = |p: &str| fs::canonicalize(p).ok();
    let named: Vec<(String, String)> = programs
        .iter()
        .filter_map(|p| Some((base(p), cmds::which(&base(p)).filter(|q| real(q) == real(p))?)))
        .collect();
    match &named[..] {
        [] => (None, format!("programs this user cannot start by name: {}", some(programs, 12))),
        [(n, p)] => (Some(p.clone()), format!("runs as {n}")),
        _ => (None, format!("programs: {}", some(&named.into_iter().map(|n| n.0).collect::<Vec<_>>(), 12))),
    }
}

/// The first `n` of `v`, and how many are left out.
pub fn some(v: &[String], n: usize) -> String {
    let more = if v.len() > n { format!(", +{} more", v.len() - n) } else { String::new() };
    let names: Vec<_> = v.iter().take(n).map(|n| out::name(n)).collect();
    names.join(", ") + &more
}

/// For a missing name, what a search would show, or how much: without it, a reader has to run one to be sure.
pub fn partial(query: &str, apps: &[Item], progs: &[(String, usize)]) -> Option<String> {
    let toks = rank::tokens(query);
    let hit = |it: &Item| rank::tier(it, &toks).is_some();
    let apps = apps.iter().filter(|it| hit(it)).map(|it| it.name.clone());
    let mut names: Vec<String> = apps.chain(search::programs(progs, &toks).filter(hit).map(|it| it.name)).collect();
    names.sort_unstable();
    names.dedup();
    match names.len() {
        0 => None,
        1..=3 => Some(format!("partial matches: {}", some(&names, 3))),
        n => Some(format!("partial matches: {n}, see lsinstalled {}--search {}", out::root(), out::shell(query))),
    }
}

/// For a missing name that no program or package can have: what was asked, and how to ask it.
pub fn odd(query: &str) -> Option<String> {
    // As npm and Homebrew write it.
    let at = query.rfind('@').filter(|i| query[i + 1..].starts_with(|c: char| c.is_ascii_digit()));
    if let Some(i) = query.find(['<', '>', '=']).or(at).filter(|i| *i > 0) {
        let name = query[..i].trim_end_matches(['~', '!', ' ']);
        return Some(format!("names are asked without a version: lsinstalled {}", out::shell(name)));
    }
    query.contains(char::is_whitespace).then(|| "asked as one name, with its spaces".into())
}

/// Where the link `path` of one package leads to a program of another, whose version is the one that runs: Arch's `java`
/// belongs to `java-runtime-common`. Only what leaves its directory, as `sh` does not on its way to `bash`.
pub fn leads(path: &str, package: &str) -> Option<String> {
    let to = fs::read_link(path).ok()?;
    let to = to.to_str()?;
    // Every program of every snap is a link to `snap`, which starts the one of that name: its version is of no use.
    (to.contains('/') && !to.ends_with("/bin/snap")).then_some(())?;
    let real = fs::canonicalize(path).ok()?;
    let real = real.to_str()?;
    let (name, version) = pkg::owners(&[real]).pop().flatten().filter(|o| o.0 != package)?;
    Some(format!("leads to {}, of {} {}", out::name(real), out::name(&name), out::name(&version)))
}

/// Whether this user is not let as far as `p`, there or not.
pub fn shut(p: &str) -> bool {
    fs::metadata(p).is_err_and(|e| e.kind() == ErrorKind::PermissionDenied)
}

/// For a missing name, the first directory of `PATH` that this user cannot look into.
pub fn closed(dirs: &[String]) -> Option<String> {
    let d = dirs.iter().find(|d| shut(&format!("{d}/.")))?;
    Some(format!("this user cannot look into {d}, on PATH: it may be there"))
}

/// For a missing name, that it may be a package all the same; `whole`, whether every database that is read was so to its end, and
/// `store`, whether Nix's was gone through.
pub fn unread(whole: bool, store: bool) -> Option<String> {
    let root = Path::new("/");
    match pkg::unread(root) {
        Some(m) if m != "Nix" || !store => Some(format!("{m} packages are not read: it may be one")),
        _ if !whole => Some(format!("{}: it may be a package", pkg::PART)),
        Some(_) => None,
        None => pkg::blind(root).map(|b| b + ": it may be a package"),
    }
}

/// Says of each answer with a file and no package what brought it, or why there is none: whoever reads `-` cannot tell "of
/// no package" from "not known", and asks the package manager.
pub fn unowned(out: &mut [Answer]) {
    let mut unowned: Vec<&mut Answer> = out.iter_mut().filter(|a| a.package.is_none() && a.path.is_some()).collect();
    if unowned.is_empty() {
        return;
    }
    // What is not in Nix's store is not of Nix.
    let blind = pkg::blind(Path::new("/")).filter(|b| !b.starts_with("Nix "));
    let paths: Vec<&str> = unowned.iter().filter_map(|a| a.path.as_deref()).collect();
    let origins = origin::of(&paths);
    for (a, origin) in unowned.iter_mut().zip(origins) {
        let why = match &blind {
            Some(b) => a.files.iter().any(|f| pkg::could_have(f)).then_some(&b[..]),
            None if pkg::partial() => Some(pkg::PART),
            None => origin.is_none().then_some("no system package has it"),
        };
        let notes: Vec<String> = a.note.take().into_iter().chain(origin).chain(why.map(str::to_owned)).collect();
        a.note = (!notes.is_empty()).then(|| notes.join("; "));
    }
}
