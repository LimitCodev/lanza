//! Is each of these names installed: one answer per name, in the order asked, the missing ones included. A name is a
//! file, a program on `PATH`, an app, or a package; the first that fits answers, and every path is checked on the spot.

use crate::sys::prelude::*;
use crate::sys::{fmt::Write as _, fs};
use crate::{
    cmds, desktop,
    fold::fold,
    item::{Action, Item},
    offpath, out, pkg, rank, search, why, wrapper,
};

mod notes;
pub use notes::some;
use notes::{brings, closed, dangling, leads, listed, odd, partial, shut, unowned, unread};

pub struct Answer {
    pub query: String,
    /// `cmd`, `app`, `pkg`, `noexec` or `missing`; the command's help says what each means.
    pub kind: &'static str,
    /// The file that runs.
    pub path: Option<String>,
    /// The package that owns `path`, or that has the name asked, and its version.
    pub package: Option<(String, String)>,
    /// The files whose owner is asked for (for an app, see `search::owner`), while `package` is not known.
    files: Vec<String>,
    /// Whether starting `path` is known to fail.
    broken: bool,
    /// Whether it is started with loader's variables of its own: `Exec=env LD_LIBRARY_PATH=...`.
    elsewhere: bool,
    /// For a reader: other copies, the program that runs, why it does not.
    pub note: Option<String>,
}

impl Answer {
    fn new(query: &str, kind: &'static str, path: Option<String>, note: Option<String>) -> Self {
        let files = path.iter().cloned().collect();
        Answer { query: query.into(), kind, path, package: None, files, broken: false, elsewhere: false, note }
    }

    /// Installed and usable: not missing, not a program that does not run, not an app whose program is gone or
    /// does not, not a package whose program of that name is not on `PATH`.
    pub fn usable(&self) -> bool {
        !self.broken && matches!((self.kind, &self.path), ("cmd" | "app", Some(_)) | ("pkg", _))
    }
}

/// The answers for `names`, in order.
pub fn find(names: &[String]) -> Vec<Answer> {
    let dirs = cmds::path_dirs();
    let mut out: Vec<Answer> = names
        .iter()
        .map(|n| if n.contains('/') { file(n) } else { program(n, n, dirs) })
        .map(|(n, a)| a.unwrap_or_else(|| Answer::new(n, "missing", None, None)))
        .collect();
    // Most calls ask for programs that are there and stop here, without reading the app and program lists.
    if out.iter().any(open) {
        // Of the thousands of programs and apps, only those that some open name is, in another case, or is part of.
        let asked: Vec<_> = out.iter().filter(|a| open(a)).map(|a| rank::tokens(&a.query)).collect();
        let apps = desktop::matching(&asked);
        let progs = cmds::matching(&asked);
        let mut gone = Vec::new();
        for (i, a) in out.iter_mut().enumerate().filter(|(_, a)| open(a)) {
            let other_case = || {
                let (n, _) = progs.iter().find(|(n, _)| n.eq_ignore_ascii_case(&a.query))?;
                program(&a.query, n, dirs).1
            };
            let mut found = app(&a.query, &apps);
            if found.as_ref().is_some_and(|b| b.path.is_none()) {
                gone.extend(found.take().map(|b| (i, b)));
            }
            if let Some(b) = found.or_else(other_case) {
                *a = b;
            }
        }
        let whole = packages(&mut out);
        // An app left behind without its program answers when nothing else has its name.
        for (i, b) in gone {
            if open(&out[i]) {
                out[i] = b;
            }
        }
        let left: Vec<&str> = out.iter().filter(|a| open(a)).map(|a| &a.query[..]).collect();
        let stored = pkg::nix::stored(&left);
        let unread = unread(whole, stored.is_some());
        let mut stored = stored.into_iter().flatten();
        let closed = closed(dirs);
        for a in out.iter_mut().filter(|a| open(a)) {
            let stored = stored.next().flatten();
            if let Some(Ok(there) | Err(there)) = offpath::find(&a.query, names.len()) {
                a.note = Some(dangling(&a.query, dirs).map_or_else(|| there.clone(), |d| format!("{d}; {there}")));
                continue;
            }
            let notes: Vec<String> = dangling(&a.query, dirs)
                .into_iter()
                .chain(partial(&a.query, &apps, &progs))
                .chain(odd(&a.query))
                .chain(stored)
                .chain(closed.clone())
                .chain(unread.clone())
                .collect();
            a.note = (!notes.is_empty()).then(|| notes.join("; "));
        }
    }
    let mut libs = why::Libs::default();
    for a in out.iter_mut().filter(|a| a.usable()) {
        does_it_start(a, &mut libs);
    }
    for a in out.iter_mut().filter(|a| a.kind == "noexec" && !a.query.contains('/')) {
        if let Some(Ok(there)) = offpath::find(&a.query, names.len()) {
            a.note = Some(a.note.take().map_or_else(|| there.clone(), |n| format!("{n}; {there}")));
        }
    }
    let files: Vec<&str> = out.iter().flat_map(|a| &a.files).map(String::as_str).collect();
    let owners = pkg::owners(&files);
    assign(&mut out, owners);
    for a in out.iter_mut().filter(|a| a.kind == "cmd") {
        if let (Some(path), Some((name, _))) = (&a.path, &a.package)
            && let Some(there) = leads(path, name)
        {
            a.note = Some(a.note.take().map_or_else(|| there.clone(), |n| format!("{n}; {there}")));
        }
    }
    unowned(&mut out);
    out
}

