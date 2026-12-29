//! `--state` and `--since`: what is installed in one short name, and what changed since. An agent that comes back, or one that
//! is about to change something, asks for the difference instead of reading a thousand lines again.
//!
//! A state is every package with its version and every program on `PATH` that none of those has (`state/take.rs`). Its name
//! is the start of the SHA-256 of that, and the state is kept among the caches under it (`state/kept.rs`). Nothing is
//! named that was not seen whole: a package missing from a list cut short would be told as removed.

mod changes;
mod kept;
mod record;
pub mod starts;
mod take;

use crate::sys::prelude::*;
use crate::sys::{
    env,
    fmt::Write as _,
    io::{self, Write},
    path::Path,
};
use crate::{
    pkg,
    report::{self, CAP},
};
use changes::{KINDS, rows};
pub use kept::is_id;
use record::What;
use take::{Taken, take};

/// Prints the name of what is installed now; `since`, what changed after that name was given too. Returns whether
/// nothing did, or for a name alone, whether there is one; `None` when `since` is not kept.
pub fn run(o: &mut impl Write, since: Option<&str>, all: bool, json: bool) -> io::Result<Option<bool>> {
    let before = since.and_then(kept::load);
    let today = take::dirs();
    let home = env::var("HOME").ok().filter(|h| h.starts_with('/'));
    let now = match &before {
        Some(b) => take(&b.dirs(), b.home()),
        None => take(&today, home.as_deref()),
    };
    let before = match (since, before, &now) {
        // Never kept, or thrown away, and still what is installed.
        (Some(id), None, Ok(n)) if n.state.id() == id => Some(n.state.clone()),
        (Some(_), None, _) => return Ok(None),
        (_, b, _) => b,
    };
    // Taken inside a sandbox that hides the package database, and outside: every package would have come or gone, and every
    // program with it.
    let apart = matches!((&before, &now), (Some(b), Ok(n)) if b.has_packages() != n.state.has_packages());
    let changes = match (&before, &now) {
        (Some(b), Ok(n)) if !apart => rows(b, n),
        _ => Vec::new(),
    };
    let cap = |_| if all { usize::MAX } else { CAP };
    let again = format!("lsinstalled --since {} --all", since.unwrap_or_default());
    let hidden = report::rows(o, &changes, &KINDS, cap, &again, json)?;
    // The one asked about goes on being asked about: it is among the newest too.
    let _ = before.as_ref().map(kept::save);
    let elsewhere = before.as_ref().is_some_and(|b| b.dirs() != today);
    let another = before.as_ref().is_some_and(|b| b.home() != home.as_deref());
    let same = now.is_ok() && changes.is_empty() && !elsewhere && !another && !apart;
    let (id, mut note) = match &now {
        Ok(n) => (n.state.id(), about(n)),
        Err(why) => (String::new(), format!("not known: {why}")),
    };
    if since.is_some() && same {
        note.insert_str(0, "same; ");
    }
    if apart {
        note += "; not compared: only one of the two has packages";
    }
    if elsewhere {
        note += "; PATH leads to other directories now, not looked at: take a new --state";
    }
    if another {
        note += "; HOME is another one now, not looked at: take a new --state";
    }
    if now.is_ok_and(|n| !kept::save(&n.state)) {
        note += "; not kept: its file in the cache could not be written, set XDG_CACHE_HOME to a directory that can";
    }
    report::last(o, "state", &id, &(note + &hidden), json)?;
    Ok(Some(same))
}

/// The last line: what the state is of, and what it does not cover.
fn about(t: &Taken) -> String {
    let count = |w, f: &dyn Fn(&str) -> bool| t.state.records.iter().filter(|r| r.what == w && f(&r.value)).count();
    // A link to a package's program is no program more.
    let (own, links) = (count(What::Program, &|v| !v.starts_with('-')), count(What::Program, &|v| v.starts_with('-')));
    let many = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    let links = if links > 0 { format!(" and {}", many(links, "link")) } else { String::new() };
    let starts = count(What::Start, &|_| true);
    let mut s = format!(
        "{}, {}{links} of no package, {} that start{} something",
        many(count(What::Package, &|_| true), "package"),
        many(own, "program"),
        many(starts, "file"),
        if starts == 1 { "s" } else { "" }
    );
    let shut = count(What::Directory, &|v| v == "shut");
    if shut > 0 {
        let _ = write!(s, "; {shut} directories of PATH this user cannot list");
    }
    if let Some(m) = pkg::unread(Path::new("/")) {
        let _ = write!(s, "; {m} packages are not read");
    } else if let Some(b) = pkg::blind(Path::new("/")) {
        s = s + "; " + &b;
    }
    s
}

#[cfg(test)]
mod tests;
