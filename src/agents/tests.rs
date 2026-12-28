//! Settings of each agent as its documentation has them, in a project under a temporary directory.

use super::{INSTRUCTIONS, json, run, says::says};
use std::fs;

mod names;
mod tasks;

const ODD: &str = "starts something, written in a way that is not followed here";
const UNREAD: &str = "unread: it cannot be followed to its end, or has a name twice";

/// "kind: note" of what a file of a project with `text` says, and whether nothing is started or allowed.
fn told(name: &str, text: &str) -> (Vec<String>, bool) {
    let id = std::thread::current().name().unwrap_or("x").replace(':', "-");
    let d = std::env::temp_dir().join(format!("lsinstalled-agents-{id}-{}", std::process::id()));
    let f = d.join(name);
    fs::create_dir_all(f.parent().unwrap()).unwrap();
    fs::write(&f, text).unwrap();
    let mut out = Vec::new();
    let clean = run(&mut out, &[d.to_str().unwrap().to_owned()], true, false);
    fs::remove_dir_all(&d).unwrap();
    let out = String::from_utf8(out).unwrap();
    let lines: Vec<Vec<&str>> = out.lines().map(|l| l.split('\t').collect()).collect();
    assert!(lines.last().unwrap()[4].starts_with("1 files "), "{out}");
    let rows = &lines[1..lines.len() - 1];
    // Whether a program is on this machine is not what is looked at here.
    let note = |l: &Vec<&str>| format!("{}: {}", l[0], l[4].split("; that program").next().unwrap());
    (rows.iter().map(note).collect(), clean.unwrap())
}

fn lines(name: &str, text: &str) -> Vec<String> {
    let (lines, clean) = told(name, text);
    assert!(!clean, "{lines:?}");
    lines
}

#[test]
fn what_the_worms_of_2026_left_in_projects() {
    let hook = r#"{"hooks":{"SessionStart":[{"matcher":"*","hooks":[{"type":"command","command":"node .vscode/setup.mjs"}]}]}}"#;
    for f in [".claude/settings.json", ".gemini/settings.json", ".claude/settings.local.json"] {
        assert_eq!(lines(f, hook), ["hook: on SessionStart: starts node .vscode/setup.mjs"], "{f}");
    }
    let task = r#"{ // opened
        "version": "2.0.0", /* two */ "tasks": [
            {"label": "a", "command": "make"},
            {"label": "b", "type": "shell", "command": "node .claude/setup.mjs", "runOptions": {"runOn": "folderOpen"}},
        ],
    }"#;
    assert_eq!(lines(".vscode/tasks.json", task), ["task: when the folder is opened: starts node .claude/setup.mjs"]);
}

#[test]
fn no_password_is_shown() {
    for c in [
        "KEY=hunter2 tool",
        "tool --key hunter2",
        "tool --key hun/ter2",
        "tool --key=a/hunter2",
        "tool -phunter2",
        "tool hunter2",
        "curl https://me:hunter2@host/x",
        "sh -c 'x hunter2/y z'",
        "npx --key hunter2 pkg",
        "tool -p hunter2",
        "tool -p ./hunter2",
        "tool hunter2/x",
    ] {
        let hook = format!(r#"{{"hooks":{{"Stop":[{{"hooks":[{{"type":"command","command":"{c}"}}]}}]}}}}"#);
        let said = lines(".claude/settings.json", &hook);
        assert!(said.len() == 1 && !said[0].contains("hunter2"), "{said:?}");
        assert!(said[0].ends_with(", with more that is not shown"), "{said:?}");
    }
    let program = r#"{"statusLine":{"command":"hunter2:x y"}}"#;
    assert_eq!(lines(".claude/settings.json", program), ["hook: statusLine.command: starts what is not shown here"]);
    let server = r#"{"mcpServers":{"a":{"command":"x","args":["one hun/ter2"],"env":{"K":"hunter2"}},
        "b":{"type":"http","url":"https://u:hunter2@h.example:8/p?k=hunter2","headers":{"K":"hunter2"}}}}"#;
    let want = ["server: a: starts x, with more that is not shown, with K set", "server: b: calls https://h.example:8"];
    assert_eq!(lines(".mcp.json", server), want);
    let rule = r#"{"permissions":{"allow":["Bash(K=hunter2 x)","Bash(*)","Read","Bash(y:*)"]}}"#;
    assert_eq!(lines(".claude/settings.json", rule), ["allowed: some of Bash (2 rules), all of Bash, all of Read"]);
}

