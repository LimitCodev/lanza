//! Hooks and servers: what a command or an address in a settings file is of, and what is around it that makes it another one.

use super::{
    Kind,
    command::{command, site, word},
    json::Value,
    says::{Add, All, of_agent, place, words},
};
use crate::sys::prelude::*;

/// What the name of a setting that is a command ends in, whatever its case: `apiKeyHelper`, `awsAuthRefresh`, `discoveryCommand`.
const RUN: [&str; 11] = [
    "command",
    "cmd",
    "helper",
    "refresh",
    "export",
    "script",
    "program",
    "executable",
    "notify",
    "bash",
    "powershell",
];

/// What can follow it, or be the whole name in a hook.
const SYSTEMS: [&str; 6] = ["linux", "osx", "macos", "darwin", "windows", "win32"];

/// What a hook says of itself, which is not what it does.
const QUIET: [&str; 8] = ["matcher", "name", "description", "statusMessage", "version", "trusted_hash", "shell", "if"];

/// Where variables are, whose names are of whoever writes them.
const VARIABLES: [&str; 3] = ["env", "environment", "headers"];

/// Adds the hook or the server that `v` is the command or the address of.
pub fn starts(all: &All, v: &Value, at: &[&str], add: &mut Add) {
    // The words of a command can be a list: the first says it, for all.
    let named = if at.len() > 1 && at[at.len() - 1] == "0" { at.len() - 2 } else { at.len() - 1 };
    let (what, up) = (at[named], &v.at[..named]);
    let above = &at[..named];
    let server = server(above);
    // A server can be called so.
    let hook = above.iter().position(|a| *a == "hooks").filter(|h| server != Some(*h));
    // A variable or a header can have such a name. A hook, a server and all else can be called `env` too: that one is told.
    let own = hook.map(|h| h + 2).or(server.map(|s| s + 1)).unwrap_or(2);
    let variable = above.len() > own && VARIABLES.contains(&above[above.len() - 1]);
    // Or be a tool that needs a question.
    let asked = ["permission", "permissions"].contains(&of_agent(at)[0]);
    if !v.quoted || variable || hook.is_none() && server.is_none() && (is_call(what) || asked) {
        return;
    }
    let does = |w: &str| is_call(w) || is_run(w, hook.is_some());
    if !does(what) {
        if let Some(h) = hook.filter(|_| server.is_none()) {
            unknown(all, v, h, add);
        }
        return;
    }
    let (note, program) = if is_call(what) {
        (site(&v.text), None)
    } else {
        let (mut line, mut args) = (words(all, up, what), words(all, up, "args"));
        // A list is not read by a shell, nor is the program that is a server.
        let shell = server.is_none() && at.len() == named + 1;
        args.splice(..0, line.drain(1.min(line.len())..));
        command(line.first().map_or("", |l| l), &args, shell)
    };
    let (around, path) = around(all, up);
    // Another program can have that name there.
    let program = program.filter(|_| !path);
    let system = SYSTEMS.iter().find(|s| what.to_ascii_lowercase().ends_with(**s));
    let note = format!("{note}{around}{}", system.map_or(String::new(), |s| format!(", on {s}")));
    // Under `hooks` and nothing else is the event.
    if let Some(h) = hook {
        return add(Kind::Hook, format!("on {}: {note}", at[h + 1]), program);
    }
    let Some(s) = server else { return add(Kind::Hook, format!("{}: {note}", at[..=named].join(".")), program) };
    let is = |k: &str, t: &str| {
        all.iter().any(|w| {
            w.at.len() == s + 2 && w.at.starts_with(&v.at[..=s]) && w.at[s + 1] == k && !w.quoted && w.text == t
        })
    };
    // Not every agent heeds it.
    let off =
        if is("disabled", "true") || is("enabled", "false") { "; the file says that it is turned off" } else { "" };
    let of = at[..s].iter().position(|a| *a == "projects").map(|p| format!(" in {}", at[p + 1])).unwrap_or_default();
    add(Kind::Server, format!("{}{of}: {note}{off}", at[s]), program);
    if is("trust", "true") {
        add(Kind::Allowed, format!("all that the server {} offers", at[s]), None);
    }
}

