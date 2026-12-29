//! `--state` and `--since`: what is installed in one short name, and what changed since. An agent that comes back, or one that
//! is about to change something, asks for the difference instead of reading a thousand lines again.
//!
//! A state is every package with its version and every program on `PATH` that none of those has (`state/take.rs`). Its name
//! is the start of the SHA-256 of that, and the state is kept among the caches under it (`state/kept.rs`). Nothing is
//! named that was not seen whole: a package missing from a list cut short would be told as removed.

mod changes;
mod content;
mod kept;
mod record;
pub mod starts;
mod take;

use crate::sys::prelude::*;
use crate::sys::{env, error::Error, fmt::Write as _, io::Write, path::Path};
use crate::{
    out, pkg,
    report::{self, CAP},
};
use changes::{KINDS, rows};
use content::by_content;
pub use kept::is_id;
use record::{Record, State, What};
use take::{Taken, take};

/// Prints the name of what is installed now; `since`, what changed after that name was given too. Returns whether
/// nothing did, or for a name alone, whether there is one. An error when `since` is not kept, or is of the other kind.
pub fn run(o: &mut impl Write, since: Option<&str>, all: bool, json: bool) -> Result<bool, Box<dyn Error>> {
    let root = out::root();
    let before = since.and_then(kept::load);
    let unknown = || {
        format!(
            "no such state is kept here: take one with {}{root}--state",
            if by_content() { "lsinstalled " } else { "" }
        )
    };
    match &before {
        Some(b) if b.by_content && !by_content() => {
            return Err("that state was taken with --root: ask with lsinstalled --root DIR --since ID".into());
        }
        Some(b) if !b.by_content && by_content() => {
            let new = format!(
                "that state was taken without --root: ask without it, or take one with lsinstalled {root}--state"
            );
            return Err(new.into());
        }
        // Whoever makes two images can look for two with one id: without the state, the id says nothing.
        None if since.is_some() && by_content() => return Err(unknown().into()),
        _ => {}
    }
    let today = take::dirs();
    let home = env::var("HOME").ok().filter(|h| h.starts_with('/'));
    let now = match &before {
        Some(b) => take(&b.dirs(), b.home()),
        None => take(&today, home.as_deref()),
    };
    let before = match (since, before, &now) {
        // Never kept, or thrown away, and still what is installed.
        (Some(id), None, Ok(n)) if n.state.id() == id => Some(n.state.clone()),
        (Some(_), None, _) => return Err(unknown().into()),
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
    let again = format!("lsinstalled {root}--since {} --all", since.unwrap_or_default());
    let hidden = report::rows(o, &changes, &KINDS, cap, &again, json)?;
    // The one asked about goes on being asked about: it is among the newest too.
    let _ = before.as_ref().map(kept::save);
    let elsewhere = before.as_ref().is_some_and(|b| b.dirs() != today);
    let another = before.as_ref().is_some_and(|b| b.home() != home.as_deref());
    // By its stamp a file that cannot be read is known to be the same one, and by its size it is not.
    let unread = if let Ok(n) = &now { unread(&n.state) } else { 0 };
    let nothing = now.is_ok() && changes.is_empty() && !elsewhere && !another && !apart;
    let same = nothing && (since.is_none() || unread == 0);
    let (id, mut note) = match &now {
        Ok(n) => (n.state.id(), about(n)),
        Err(why) => (String::new(), format!("not known: {why}")),
    };
    if since.is_some() && same {
        note.insert_str(0, "same; ");
    } else if since.is_some() && nothing {
        note.insert_str(0, "no change seen; ");
    }
    if unread > 0 {
        let _ = write!(note, "; {unread} files or directories this user cannot read: what they hold is not compared");
    }
    if apart {
        note += "; not compared: only one of the two has packages";
    }
    if elsewhere {
        let _ = write!(note, "; PATH leads to other directories now, not looked at: take a new {root}--state");
    }
    if another {
        let _ = write!(note, "; HOME is another one now, not looked at: take a new {root}--state");
    }
    if let Some(why) = now.ok().and_then(|n| kept::save(&n.state).err()) {
        note = note + "; not kept: " + why;
    }
    report::last(o, "state", &id, &(note + &hidden), json)?;
    Ok(same)
}

/// How much of a state by content is known by less than that.
fn unread(s: &State) -> usize {
    let blind = |r: &&Record| match r.what {
        What::Directory => r.value == "shut",
        What::Program => content::unread(&r.value),
        What::Start => starts::shut(&r.value),
        What::Home | What::Package => false,
    };
    if s.by_content { s.records.iter().filter(blind).count() } else { 0 }
}

/// The last line: what the state is of, and what it does not cover.
fn about(t: &Taken) -> String {
    let count = |w, f: &dyn Fn(&str) -> bool| t.state.records.iter().filter(|r| r.what == w && f(&r.value)).count();
    // A link to a package's program is no program more.
    let (own, links) = (count(What::Program, &|v| !v.starts_with('-')), count(What::Program, &|v| v.starts_with('-')));
    let links = if links > 0 { format!(" and {links} links") } else { String::new() };
    let mut s = format!(
        "{} packages, {own} programs{links} of no package, {} files that start something",
        count(What::Package, &|_| true),
        count(What::Start, &|_| true)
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