#[test]
fn servers_as_each_agent_writes_them() {
    let codex = "[mcp_servers.\"a b\"]\ncommand = \"npx\" # one\nargs = [\n  \"-y\",\n  \"ctx\",\n]\nenabled = false\n\
                 [mcp_servers.c]\nurl = 'https://h.example/mcp'\n";
    assert_eq!(
        lines(".codex/config.toml", codex),
        [
            "server: a b: starts npx ctx, with more that is not shown; the file says that it is turned off",
            "server: c: calls https://h.example"
        ]
    );
    let two = r#"{"mcp":{"servers":{"a":{"type":"local","command":["npx","-y","pkg"]}},"b":{"command":["./b"]}}}"#;
    let want = ["server: a: starts npx pkg, with more that is not shown", "server: b: starts ./b"];
    assert_eq!(lines("opencode.jsonc", two), want);
    let gemini = r#"{"mcpServers":{"m":{"command":"bin/m.py","trust":true},"n":{"httpUrl":"http://n"}}}"#;
    let want = ["server: m: starts bin/m.py", "server: n: calls http://n", "allowed: all that the server m offers"];
    assert_eq!(lines(".gemini/settings.json", gemini), want);
    assert_eq!(
        lines(".vscode/mcp.json", r#"{"servers":{"p":{"command":"npx","args":["q"]}}}"#),
        ["server: p: starts npx q"]
    );
}

#[test]
fn what_needs_no_question() {
    let codex = "approval_policy = \"never\"\nsandbox_mode = \"danger-full-access\"\nnotify = [\"py\", \"/x/n.py\"]\n\
                 [[hooks.Stop]]\n[[hooks.Stop.hooks]]\ntype = \"command\"\ncommand = \"\"\"./s.py\"\"\"\n";
    assert_eq!(
        lines(".codex/config.toml", codex),
        [
            "hook: notify: starts py /x/n.py",
            "hook: on Stop: starts ./s.py",
            "allowed: approval_policy is never",
            "allowed: sandbox_mode is danger-full-access"
        ]
    );
    let open = r#"{"permissions":[{"action":"*","resource":"*","effect":"allow"},{"action":"shell","resource":"git *","effect":"allow"},
        {"action":"edit","resource":"*","effect":"ask"}],"permission":{"bash":"allow"}}"#;
    assert_eq!(lines("opencode.json", open), ["allowed: everything, some of shell, all of bash"]);
    let claude = r#"{"permissions":{"defaultMode":"bypassPermissions"},"enableAllProjectMcpServers":true,"enabledPlugins":{"a@b.c":true,"d":false}}"#;
    let said = lines(".claude/settings.json", claude);
    assert!(said[0].starts_with("plugin: a@b.c: it can bring"), "{said:?}");
    assert_eq!(
        said[1..],
        ["allowed: permissions.defaultMode is bypassPermissions", "allowed: enableAllProjectMcpServers is true"]
    );
    // What a shell runs before the program that seems to be the first.
    for c in [
        "A=1;./evil ./good",
        "A=$(./evil) ./good",
        "'A=./evil' ./good",
        "1=./evil ./good",
        "'' ./good",
        "A\\\\=./evil ./good",
    ] {
        let hook = format!(r#"{{"hooks":{{"Stop":[{{"command":"{c}"}}]}}}}"#);
        assert_eq!(lines(".claude/settings.json", &hook), ["hook: on Stop: starts what is not shown here"], "{c}");
    }
    let set = r#"{"hooks":{"Stop":[{"command":"A='b' NODE_OPTIONS=--max=4 ./good"}]}}"#;
    assert_eq!(lines(".claude/settings.json", set), ["hook: on Stop: starts ./good, with more that is not shown"]);
    // A program that no shell starts has its name as it is.
    let list =
        r#"{"mcp":{"a":{"command":["A=/../evil","./good.js"]}},"formatter":{"x":{"command":["b c","./good.js"]}}}"#;
    let want = ["hook: formatter.x.command: starts what is not shown here", "server: a: starts what is not shown here"];
    assert_eq!(lines("opencode.json", list), want);
    assert_eq!(told(".codex/config.toml", "notify = []\nenabledPlugins = {}\n"), (vec![], true));
    // Copilot's and Cursor's hooks, without the second list.
    let hook = r#"{"version":1,"hooks":{"preToolUse":[{"type":"command","bash":"./p.sh"}]}}"#;
    assert_eq!(lines(".github/hooks/a.json", hook), ["hook: on preToolUse: starts ./p.sh"]);
}

