//! What to say of something that starts by itself, from what a state has of it.

use super::{
    Start, by_content, extension, parts,
    places::{GROUPS, PLACES},
};
use crate::cmds::told;
use crate::out;
use crate::sys::fmt::Write as _;
use crate::sys::fs;
use crate::sys::prelude::*;

/// What the name of a unit ends in.
const KINDS: [&str; 10] =
    ["service", "socket", "timer", "path", "mount", "automount", "swap", "target", "slice", "scope"];

/// Whether whoever has the file at `path` is whoever has what it leads to, and that.
pub fn leads(path: &str, value: &str) -> Option<String> {
    matches!(Start::parse(value).tag, "starts" | "boot-link" | "unit-link")
        .then(|| told(fs::canonicalize(path)).map(|p| p.display().to_string()))
        .flatten()
}

/// What to say of the one at `path`, `was` before.
pub fn note(path: &str, value: &str, was: &str) -> String {
    let (s, old) = (Start::parse(value), Start::parse(was));
    let mut up = path.rsplit('/');
    let (name, dir) = (up.next().unwrap_or_default(), up.next().unwrap_or_default());
    let unit = out::name(dir.rsplit_once('.').map_or(dir, |d| d.0));
    let (target, blind, before) = (out::name(s.target), s.print.starts_with("shut"), old.print.starts_with("shut"));
    // The same link: it is the unit that is another.
    let again = if !was.is_empty()
        && s.target == old.target
        && blind == before
        && !["gone", "shut"].iter().any(|p| [s.print, old.print].contains(p))
    {
        "; the unit changed"
    } else {
        ""
    };
    let open = if s.mode == "open" { ", without a password" } else { "" };
    let same = s.tag == old.tag && s.target == old.target && s.count != old.count;
    let rest = if same { "; its password, first group, home or shell is another one now" } else { "" };
    match s.tag {
        // systemd goes by the name of the link: a unit of that name starts, wherever it is.
        "starts" if s.print == "gone" => {
            return format!("starts by itself, with {unit}, if there is a unit of that name: not where it leads");
        }
        "starts" => {
            let until = if path.contains("/run/") { "; until the next boot" } else { "" };
            return format!("starts by itself, with {unit}{until}{again}");
        }
        "boot-link" => return format!("starts at boot: {}", out::name(dir)),
        "unit-link" if s.target == "/dev/null" => return "masked: it cannot start".into(),
        "unit-link" => {
            return format!("another name of {}{again}", out::name(s.target.rsplit('/').next().unwrap_or(name)));
        }
        "account" if s.print == "0" => return format!("{target} is root: its user number is 0{open}{rest}"),
        "account" => return format!("{target} can log in, user number {}{open}{rest}", out::name(s.print)),
        "group" => {
            let can = GROUPS.iter().find(|g| g.0 == s.print).map_or("", |g| g.1);
            return format!("{target} is in group {}, {can}", s.print);
        }
        _ => {}
    }
    if s.print == "odd" {
        return "its name is not text: only that it is there is known".into();
    }
    let place = PLACES.iter().find(|p| p.tag == s.tag);
    let mut n = match s.tag {
        "unit" if KINDS.contains(&extension(name)) => {
            "a unit: a link to it in a .wants directory says whether it starts by itself".into()
        }
        // Such as what a unit reads its settings from.
        "unit" => "beside the units of systemd, and not one".into(),
        "units" => "units of systemd".into(),
        "accounts" => "who can log in, or is in which group".into(),
        "unit.d" => format!("changes how {unit} runs"),
        _ => place.map_or("", |p| p.says).to_owned(),
    };
    let can = |mode: &str| u32::from_str_radix(mode, 8).is_ok_and(|m| m & 0o111 != 0);
    if s.tag == "desktop" && s.count == "0" {
        n += ": not this one, it is Hidden";
    } else if let Some(p) = place.filter(|p| !p.lines.is_empty() && !s.count.is_empty()) {
        let _ = write!(n, ": {} {}", s.count, p.lines);
        if !old.count.is_empty() && old.count != s.count {
            let _ = write!(n, ", was {}", old.count);
        }
    }
    if place.is_some_and(|p| p.runs) {
        match (can(s.mode), can(old.mode)) {
            (false, _) => n += ": not this one, it cannot be run",
            (true, false) if !was.is_empty() => n += "; it could not be run before",
            _ => {}
        }
    }
    if s.tag == "agent" && s.print != old.print && !s.print.starts_with("shut") {
        n += &parts::note(path, s.count, old.count, !was.is_empty());
    }
    if s.target != old.target && !s.target.is_empty() {
        let _ = write!(n, "; a link to {target}");
    }
    // By its stamp it changed all the same; by content that cannot be told.
    n += match (blind, before || was.is_empty()) {
        (true, false) if by_content() => "; this user cannot read it, and whoever took the other state could",
        (true, _) if was.is_empty() => "; this user cannot read it",
        (true, _) => "; changed, and this user cannot read it",
        (false, _) if before && by_content() => "; whoever took the other state could not read it",
        _ => "",
    };
    n
}
