//! `--audit`: what on this machine is not as its packages installed it, and the programs no package answers for. Every
//! file of every package is looked at; `check.rs` says which of them are read.

mod apk;
mod check;
mod digest;
mod dirs;
mod dpkg;
mod globs;
mod inflate;
mod pacman;
mod programs;
mod rpm;
mod times;

use crate::sys::prelude::*;
use crate::sys::{
    fmt::Write as _,
    io::{self, Write},
    path::Path,
};
use crate::{out, pkg};
use check::Audit;

/// What a line can say, the worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Altered,
    Gone,
    Unread,
    Unowned,
    Noexec,
    Config,
}

impl Kind {
    pub const ALL: [(Kind, &str); 6] = [
        (Kind::Altered, "altered"),
        (Kind::Gone, "gone"),
        (Kind::Unread, "unread"),
        (Kind::Unowned, "unowned"),
        (Kind::Noexec, "noexec"),
        (Kind::Config, "config"),
    ];
}

pub struct Row {
    pub kind: Kind,
    pub path: String,
    pub package: Option<(String, String)>,
    pub note: String,
}

/// Lines of one kind, unless all are asked for: a directory of documents that someone deleted must not hide the rest.
const CAP: usize = 100;

/// Prints what is not as installed, and the totals. `deep` reads every file; `all` prints every line. Returns whether
/// every file is known to be as its package installed it, edited configuration aside.
pub fn run(o: &mut impl Write, all: bool, deep: bool, json: bool) -> io::Result<bool> {
    let root = Path::new("/");
    let mut a = Audit::new(root, deep);
    pacman::audit(&mut a);
    dpkg::audit(&mut a);
    apk::audit(&mut a);
    rpm::audit(&mut a);
    programs::audit(&mut a);
    a.rows.sort_by(|x, y| (x.kind, &x.path).cmp(&(y.kind, &y.path)));
    let clean = sure(&a) && pkg::unread(root).is_none() && a.rows.iter().all(|r| r.kind > Kind::Unread);

    if !json {
        writeln!(o, "kind\tpath\tpackage\tversion\tnote")?;
    }
    let mut line = |kind: &str, r: [&str; 4]| {
        let keys = ["path", "package", "version", "note"];
        let mut f = vec![("kind", Some(kind))];
        f.extend(keys.into_iter().zip(r.map(Some)));
        writeln!(o, "{}", if json { out::json(&f) } else { out::tsv(&f) })
    };
    let mut hidden = String::new();
    for (k, name) in Kind::ALL {
        let of = a.rows.iter().filter(|r| r.kind == k);
        // Edited configuration is what it is for: counted, and told when all is asked for.
        let cap = if all {
            usize::MAX
        } else if k == Kind::Config {
            0
        } else {
            CAP
        };
        for r in of.clone().take(cap) {
            let (p, v) = r.package.as_ref().map_or(("", ""), |p| (&p.0, &p.1));
            line(name, [&r.path, p, v, &r.note])?;
        }
        let more = of.skip(cap).count();
        if more > 0 {
            let _ = write!(hidden, "; not shown: {more} {name}, see lsinstalled --audit --all");
        }
    }
    line("total", ["", "", "", &(total(&a, root) + &hidden)])?;
    Ok(clean)
}

/// Whether nothing kept the packages that are read from being looked at whole.
fn sure(a: &Audit) -> bool {
    a.whole && !a.busy && a.packages > 0 && a.undigested.is_empty()
}

/// How much was looked at, how, and what this answer does not cover.
fn total(a: &Audit, root: &Path) -> String {
    let mut t = format!("{} files of {} packages: {} compared", a.files, a.packages, a.compared);
    if a.vouched > 0 {
        let _ = write!(t, ", {} not changed since their package was installed", a.vouched);
    }
    if a.unknown > 0 {
        let _ = write!(t, ", {} with nothing recorded to compare", a.unknown);
    }
    if a.packages == 0 {
        t += "; no package database was found";
    }
    if !a.undigested.is_empty() {
        let _ = write!(t, "; no digest that can be used for files of {}", a.undigested.join(" "));
    }
    if a.dpkg > 0 {
        t += "; dpkg records neither permissions nor owners";
    }
    if !a.whole {
        t += "; the package database could not be read whole";
    }
    if a.busy {
        t += "; a package manager is at work: ask again when it ends";
    }
    if let Some(m) = pkg::unread(root) {
        let _ = write!(t, "; {m} packages are not read");
    }
    t
}

#[cfg(test)]
mod tests;
