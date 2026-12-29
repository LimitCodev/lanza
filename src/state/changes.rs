//! What is different in a later state, as rows to print.

use super::{
    content,
    record::{Program, State, What},
    starts,
    take::Taken,
};
use crate::audit::{programs::beside, times::date};
use crate::cmds::runnable;
use crate::pkg::Owner;
use crate::report::Row;
use crate::sys::prelude::*;
use crate::sys::{fs, path::Path};
use crate::{out, pkg};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Added,
    Changed,
    Removed,
}

pub const KINDS: [(Kind, &str); 3] = [(Kind::Added, "added"), (Kind::Changed, "changed"), (Kind::Removed, "removed")];

pub fn rows(before: &State, now: &Taken) -> Vec<Row<Kind>> {
    let mut found = Vec::new();
    for (what, key, was, is) in before.differences(&now.state) {
        if let ([w], [i]) = (&was[..], &is[..]) {
            found.push((Kind::Changed, what, key, *i, *w));
            continue;
        }
        // Several versions side by side, as rpm keeps kernels: each comes and goes by itself.
        found.extend(was.iter().map(|w| (Kind::Removed, what, key, *w, "")));
        found.extend(is.iter().map(|i| (Kind::Added, what, key, *i, "")));
    }
    // Of whom a link is, is of whom what it leads to is: nobody's list has the link. Asked at once: without a cache, each time
    // is a reading of every database.
    let end = |&(_, what, key, value, _): &(Kind, What, &str, &str, &str)| match what {
        What::Start => starts::leads(key, value).unwrap_or_else(|| key.into()),
        _ => String::new(),
    };
    let ends: Vec<String> = found.iter().map(end).collect();
    let owners = pkg::owners(&ends.iter().map(String::as_str).collect::<Vec<_>>());
    found
        .into_iter()
        .zip(owners)
        .map(|((kind, what, key, is, was), o)| row(now, kind, what, key, [is, was], o))
        .collect()
}

/// `value` is what it has now, or had when it is gone; `was`, what one that changed had.
fn row(now: &Taken, kind: Kind, what: What, key: &str, [value, was]: [&str; 2], mut package: Owner) -> Row<Kind> {
    let mut path = key.to_owned();
    let note = match what {
        What::Package => {
            path = String::new();
            package = Some((key.into(), value.into()));
            if kind == Kind::Changed { format!("was {}", out::name(was)) } else { String::new() }
        }
        What::Directory if value == "shut" => "this user cannot list it any more".into(),
        What::Directory => "this user can list it now".into(),
        What::Home => String::new(),
        What::Start => starts::note(key, value, was),
        What::Program => {
            let p = Program::parse(value);
            let note = if kind == Kind::Removed { left(now, key) } else { note(key, &p, was, now.state.by_content) };
            package = p.package;
            note
        }
    };
    Row { kind, path, package, note }
}

/// What to know of a program that came or changed, `was` before.
fn note(path: &str, p: &Program, was: &str, by_content: bool) -> String {
    let mut notes = Vec::new();
    let old = (!was.is_empty()).then(|| Program::parse(was));
    if let Some(old) = &old
        && let (Some((_, a)), Some((_, b))) = (&old.package, &p.package)
        && a != b
    {
        notes.push(format!("was {}", out::name(a)));
    }
    let to = |t: &str| if t.is_empty() { "a file".into() } else { format!("a link to {}", out::name(t)) };
    match &old {
        Some(o) if o.target != p.target => notes.push(format!("{}, was {}", to(&p.target), to(&o.target))),
        _ if !p.target.is_empty() => notes.push(to(&p.target)),
        _ => {}
    }
    if by_content {
        notes.extend(content::note(&p.stamp, old.as_ref().map_or("", |o| &o.stamp)));
    } else if let Some(when) = p.stamp.split('.').nth(1).and_then(|t| t.parse().ok()) {
        notes.push(format!("last changed {}", date(when)));
    }
    notes.push(beside(Path::new(path), path));
    notes.retain(|n| !n.is_empty());
    notes.join("; ")
}

/// What became of a program that is not among those of no package any more: it can be a package's now, or no program.
fn left(now: &Taken, path: &str) -> String {
    match now.owner(path) {
        _ if fs::symlink_metadata(path).is_err() => String::new(),
        Some((name, version)) => format!("now of {} {}", out::name(name), out::name(version)),
        None if runnable(Path::new(path)) => "still there: its directory leads to another one now".into(),
        None => "there, but no program this user can run".into(),
    }
}
