//! What the values of a settings file mean: hooks, servers, tasks, plugins and permissions, by the names that each agent gives
//! them in its documentation. Several have the same ones. A command in a place that is not known here is told as well.

use super::{Kind, command::word, json::Value, starts::starts, tasks::of_tasks};
use crate::sys::prelude::*;
use core::cell::Cell;

/// Times that a value is looked at again for what is around it: a third of a second. A file made for it would take hours.
pub const LOOKS: usize = if cfg!(test) { 100_000 } else { 100_000_000 };

/// The values of a file, and how many looks at them are left.
pub struct All<'v> {
    values: &'v [Value],
    left: Cell<usize>,
}

impl<'v> All<'v> {
    /// The values; none when there are no looks left.
    pub fn iter(&self) -> core::slice::Iter<'v, Value> {
        if self.spend(self.values.len()) { self.values.iter() } else { [].iter() }
    }

    fn spend(&self, n: usize) -> bool {
        let left = self.left.get().checked_sub(n);
        self.left.set(left.unwrap_or(0));
        left.is_some()
    }
}

pub type Add<'a> = dyn FnMut(Kind, String, Option<String>) + 'a;

/// Adds what the values `all` of a file start and allow; `tasks` when it is one of the tasks of VS Code.
pub fn says(values: &[Value], tasks: bool, add: &mut Add) {
    let all = &All { values, left: Cell::new(LOOKS) };
    let (mut allowed, mut set): (Vec<(String, usize)>, Vec<&str>) = (Vec::new(), Vec::new());
    for v in values {
        if all.left.get() == 0 {
            break;
        }
        let at: Vec<&str> = v.at.iter().map(|s| &s[..]).collect();
        // Nothing in it.
        if at.is_empty() || !v.quoted && v.text.is_empty() {
            continue;
        }
        if let ["env", name] | ["shell_environment_policy", "set", name] = at[..] {
            set.push(name);
        } else if let Some(tool) = rule(&at, v, all) {
            all.spend(allowed.len());
            match allowed.iter_mut().find(|a| a.0 == tool) {
                Some(a) => a.1 += 1,
                None => allowed.push((tool, 1)),
            }
        } else if let Some(m) = mode(&at, &v.text) {
            add(Kind::Allowed, m, None);
        } else if tasks && of_tasks(all, v, &at, add) {
        } else if at[0] == "enabledPlugins" {
            if v.quoted || v.text != "false" {
                let name = at[1..].join(".");
                add(
                    Kind::Plugin,
                    format!("{name}: it can bring hooks and servers of its own, which are not looked at"),
                    None,
                );
            }
        } else if matches!(at[..], ["plugin" | "plugins", _] | ["plugin" | "plugins", _, "0"] | ["provider", .., "npm"])
        {
            add(
                Kind::Plugin,
                format!("{}: code that is loaded", word(&v.text).unwrap_or("one whose name is not shown")),
                None,
            );
        } else {
            starts(all, v, &at, add);
        }
    }
    // Also when it was the last that took them all.
    if all.left.get() == 0 {
        add(Kind::Unread, "too much is in it to follow it to its end".into(), None);
    }
    if !set.is_empty() {
        add(Kind::Env, format!("sets {} for what it starts, and for itself", set.join(", ")), None);
    }
    if !allowed.is_empty() {
        let list = allowed.into_iter().map(|(t, n)| if n > 1 { format!("{t} ({n} rules)") } else { t });
        add(Kind::Allowed, list.collect::<Vec<_>>().join(", "), None);
    }
}

/// The words of `part` of what is at `up`: one, or those of a list. VS Code has some as an object with their `value`; nothing
/// else in it is run, whatever its name.
pub fn words(all: &All, up: &[String], part: &str) -> Vec<String> {
    let of = under(all, up, part).filter(|(w, _)| w.quoted || !w.text.is_empty());
    of.filter(|(_, below)| below.iter().all(|b| b == "value" || place(b))).map(|(w, _)| w.text.clone()).collect()
}

/// Whether a name is a place in a list.
pub fn place(b: &str) -> bool {
    !b.is_empty() && b.bytes().all(|c| c.is_ascii_digit())
}

/// The values of `part` of what is at `up`, each with the names between the two.
pub fn under<'v>(all: &'v All<'v>, up: &[String], part: &str) -> impl Iterator<Item = (&'v Value, &'v [String])> {
    let n = up.len();
    all.iter()
        .filter(move |w| w.at.len() > n && w.at.starts_with(up) && w.at[n] == part)
        .map(move |w| (w, &w.at[n + 1..]))
}

pub fn has(all: &All, up: &[String], part: &str) -> bool {
    under(all, up, part).next().is_some()
}

/// The names without the agent of opencode that they are of, which has permissions of its own.
pub fn of_agent<'a, 'b>(at: &'a [&'b str]) -> &'a [&'b str] {
    match at {
        ["agent" | "mode", _, rest @ ..] if rest.first() == Some(&"permission") => rest,
        _ => at,
    }
}

/// The tool that a rule allows. Not the rest of it, which is a command that someone wrote.
fn rule(at: &[&str], v: &Value, all: &All) -> Option<String> {
    let at = of_agent(at);
    let text = match at {
        ["permissions", "allow", _]
        | ["tools", "allowed", _]
        | ["allowedTools", _]
        | ["projects", _, "allowedTools", _] => &v.text,
        ["enabledMcpjsonServers", _] | ["projects", _, "enabledMcpjsonServers", _] => {
            return Some(format!("the server {} of a project", v.text));
        }
        ["permissions", _, "effect"] if v.text == "allow" => {
            let of = |k: &str| {
                all.iter().find(|w| {
                    w.at.len() == v.at.len()
                        && w.at.starts_with(&v.at[..v.at.len() - 1])
                        && w.at.last().is_some_and(|l| l == k)
                })
            };
            let tool = of("action").map_or("something", |a| &a.text);
            return Some(some(tool, of("resource").is_none_or(|r| r.text == "*")));
        }
        ["permission"] if v.text == "allow" => return Some(some("*", true)),
        ["permission", tool] if v.text == "allow" => return Some(some(tool, true)),
        ["permission", tool, what] if v.text == "allow" => return Some(some(tool, *what == "*")),
        _ => return None,
    };
    Some(match text.split_once('(') {
        None => some(text, true),
        Some((tool, rest)) => some(tool, ["*)", ":*)"].contains(&rest)),
    })
}

fn some(tool: &str, all: bool) -> String {
    match (tool, all) {
        ("*", true) => "everything".into(),
        (t, true) => format!("all of {t}"),
        (t, false) => format!("some of {t}"),
    }
}

/// Settings that leave out the question for all.
fn mode(at: &[&str], text: &str) -> Option<String> {
    let known = match at {
        ["permissions", "defaultMode"] => !["default", "plan", "dontAsk", "manual"].contains(&text),
        ["general", "defaultApprovalMode"] => !["default", "plan"].contains(&text),
        ["approval_policy"] | ["profiles", _, "approval_policy"] => text == "never",
        ["sandbox_mode"] | ["profiles", _, "sandbox_mode"] => text == "danger-full-access",
        ["enableAllProjectMcpServers"] => text == "true",
        _ => false,
    };
    known.then(|| format!("{} is {text}", at.join(".")))
}