/// Looks inside the program of an answer: one that cannot start is `noexec`, and an app or package says so. Of a script that
/// does, what it hands over to.
fn does_it_start(a: &mut Answer, libs: &mut why::Libs) {
    let Some(path) = a.path.as_deref() else { return };
    let mut script = false;
    libs.elsewhere = a.elsewhere;
    let Some(why) = why::inside(path, &mut script, libs) else {
        if let Some(to) = (script && a.kind == "cmd").then(|| wrapper::note(path)).flatten() {
            a.note = Some(a.note.take().map_or_else(|| to.clone(), |n| format!("{to}; {n}")));
        }
        return;
    };
    let why = if a.kind == "cmd" { format!("there, but {why}") } else { format!("its program does not run: {why}") };
    let old = a.note.take();
    // The reason first for a program, whose note may go on with a list of copies.
    let notes = if a.kind == "cmd" { [Some(why), old] } else { [old, Some(why)] };
    a.note = Some(notes.into_iter().flatten().collect::<Vec<_>>().join("; "));
    a.broken = true;
    if a.kind == "cmd" {
        a.kind = "noexec";
    }
}

/// Gives each answer its package, from the `owners` of all their files in order. Every owner is taken, needed or not:
/// one left behind would go to the next name.
fn assign(out: &mut [Answer], owners: Vec<pkg::Owner>) {
    let mut owners = owners.into_iter();
    for a in out {
        let mut own: Vec<pkg::Owner> = owners.by_ref().take(a.files.len()).collect();
        let last = own.pop().flatten();
        let own =
            if a.kind == "app" { search::owner(true, a.path.as_deref(), [own.pop().flatten(), last]) } else { last };
        a.package = a.package.take().or(own);
    }
}

/// A name nothing has answered yet. A file that is not there is settled: only that file was asked about.
fn open(a: &Answer) -> bool {
    a.kind == "missing" && !a.query.contains('/')
}

fn file(p: &str) -> (&str, Option<Answer>) {
    let there = fs::metadata(p).is_ok_and(|m| m.is_file());
    let a = match cmds::which(p) {
        Some(q) => Some(Answer::new(p, "cmd", Some(q), None)),
        None if shut(p) => {
            let note = "this user cannot look into its directory: it may be there";
            Some(Answer::new(p, "missing", None, Some(note.into())))
        }
        None if there => Some(Answer::new(p, "noexec", Some(p.into()), Some(why::denied(p)))),
        None => dangling(p, &[]).or_else(|| listed(p)).map(|note| Answer::new(p, "missing", None, Some(note))),
    };
    (p, a)
}

/// The program `name`, asked for as `query`: the first copy in `PATH` that runs, the others in the note.
fn program<'a>(query: &'a str, name: &str, dirs: &[String]) -> (&'a str, Option<Answer>) {
    let mut copies = cmds::copies(name, dirs);
    if copies.is_empty() {
        return (query, None);
    }
    let first = copies.iter().position(|c| c.1);
    let (path, _) = copies.remove(first.unwrap_or(0));
    let mut notes = Vec::new();
    if name != query {
        notes.push(format!("runs as {name}"));
    }
    if first.is_none() {
        notes.push(why::denied(&path));
    }
    if !copies.is_empty() {
        let kind = |runs| if runs { "shadowed" } else { "noexec" };
        let list: Vec<String> = copies.iter().map(|(p, runs)| format!("{} ({})", out::name(p), kind(*runs))).collect();
        notes.push(format!("also {}", list.join(", ")));
    }
    let note = (!notes.is_empty()).then(|| notes.join("; "));
    (query, Some(Answer::new(query, if first.is_some() { "cmd" } else { "noexec" }, Some(path), note)))
}

