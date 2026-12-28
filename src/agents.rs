//! `--agents`: what coding agents start by themselves and may do without asking, as their settings say, of this user and the
//! system or of a project. The files are read, and nothing in them is started, asked or judged.
//!
//! A command can have a password in it: its program and the files it names are shown, and that there is more.

pub mod command;
pub mod json;
mod says;
mod starts;
mod tasks;

use crate::sys::prelude::*;
use crate::sys::{
    env,
    fmt::Write as _,
    io::{self, Write},
    path::Path,
};
use crate::{
    cache,
    cmds::nowhere,
    lookup, out,
    report::{self, CAP},
    state::starts::{paths, places::AGENTS},
};
pub use says::place;
use says::says;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Unread,
    Hook,
    Task,
    Server,
    Plugin,
    Env,
    Allowed,
    Text,
}

const KINDS: [(Kind, &str); 8] = [
    (Kind::Unread, "unread"),
    (Kind::Hook, "hook"),
    (Kind::Task, "task"),
    (Kind::Server, "server"),
    (Kind::Plugin, "plugin"),
    (Kind::Env, "env"),
    (Kind::Allowed, "allowed"),
    (Kind::Text, "text"),
];

type Row = report::Row<Kind>;

/// Where a project has the same settings, and the texts that agents take for instructions.
const PROJECT: &str = "/.claude/settings.json /.claude/settings.local.json /.mcp.json /.codex/config.toml /.codex/hooks.json \
    /.codex/rules/* /.codex/rules/*.rules /.gemini/settings.json /.cursor/hooks.json /.cursor/mcp.json /.github/hooks/*.json \
    /.github/copilot/settings.json /.github/copilot/settings.local.json /.vscode/tasks.json /.vscode/mcp.json /opencode.json \
    /opencode.jsonc /.opencode/opencode.json /.opencode/opencode.jsonc /.opencode/plugins/* /.opencode/plugin/* \
    /.opencode/plugins/*.js /.opencode/plugins/*.ts /.opencode/plugin/*.js /.opencode/plugin/*.ts";
const TEXTS: &str = "/AGENTS.md /CLAUDE.md /CLAUDE.local.md /.claude/CLAUDE.md /GEMINI.md /.cursorrules /.windsurfrules \
    /.cursor/rules/* /.cursor/rules/*.md /.cursor/rules/*.mdc /.github/copilot-instructions.md";

/// The largest file that is read.
const MAX: u64 = 64 << 20;

/// Prints what the settings in `dirs` say, or those of this user and the system without any. Returns whether nothing starts
/// or is allowed by them, and all could be read.
pub fn run(o: &mut impl Write, dirs: &[String], all: bool, json: bool) -> io::Result<bool> {
    let mut rows = Vec::new();
    let mut files = 0;
    let mut look = |root: &str, home: Option<&str>, patterns: &str, text: bool| {
        for path in paths(root, home, patterns) {
            // What a file is, is said by its place there and not by the names of the directories above.
            let place = path.strip_prefix(home.unwrap_or(root)).unwrap_or(&path);
            files += usize::from(file(&path, place, text, &mut rows));
        }
    };
    if dirs.is_empty() {
        let home = env::var("HOME").ok().filter(|h| h.starts_with('/'));
        look("", home.as_deref(), AGENTS, false);
    }
    for d in dirs {
        let d = d.trim_end_matches('/');
        look(d, None, PROJECT, false);
        look(d, None, TEXTS, true);
    }
    owners(&mut rows);
    rows.sort_by(|a, b| (a.0.kind, &a.0.path).cmp(&(b.0.kind, &b.0.path)));
    let rows: Vec<Row> = rows.into_iter().map(|r| r.0).collect();
    let clean = rows.iter().all(|r| r.kind == Kind::Text && r.note == INSTRUCTIONS);
    let hidden = report::rows(o, &rows, &KINDS, |_| if all { usize::MAX } else { CAP }, "--agents --all", json)?;
    let whose = if dirs.is_empty() {
        "of this user and the system"
    } else {
        "of what was asked, not of the directories inside it"
    };
    report::last(o, "total", "", &format!("{files} files {whose}{hidden}"), json)?;
    Ok(clean)
}

const INSTRUCTIONS: &str = "read by agents as instructions";

/// A line, and the program that it says is started.
struct Found(Row, Option<String>);

/// Adds what the file at `path`, which is `place` in what was asked, says; false when there is none.
fn file(path: &str, place: &str, text: bool, rows: &mut Vec<Found>) -> bool {
    let mut add =
        |kind, note: String, starts| rows.push(Found(Row { kind, path: path.into(), package: None, note }, starts));
    let b = match cache::try_bytes(Path::new(path), MAX) {
        Ok(b) => b,
        Err(e) if nowhere(&e) => {
            // A name that is not text came with a mark in it, and that file is not there.
            let odd = path.contains('\u{fffd}');
            if odd {
                add(Kind::Unread, "its name is not text: only that it is there is known".into(), None);
            }
            return odd;
        }
        Err(e) => {
            add(Kind::Unread, e.to_string(), None);
            return true;
        }
    };
    let t = String::from_utf8_lossy(&b);
    let name = path.rsplit('/').next().unwrap_or_default();
    if text {
        // A terminal obeys some of these, and shows none.
        let control = |c: char| c.is_ascii_control() && !matches!(c, '\n' | '\t');
        let n = t.replace("\r\n", "\n").chars().filter(|&c| out::hidden(c) || control(c)).count();
        let seen = if n > 0 { format!("; {n} characters in it cannot be seen") } else { String::new() };
        add(Kind::Text, format!("{INSTRUCTIONS}{seen}"), None);
        return true;
    }
    if ["/.config/opencode/plugin", "/.opencode/plugin"].iter().any(|p| place.starts_with(p)) {
        add(Kind::Plugin, "code that opencode runs".into(), None);
        return true;
    }
    if ["/.codex/rules/", "/etc/codex/rules/", "/.gemini/policies/"].iter().any(|p| place.starts_with(p)) {
        add(Kind::Allowed, "says which commands need no question: which, is not read here".into(), None);
        return true;
    }
    let values = if name.rsplit_once('.').is_some_and(|n| n.1 == "toml") { json::toml(&t) } else { json::json(&t) };
    match values {
        Some(v) => says(&v, place == "/.vscode/tasks.json", &mut add),
        None => add(Kind::Unread, "it cannot be followed to its end, or has a name twice".into(), None),
    }
    true
}

/// Gives each line the package of the program it starts, and says when there is no such program.
fn owners(rows: &mut [Found]) {
    let mut names: Vec<String> = rows.iter().filter_map(|r| r.1.clone()).collect();
    names.sort();
    names.dedup();
    let found = lookup::find(&names);
    for Found(row, name) in rows {
        let Some(a) = name.as_ref().and_then(|n| names.binary_search(n).ok()).and_then(|i| found.get(i)) else {
            continue;
        };
        // Not what the name could have meant: a shell starts this very one.
        let there = a.path.as_ref().is_some_and(|p| *p == a.query || p.rsplit('/').next() == Some(&a.query));
        if there {
            row.package.clone_from(&a.package);
        }
        match a.kind {
            "noexec" if there => {
                let _ = write!(row.note, "; that program does not run: {}", a.note.as_deref().unwrap_or("-"));
            }
            _ if there => {}
            _ if a.query.contains('/') => row.note += "; that program is not there",
            _ => row.note += "; that program is not on PATH",
        }
    }
}

#[cfg(test)]
mod tests;
