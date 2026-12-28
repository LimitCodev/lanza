//! `--audit`: what on this machine is not as its packages installed it, and the programs no package answers for. Every
//! file of every package is looked at; `check.rs` says which of them are read.

mod apk;
pub mod caps;
mod check;
pub(crate) mod digest;
mod dirs;
mod dpkg;
mod globs;
mod inflate;
mod mounts;
mod pacman;
mod portage;
pub(crate) mod programs;
mod raised;
mod rpm;
mod split;
pub(crate) mod times;
mod xbps;

use crate::sys::prelude::*;
use crate::sys::{
    fmt::Write as _,
    io::{self, Write},
    path::Path,
};
use crate::{
    out, pkg,
    report::{self, CAP},
};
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

type Row = report::Row<Kind>;

/// Prints what is not as installed, and the totals. `deep` reads every file, and looks everywhere for
/// programs that run with more rights; `all` prints every line. Returns whether
/// every file is known to be as its package installed it, edited configuration aside.
pub fn run(o: &mut impl Write, all: bool, deep: bool, json: bool) -> io::Result<bool> {
    let root = Path::new("/");
    let mut a = Audit::new(root, deep);
    a.beside = Some(programs::audit);
    pacman::audit(&mut a);
    dpkg::audit(&mut a);
    let image = dpkg::distroless(&mut a);
    apk::audit(&mut a);
    rpm::audit(&mut a);
    portage::audit(&mut a);
    xbps::audit(&mut a);
    // Without packages it is still to be done.
    if let Some(programs) = a.beside.take() {
        programs(&mut a);
    }
    let (everywhere, searched) = if deep { raised::audit(&mut a, all) } else { (String::new(), true) };
    // Of two lines of one kind and path, that of a package first, and those in the order of the packages.
    a.rows.sort_by(|x, y| (x.kind, &x.path, x.package.is_none()).cmp(&(y.kind, &y.path, y.package.is_none())));
    let clean = searched && sure(&a) && pkg::unread(root).is_none() && a.rows.iter().all(|r| r.kind > Kind::Unread);

    // Edited configuration is what it is for, and an image leaves files out: counted, and told when all is asked for.
    let count = |k| k == Kind::Config || image && k == Kind::Gone;
    let cap = |k| if all { usize::MAX } else { [CAP, 0][usize::from(count(k))] };
    let hidden = report::rows(o, &a.rows, &Kind::ALL, cap, &format!("lsinstalled {}--audit --all", out::root()), json)?;
    report::last(o, "total", "", &(total(&a, root) + &everywhere + &hidden), json)?;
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
    for m in (a.dpkg > 0).then_some("dpkg").iter().chain(&a.unmoded) {
        let _ = write!(t, "; {m} records neither permissions nor owners");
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
