//! What is told of an agent's settings that changed: which parts, and nothing of what they say.

use super::*;

const FILE: &str = "/home/me/.claude/settings.json";

/// What is told after "read by a coding agent..." of `path`, with `was` in it and then `now`.
fn told(name: &str, path: &str, was: &str, now: &str) -> String {
    let m = Machine::new(name);
    m.put(path, was);
    let before = m.state();
    for secret in ["hunter2", "Bash"] {
        assert!(!before.text().contains(secret), "kept: {secret}");
    }
    m.put(path, now);
    let rows = m.since(&before);
    assert_eq!(rows.len(), 1, "{rows:?}");
    rows[0].split_once("without asking").unwrap().1.to_owned()
}

#[test]
fn which_part_changed_is_told() {
    let was = r#"{"model":"a","env":{"KEY":"hunter2"},"permissions":{"allow":["Bash(x)"]},"mcpServers":{"gh":{"command":"x"}}}"#;
    let now = r#"{"model":"b","env":{"KEY":"hunter3"},"permissions":{"allow":["Bash(x)","Bash"]},"hooks":{"Stop":[{"command":"y"}]}}"#;
    let want = "; new in it: hooks.Stop; changed in it: env.KEY, permissions.allow, model; gone from it: mcpServers.gh";
    assert_eq!(told("part-json", FILE, was, now), want);
    let was = "model = \"a\"\n[[hooks.Stop]]\ncommand = \"x\"\n";
    let now = "model = \"a\"\n[[hooks.Stop]]\ncommand = \"y\"\n[projects.\"/a b\"]\ntrust_level = \"trusted\"\n";
    let want = "; new in it: projects.?; changed in it: hooks.Stop";
    assert_eq!(told("part-toml", "/home/me/.codex/config.toml", was, now), want);
}

#[test]
fn a_part_is_what_it_says_and_not_how_it_is_written() {
    let same = "; the same values, written in another way";
    assert_eq!(told("part-same", FILE, r#"{"a":{"b":1,"c":[1,2]}}"#, r#"{ "a" : {"c":[1,2], "\u0062":1} }"#), same);
    // Texts that would be one when put together, a number and its text, and places in a list.
    for (i, (was, now)) in [
        (r#"{"env":{"b":{"x":"yz"}}}"#, r#"{"env":{"b":{"xy":"z"}}}"#),
        (r#"{"env":{"b":1}}"#, r#"{"env":{"b":"1"}}"#),
        (r#"{"env":{"b":[1,2]}}"#, r#"{"env":{"b":[2,1]}}"#),
        (r#"{"env":{"b":["x","y"]}}"#, r#"{"env":{"b":["x1:0","y"]}}"#),
        (r#"{"env":{"b":{"c":[]}}}"#, r#"{"env":{"b":{"d":[]}}}"#),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(told(&format!("part-other-{i}"), FILE, was, now), "; changed in it: env.b", "{was} {now}");
    }
}

#[test]
fn a_name_that_could_be_a_secret_is_not_shown() {
    let now = r#"{"tokens":{"hunter2":1},"env":{"a hunter2":1},"hunter2:x":1}"#;
    assert_eq!(told("part-secret", FILE, "{}", now), "; new in it: env.?, ?, tokens");
    let own = "/home/me/.claude.json";
    let was = r#"{"a\\b":1,"env":{"A":"1"},"projects":{"/x":{"mcpServers":{"m":{"command":"y"}}}}}"#;
    assert_eq!(told("part-own", own, was, &was.replace(":1,", ":2,")), "; what it runs is the same");
    let want = "; changed in it: projects./x.mcpServers.m";
    assert_eq!(told("part-project", own, was, &was.replace(r#""y""#, r#""z""#)), want);
}

#[test]
fn what_cannot_be_followed_says_so() {
    let unknown = "; which part of it changed is not known";
    assert_eq!(told("part-broken", FILE, "{}", r#"{"a":"#), unknown);
    assert_eq!(told("part-mended", FILE, r#"{"a":1,"a":2}"#, "{}"), unknown);
    assert_eq!(told("part-rules", "/home/me/.codex/rules/a.rules", "x", "y"), unknown);
    assert_eq!(told("part-emptied", FILE, r#"{"hooks":{"Stop":[]}}"#, "{}"), "; gone from it: hooks.Stop");
}

#[test]
fn many_parts_do_not_hide_the_one_that_runs() {
    let many = |n: usize| (0..n).map(|i| format!(r#""a{i:03}":{i}"#)).collect::<Vec<_>>().join(",");
    let now = format!(r#"{{{},"z":1,"hooks":{{"Stop":[]}}}}"#, many(20));
    let want = "; new in it: hooks.Stop, a000, a001, a002, a003, a004, a005, a006 and 14 more";
    assert_eq!(told("part-many", FILE, "{}", &now), want);
    // More than a state keeps: by the first names alone.
    let most = |end: &str| format!(r#"{{"env":{{{}}}{end}}}"#, many(300));
    assert_eq!(told("part-more", FILE, &most(""), &most(r#","hooks":{"Stop":[]}"#)), "; new in it: hooks");
    assert_eq!(told("part-more-now", FILE, "{}", &most("")), "; which part of it changed is not known");
    assert_eq!(told("part-most", FILE, "{}", &format!("{{{}}}", many(300))), "; which part of it changed is not known");
}