/// The app shown as `query`, or called so before translation, case and accents aside: one that starts, if any does.
fn app(query: &str, apps: &[Item]) -> Option<Answer> {
    let q: String = fold(query).into_iter().collect();
    let original = |it: &Item| {
        // The untranslated name is among the keywords: few files are read.
        let Action::App { file, .. } = &it.action else { return false };
        it.fkeys.contains(&q[..]) && desktop::untranslated(file).is_some_and(|n| fold(&n).into_iter().eq(q.chars()))
    };
    let mut named: Vec<&Item> = apps.iter().filter(|it| it.fname() == q).collect();
    if named.is_empty() {
        named = apps.iter().filter(|it| original(it)).collect();
    }
    let first = *named.first()?;
    let (it, path) = named.into_iter().find_map(|it| Some((it, Some(search::app_path(it)?)))).unwrap_or((first, None));
    let mut notes = vec![format!("desktop id {}", search::app_id(it).unwrap_or_default())];
    if path.is_none() {
        let name = search::app_program(it).unwrap_or_default();
        notes.push(match offpath::find(&name, 1).filter(|_| !name.contains('/')) {
            Some(Ok(there) | Err(there)) => format!("its program is {there}"),
            None => format!("its program is not there: {}", out::name(&name)),
        });
    }
    let files = search::owned_as(it, path.as_deref()).into();
    let new = Answer::new(query, "app", path, Some(notes.join("; ")));
    Some(Answer { files, elsewhere: search::sets_loader(it), ..new })
}

/// Answers the names still open that are installed packages, with the programs each one brings. Whether every package
/// could be read.
fn packages(out: &mut [Answer]) -> bool {
    let names: Vec<&str> = out.iter().filter(|a| open(a)).map(|a| &a.query[..]).collect();
    let (found, whole) = pkg::named(&names);
    let mut found = found.into_iter();
    for a in out.iter_mut().filter(|a| open(a)) {
        let Some(p) = found.next().flatten().or_else(|| pkg::nix::named(&a.query)) else {
            if let Some((what, mut versions)) = pkg::bypath::named(&a.query) {
                let version = versions.remove(0);
                let mut note =
                    if versions.is_empty() { what } else { format!("{what}; also installed: {}", some(&versions, 12)) };
                if let Some(Ok(there) | Err(there)) = offpath::find(&a.query, 1) {
                    let _ = write!(note, "; {there}");
                }
                *a = Answer {
                    package: Some((a.query.clone(), version)),
                    ..Answer::new(&a.query, "pkg", None, Some(note))
                };
            }
            continue;
        };
        let (path, mut note) = brings(&p.programs);
        // It has a program of the name asked, and that name starts nothing.
        let broken = p
            .programs
            .iter()
            .filter_map(|f| f.rsplit('/').next())
            .any(|f| f.eq_ignore_ascii_case(&a.query) && !cmds::exists(f));
        if !p.others.is_empty() {
            let _ = write!(note, "; also installed: {}", some(&p.others, 12));
        }
        *a = Answer {
            package: Some((p.name, p.version)),
            files: Vec::new(),
            broken,
            ..Answer::new(&a.query, "pkg", path, Some(note))
        };
    }
    whole
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_name_gets_the_owner_of_its_own_files() {
        let answer = |kind, files: &[&str]| Answer {
            files: files.iter().map(|&f| f.into()).collect(),
            ..Answer::new("x", kind, files.last().map(|&f| f.into()), None)
        };
        let mut out = [
            answer("app", &["/a.desktop", "/usr/bin/a"]),
            answer("missing", &[]),
            answer("cmd", &["/home/u/mine"]),
            answer("app", &["/home/u/b.desktop", "/usr/bin/b"]),
            answer("cmd", &["/usr/bin/git"]),
        ];
        let o = |n: &str| Some((n.to_owned(), "1".to_owned()));
        assign(&mut out, vec![o("a"), o("a-cli"), None, None, o("b"), o("git")]);
        let got = out.map(|a| a.package.map_or("-".into(), |p| p.0));
        assert_eq!(got, ["a", "-", "-", "b", "git"]);
    }
}