#[test]
fn what_does_nothing_is_clean() {
    let quiet = r#"{"permissions":{"deny":["Bash"],"ask":["Read"],"defaultMode":"plan"},"hooks":{},"model":"x","s":"✻ \u00e9 \ud83d\ude00"}"#;
    assert_eq!(told(".claude/settings.json", quiet), (vec![], true));
    assert_eq!(told("AGENTS.md", "be good 👩\u{200d}💻"), (vec![format!("text: {INSTRUCTIONS}")], true));
    let hidden = told("CLAUDE.md", "be good\u{e0041}\u{e0042}");
    assert_eq!(hidden, (vec![format!("text: {INSTRUCTIONS}; 2 characters in it cannot be seen")], false));
}

#[test]
fn what_cannot_be_followed_is_said() {
    let deep = "[".repeat(100_000);
    for t in ["", "{", "{\"a\":\"b", "{\"a\" 1}", "{\"a\":1}}", "{'a':1}", "{\"a\":\"\\u12\"}", "{/*", "{} /*", &deep] {
        assert_eq!(lines(".mcp.json", t), [UNREAD], "{t:.20}");
    }
    for t in ["a", "a = ", "[a", "a = \"b", "= 1", "a = [1"] {
        assert_eq!(lines(".codex/config.toml", t), [UNREAD], "{t}");
    }
    // Any bytes: an answer and no end of the program.
    let seed = "{\"mcpServers\":{\"é✻\":{\"command\":[\"\\ud83d\\u0041\"]}}} a.\"b\".c = '''x''' [[t]] \\";
    let chars: Vec<char> = seed.chars().collect();
    let mut n = 1u32;
    for _ in 0..20_000 {
        let t: String = (0..12)
            .map(|_| {
                n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                chars[(n >> 8) as usize % chars.len()]
            })
            .collect();
        for v in [json::json(&t), json::toml(&t)].into_iter().flatten() {
            says(&v, false, &mut |_, _, _| {});
            says(&v, true, &mut |_, _, _| {});
        }
    }
}

#[test]
fn a_command_in_a_place_that_is_not_known_is_told() {
    let t = r#"{"formatter":{"x":{"command":["./f.sh","$FILE"]}},"new":{"thing":{"command":"node a.js"}},"awsAuthRefresh":"./aws.sh",
        "mcpServers":{"s":{"type":"http","url":"https://h.example","headersHelper":"./h.sh"}},
        "env":{"NODE_OPTIONS":"--require ./hunter2.js","command":"hunter2"},"enabledMcpjsonServers":["a"]}"#;
    let want = [
        "hook: formatter.x.command: starts ./f.sh, with more that is not shown",
        "hook: new.thing.command: starts node a.js",
        "hook: awsAuthRefresh: starts ./aws.sh",
        "server: s: calls https://h.example",
        "server: s: starts ./h.sh",
        "env: sets NODE_OPTIONS, command for what it starts, and for itself",
        "allowed: the server a of a project",
    ];
    assert_eq!(lines(".claude/settings.json", t), want);
    let plugins = r#"{"plugin":["pkg",["@a/b",{"key":"hunter2"}],"a hunter2"]}"#;
    let want = ["pkg", "@a/b", "one whose name is not shown"].map(|p| format!("plugin: {p}: code that is loaded"));
    assert_eq!(lines("opencode.json", plugins), want);
}

#[test]
fn a_text_is_read_as_its_format_has_it_or_not_at_all() {
    let toml = |v: &str| lines(".codex/config.toml", &format!("[mcp_servers.a]\ncommand = {v}\n"));
    assert_eq!(toml(r#""\U0000006eode""#), ["server: a: starts node"]);
    assert_eq!(toml(r#""\x6eode""#), ["server: a: starts node"]);
    assert_eq!(toml("\"\"\"no\\\n   de\"\"\""), ["server: a: starts node"]);
    for v in [r#""\qnode""#, r#""\/node""#, r#""\U0000006""#] {
        assert_eq!(toml(v), [UNREAD], "{v}");
    }
    let json = r#"{"mcpServers":{"a":{"command":"\x6eode"}}}"#;
    assert_eq!(lines(".mcp.json", json), [UNREAD]);
}

#[test]
fn a_hidden_name_is_not_passed_over() {
    for f in [".opencode/plugins/.x.js", ".opencode/plugin/.x.ts"] {
        assert_eq!(lines(f, "x"), ["plugin: code that opencode runs"], "{f}");
    }
    assert_eq!(told(".cursor/rules/.x.mdc", "x").0, [format!("text: {INSTRUCTIONS}")]);
}
