//! The tasks that VS Code runs by itself, put together from the task, its part for a system and the whole file as its
//! `taskConfiguration.ts` does.

use super::{
    Kind,
    command::{command, rest, word},
    json::Value,
    says::{Add, All, has, place, under, words},
    starts::around,
};
use crate::sys::prelude::*;

const SYSTEMS: [&str; 3] = ["linux", "osx", "windows"];

/// Whether `v`, with the names `at`, is of the tasks of a file; adds the task when it says that it runs by itself.
pub fn of_tasks(all: &All, v: &Value, at: &[&str], add: &mut Add) -> bool {
    let list = usize::from(SYSTEMS.contains(&at[0]));
    match at[list..] {
        ["tasks", _, .., "runOn"] => {
            let when = match &*v.text.to_lowercase() {
                "folderopen" => "when the folder is opened",
                "worktreecreated" => "when a worktree is created",
                _ => return true,
            };
            task(all, &v.at[..list + 2], when, add);
            true
        }
        // The command of the whole file is run by each task.
        ["tasks" | "command", ..] => true,
        _ => false,
    }
}

/// Adds the task `of` a list, and what it is on each system where it is another one.
fn task(all: &All, of: &[String], when: &str, add: &mut Add) {
    // A list can be of one system.
    let only = (of.len() == 3).then(|| &*of[0]);
    for system in ["", "linux", "osx", "windows"] {
        if only.is_some_and(|o| o != system) {
            continue;
        }
        // What a system has of its own goes before what is for all.
        let levels = |up: &[String]| {
            let own = (!system.is_empty()).then(|| [up, &[system.to_owned()]].concat());
            own.into_iter().chain([up.to_vec()]).collect::<Vec<_>>()
        };
        let (own, file) = (levels(of), levels(&[]));
        let differs = |l: &[Vec<String>]| {
            ["command", "args", "type", "options", "isShellCommand"].iter().any(|p| has(all, &l[0], p))
        };
        if only.is_none() && !system.is_empty() && !differs(&own) && !differs(&file) {
            continue;
        }
        let first = |l: &[Vec<String>], part| {
            l.iter().map(|up| words(all, up, part)).find(|w| !w.is_empty()).unwrap_or_default()
        };
        let depends = has(all, of, "dependsOn");
        let levels = [own, file].concat();
        let (own, file) = levels.split_at(levels.len() / 2);
        let odd = |up: &Vec<String>| !["command", "args"].iter().all(|p| plain(all, up, p));
        let (mut line, mut args) = (first(own, "command"), first(own, "args"));
        if line.is_empty() && !depends {
            line = first(file, "command");
            // The name of the task is a word of the command then.
            let names = ["label", "taskName"].iter().flat_map(|n| words(all, of, n));
            args = first(file, "args").into_iter().chain(names).chain(args).collect();
        }
        let (mut note, program) = if levels.iter().any(odd) || !plain(all, of, "dependsOn") {
            ("starts something, written in a way that is not followed here".into(), None)
        } else if line.is_empty() {
            ("does what its kind of task does".into(), None)
        } else {
            command(&line.join(" "), &args, shell(all, &levels))
        };
        let (more, path) = options(all, &levels);
        note += &more;
        let program = program.filter(|_| !path);
        if depends {
            note += ", after the tasks that it depends on";
        }
        let system = if system.is_empty() { String::new() } else { format!(" on {system}") };
        add(Kind::Task, format!("{when}{system}: {note}"), program);
    }
}

/// Whether a shell reads the command, for sure: VS Code starts a program without one unless told, and quotes for the shell what
/// is an object with its `value`.
fn shell(all: &All, levels: &[Vec<String>]) -> bool {
    let of = |part| levels.iter().flat_map(move |up| under(all, up, part));
    let mut kinds = of("type").peekable();
    kinds.peek().is_some()
        && kinds.all(|(w, below)| below.is_empty() && w.quoted && w.text == "shell")
        && of("isShellCommand").next().is_none()
        && !of("command").any(|(_, below)| below.iter().any(|b| b == "value"))
}

/// Whether `part` of what is at `up` is written as VS Code has it. It passes over some that are not, and takes what is said
/// elsewhere: what that is, is not guessed here.
fn plain(all: &All, up: &[String], part: &str) -> bool {
    under(all, up, part).all(|(w, below)| {
        let below: Vec<&str> = below.iter().map(|b| if place(b) { "0" } else { b }).collect();
        let text: &[&[&str]] = match part {
            "command" => &[&[], &["0"], &["value"], &["value", "0"]],
            "args" => &[&["0"], &["0", "0"], &["0", "value"], &["0", "value", "0"]],
            "dependsOn" => &[&[], &["0"]],
            _ => &[&[]],
        };
        match (part, &below[..]) {
            ("command", ["quoting", ..]) | ("args", ["0", "quoting", ..]) => true,
            // An empty list is one.
            ("args", []) => !w.quoted && w.text.is_empty(),
            (_, below) => w.quoted && text.contains(&below),
        }
    })
}

/// The shell, the directory and the variables that the command has of its own; and whether one is `PATH`.
fn options(all: &All, places: &[Vec<String>]) -> (String, bool) {
    let (mut said, mut path) = (String::new(), false);
    let below = |up: &[String], name: &str| [up, &[name.to_owned()][..]].concat();
    for up in places {
        let options = below(up, "options");
        let (more, sets) = around(all, &options);
        said += &more;
        path |= sets;
        for shell in [below(&options, "shell"), below(up, "isShellCommand")] {
            let (program, args) = (words(all, &shell, "executable"), words(all, &shell, "args"));
            if !(plain(all, &shell, "executable") && plain(all, &shell, "args")) {
                said += ", in a shell written in a way that is not followed here";
            } else if !(program.is_empty() && args.is_empty()) {
                let program = program.first().map_or("that is usual", |p| word(p).unwrap_or("that is not shown"));
                said = said + ", in the shell " + program + &rest(args.iter(), false, false);
            }
        }
    }
    (said, path)
}
