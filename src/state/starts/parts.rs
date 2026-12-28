//! Which parts of an agent's settings changed: each part is known by its names and the start of a SHA-256 of its values, so
//! that no value is kept or shown.

use super::{places::KEYS, print};
use crate::agents::{
    command::word,
    json::{self, Value},
    place,
};
use crate::sys::fmt::Write as _;
use crate::sys::prelude::*;

/// More are told by their first name only: a file with every project in it would fill the state.
const MANY: usize = 200;

/// Names to show of each kind of change.
const SHOWN: usize = 8;

/// How many names a part is told by at most, and the parts, each as `names print`, with a tab between. Empty when the file is
/// of no format that is read here, cannot be followed to its end or has too much in it.
pub fn parts(path: &str, text: &[u8]) -> String {
    let own = path.ends_with("/.claude.json");
    let Ok(t) = core::str::from_utf8(text) else { return String::new() };
    let values = match path.rsplit_once('.') {
        Some((_, "toml")) => json::toml(t),
        Some((_, "json" | "jsonc")) => json::json(t),
        _ => None,
    };
    let Some(values) = values else { return String::new() };
    for names in [2, 1] {
        let all = by_name(&values, own, names);
        if all.len() <= MANY {
            return all.iter().fold(names.to_string(), |t, (name, print)| t + "\t" + name + " " + print);
        }
    }
    String::new()
}

/// The parts by their first `names` names, in order; `own` when only what runs something counts.
fn by_name(values: &[Value], own: bool, names: usize) -> Vec<(String, String)> {
    let label = |v: &Value| {
        let from = if own { v.at.iter().position(|a| KEYS.contains(&&**a))? } else { 0 };
        // Each new project adds some without anything in them.
        if own && !v.quoted && v.text.is_empty() {
            return None;
        }
        // What is in a part that is not known here could be named by a key or a password.
        let names = if RUNS.contains(&&**v.at.get(from)?) { names } else { 1 };
        let end = v.at.iter().skip(from).take(names).take_while(|a| !place(a)).count() + from;
        // The project too, when it is of one.
        let shown = v.at[..end].iter().map(|a| word(a).unwrap_or("?"));
        Some(shown.collect::<Vec<_>>().join("."))
    };
    let line = |v: &Value| {
        let mut line = label(v)? + "\0";
        // The length of each, so that no two lists of texts are one.
        for s in v.at.iter().chain([&v.text]) {
            let _ = write!(line, "{}:{s}", s.len());
        }
        line.push(if v.quoted { '"' } else { '\n' });
        Some(line)
    };
    let mut all: Vec<String> = values.iter().filter_map(line).collect();
    // Written in another order, it says the same.
    all.sort_unstable();
    let name = |l: &String| l.split('\0').next().unwrap_or_default().to_owned();
    all.chunk_by(|a, b| name(a) == name(b)).map(|same| (name(&same[0]), print(same.concat().as_bytes()))).collect()
}

/// What to say of the parts `now` of the file at `path`, `was` before; `old` when there was a file.
pub fn note(path: &str, now: &str, was: &str, old: bool) -> String {
    let list = |t: &'_ str| -> Vec<(String, String)> {
        t.split('\t').skip(1).filter_map(|p| p.rsplit_once(' ')).map(|(n, p)| (n.to_owned(), p.to_owned())).collect()
    };
    let known = !now.is_empty() && now.split('\t').next() == was.split('\t').next();
    let (now, was) = (list(now), list(was));
    if !old {
        return named("with", now.iter().map(|p| &p.0));
    }
    if !known {
        return "; which part of it changed is not known".into();
    }
    let print = |all: &[(String, String)], name: &str| all.iter().find(|p| p.0 == name).map(|p| p.1.clone());
    let new = now.iter().filter(|p| print(&was, &p.0).is_none());
    let gone = was.iter().filter(|p| print(&now, &p.0).is_none());
    let other = now.iter().filter(|p| print(&was, &p.0).is_some_and(|w| w != p.1));
    let said = named("new in it:", new.map(|p| &p.0))
        + &named("changed in it:", other.map(|p| &p.0))
        + &named("gone from it:", gone.map(|p| &p.0));
    match said.is_empty() {
        true if path.ends_with("/.claude.json") => "; what it runs is the same".into(),
        true => "; the same values, written in another way".into(),
        false => said,
    }
}

/// `; what a, b and 2 more`, what can run something before the rest.
fn named<'a>(what: &str, names: impl Iterator<Item = &'a String>) -> String {
    let (mut all, rest): (Vec<_>, Vec<_>) = names.partition(|n| n.split('.').any(|p| RUNS.contains(&p)));
    all.extend(rest);
    if all.is_empty() {
        return String::new();
    }
    let more = all.len().saturating_sub(SHOWN);
    all.truncate(SHOWN);
    let list = all.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(", ");
    if more > 0 { format!("; {what} {list} and {more} more") } else { format!("; {what} {list}") }
}

/// The parts in which agents have what they run, trust or need no question for: those are told by the name after it too.
const RUNS: [&str; 19] = [
    "hooks",
    "mcpServers",
    "mcp_servers",
    "mcp",
    "env",
    "permissions",
    "permission",
    "notify",
    "statusLine",
    "apiKeyHelper",
    "enabledPlugins",
    "plugin",
    "allowedTools",
    "approval_policy",
    "enabledMcpjsonServers",
    "enableAllProjectMcpServers",
    "projects",
    "plugins",
    "agent",
];