/// Adds once, by the first thing that it says, a hook that says nothing known here that it runs, or that it is of another kind.
/// `h` is where the names of the hooks begin.
fn unknown(all: &All, v: &Value, h: usize, add: &mut Add) {
    // The name of what is said, and not a place in a list of it.
    let setting = |w: &Value| w.at.iter().rposition(|a| !place(a)).unwrap_or(0);
    // The hook is what the last place in a list before it leads to, or else the event.
    let end = v.at[..setting(v)].iter().rposition(|a| place(a)).filter(|p| *p > h).map_or(h + 2, |p| p + 1);
    let up = &v.at[..end.min(v.at.len())];
    let runs = |w: &Value| {
        let s = setting(w);
        let variable = s > up.len() && VARIABLES.contains(&&*w.at[s - 1]);
        s > h + 1 && !variable && (is_call(&w.at[s]) || is_run(&w.at[s], true))
    };
    let quiet = |w: &Value| match setting(w) {
        s if s > h + 1 => QUIET.contains(&&*w.at[s]),
        s => ["disabled", "enabled"].contains(&&*w.at[s]),
    };
    let mut inside = all.iter().filter(|w| w.quoted && w.at.starts_with(up));
    let kind =
        |w: &Value| w.at.len() == up.len() + 1 && w.at[up.len()] == "type" && !["command", "http"].contains(&&*w.text);
    let known = inside.clone().any(runs) && !inside.clone().any(kind);
    if !known && inside.find(|w| !quiet(w) && !runs(w)).is_some_and(|w| core::ptr::eq(w, v)) {
        add(Kind::Hook, format!("on {}: does what is not followed here", v.at[h + 1]), None);
    }
}

fn is_call(name: &str) -> bool {
    matches!(name, "url" | "httpUrl")
}

/// Whether a setting with this name is a command.
fn is_run(name: &str, hook: bool) -> bool {
    let name = name.to_ascii_lowercase();
    let all = SYSTEMS.iter().find_map(|s| name.strip_suffix(s)).map_or(&*name, |n| n.trim_end_matches(['_', '-']));
    RUN.iter().any(|r| all.ends_with(r)) || all == "exec" || hook && all.is_empty()
}

/// What makes another thing of the command at `up`: its directory and its variables, by their names. And whether one of them
/// is where programs are looked for.
pub fn around(all: &All, up: &[String]) -> (String, bool) {
    let (mut said, mut set) = (String::new(), Vec::new());
    // Those of the whole file are told by themselves.
    let all_path = all.iter().any(|v| v.at.len() == 2 && v.at[0] == "env" && v.at[1].eq_ignore_ascii_case("PATH"));
    if up.is_empty() {
        return (said, all_path);
    }
    for v in all.iter().filter(|v| v.at.len() > up.len() && v.at.starts_with(up)) {
        let shown = word(&v.text).unwrap_or("that is not shown");
        match v.at[up.len()..].iter().map(|s| &s[..]).collect::<Vec<_>>()[..] {
            ["cwd"] if v.quoted => said = said + ", in the directory " + shown,
            ["envFile"] if v.quoted => said = said + ", with the variables of " + shown,
            // As a list, each is `NAME=value`.
            ["env" | "environment", n] if place(n) => set.push(v.text.split('=').next().unwrap_or_default()),
            ["env" | "environment", n] => set.push(n),
            _ => {}
        }
    }
    if !set.is_empty() {
        said = said + ", with " + &set.join(", ") + " set";
    }
    (said, all_path || set.iter().any(|n| n.eq_ignore_ascii_case("PATH")))
}

/// Where the name of a server is in `at`.
fn server(at: &[&str]) -> Option<usize> {
    let p = at.iter().position(|a| ["mcpServers", "mcp_servers"].contains(a));
    let p = p.or(match at {
        ["mcp", "servers", _, ..] => Some(1),
        ["mcp" | "servers", ..] => Some(0),
        _ => None,
    })?;
    (p + 1 < at.len()).then_some(p + 1)
}
