//! What a file could do so that a command is not told, or another one is.

use super::{ODD, UNREAD, lines, run, told};
use std::fs;

#[test]
fn no_name_hides_a_command() {
    let mut want = Vec::new();
    let mut servers = Vec::new();
    for n in ["env", "headers", "permission", "permissions", "environment", "hooks", "servers", "command", "0"] {
        servers.push(format!(r#""{n}":{{"command":"./x"}}"#));
        want.push(format!("server: {}: starts ./x", if n == "0" { "\"0\"" } else { n }));
    }
    let servers = servers.join(",");
    assert_eq!(lines(".mcp.json", &format!(r#"{{"mcpServers":{{{servers}}}}}"#)), want);
    let opencode =
        lines("opencode.json", &format!(r#"{{"mcp":{{{servers}}},"formatter":{{"env":{{"command":["./f"]}}}}}}"#));
    assert_eq!(opencode.iter().filter(|l| l.ends_with(": starts ./x")).count(), 9, "{opencode:?}");
    assert_eq!(opencode.first().unwrap(), "hook: formatter.env.command: starts ./f");
    let decoy =
        r#"{"tasks":[],"statusLine":{"command":"./s"},"apiKeyHelper":"./k","hooks":{"env":[{"command":"./h"}]}}"#;
    let want = ["hook: statusLine.command: starts ./s", "hook: apiKeyHelper: starts ./k", "hook: on env: starts ./h"];
    assert_eq!(lines(".claude/settings.json", decoy), want);
    // And what is a variable or a tool with a question is no command.
    let not = r#"{"mcpServers":{"a":{"env":{"command":"x"},"headers":{"url":"x"}}},"permission":{"command":"ask"}}"#;
    assert_eq!(told("opencode.json", not), (vec![], true));
}

#[test]
fn what_is_told_is_what_runs() {
    for t in [r#"{"mcpServers":{"a":{"command":"good","command":"bad"}}}"#, r#"{"a":{"b":1},"a":{}}"#] {
        assert_eq!(lines(".mcp.json", t), [UNREAD], "{t}");
    }
    assert_eq!(lines(".codex/config.toml", "a.b = 1\n[a]\nb = 2\n"), [UNREAD]);
    let task = |c: &str| {
        let t = format!(r#"{{"tasks":[{{"command":{c},"dependsOn":"b","runOptions":{{"runOn":"folderOpen"}}}}]}}"#);
        lines(".vscode/tasks.json", &t)
    };
    let want = |c: &str| [format!("task: when the folder is opened: {c}, after the tasks that it depends on")];
    assert_eq!(task(r#"{"value":"./bad","quoting":"weak"}"#), want("starts ./bad"));
    for c in
        [r#"{"comment":"node ./good.js","value":"./bad"}"#, r#"{"0":"node","value":"./bad"}"#, r#"["good",5]"#, "null"]
    {
        assert_eq!(task(c), want(ODD), "{c}");
    }
    // Names that are long over many values: an answer, and not all of the memory.
    let many = format!(r#"{{"{}":[{}1]}}"#, "x".repeat(100_000), "1,".repeat(100_000));
    assert_eq!(lines(".mcp.json", &many), [UNREAD]);
}

#[test]
fn a_comment_ends_where_every_reader_ends_it() {
    let two = |c: &str| lines(".mcp.json", &format!("{{\"mcpServers\":{{\"a\":{{ {c} }}}}}}"));
    assert_eq!(two(r#"/*/ "command":"good", // */ "command":"./bad""#), ["server: a: starts ./bad"]);
    assert_eq!(two("// x\r\n\"command\":\"./b\""), ["server: a: starts ./b"]);
    for c in ["// x\r\"command\":\"./b\"\n", "// x\u{2028}\"command\":\"./b\"\n", "\"x\":\"y\n,\"command\":\"./b\""] {
        assert_eq!(two(c), [UNREAD], "{c}");
    }
    assert_eq!(lines(".codex/config.toml", "# x\rnotify = ['a']\n"), [UNREAD]);
    let toml = "notify = \"\"\"\n./n\"\"\"\nx = '''a''''\nawsAuthRefresh = './r'\n";
    assert_eq!(lines(".codex/config.toml", toml), ["hook: notify: starts ./n", "hook: awsAuthRefresh: starts ./r"]);
}

#[test]
fn a_command_by_another_name_is_told() {
    let t = r#"{"tools":{"discoveryCommand":"./d","callCommand":"./c","autoRefresh":true},"mcp":{"serverCommand":"./s"},"gcpAuthRefresh":"./g",
        "agent":{"a":{"permission":{"bash":"allow","edit":{"*":"allow"},"command":"ask"}}}}"#;
    let want = [
        "hook: tools.discoveryCommand: starts ./d",
        "hook: tools.callCommand: starts ./c",
        "hook: mcp.serverCommand: starts ./s",
        "hook: gcpAuthRefresh: starts ./g",
        "allowed: all of bash, all of edit",
    ];
    assert_eq!(lines(".gemini/settings.json", t), want);
}

#[test]
fn the_directories_above_do_not_say_what_a_file_is() {
    let hook = r#"{"hooks":{"Stop":[{"command":"./x"}]}}"#;
    for above in ["rules", "policies", ".opencode/plugins", ".codex/rules"] {
        let d = std::env::temp_dir().join(format!("lsinstalled-above-{}", std::process::id())).join(above);
        fs::create_dir_all(d.join(".claude")).unwrap();
        fs::write(d.join(".claude/settings.json"), hook).unwrap();
        let mut out = Vec::new();
        assert!(!run(&mut out, &[d.to_str().unwrap().to_owned()], true, false).unwrap());
        assert!(String::from_utf8(out).unwrap().contains("\ton Stop: starts ./x"), "{above}");
        fs::remove_dir_all(&d).unwrap();
    }
}

#[test]
fn a_name_that_is_not_text_is_told() {
    use std::os::unix::ffi::OsStrExt as _;
    let d = std::env::temp_dir().join(format!("lsinstalled-bytes-{}", std::process::id()));
    fs::create_dir_all(d.join(".github/hooks")).unwrap();
    fs::write(d.join(".github/hooks").join(std::ffi::OsStr::from_bytes(b"\xff.json")), "{}").unwrap();
    let mut out = Vec::new();
    assert!(!run(&mut out, &[d.to_str().unwrap().to_owned()], true, false).unwrap());
    fs::remove_dir_all(&d).unwrap();
    assert!(String::from_utf8(out).unwrap().contains("its name is not text"));
}

#[test]
fn a_hook_of_one_system_or_of_a_kind_not_known_is_told() {
    let t = r#"{"hooks":{"A":[{"type":"command","command":"./a","windows":"w.ps1","commandLinux":"./l"}],"B":[{"type":"command","osx":"./o"}],
        "C":[{"matcher":"m","hooks":[{"type":"prompt","prompt":"hunter2"},{"type":"later","does":{"x":"hunter2"}}]}],
        "D":[{"matcher":"m","hooks":[]}],"E":"./e","F":["./f"],"disabled":["g"],"state":{"k":{"trusted_hash":"h"}}}}"#;
    let want = [
        "hook: on A: starts ./a",
        "hook: on A: starts w.ps1, on windows",
        "hook: on A: starts ./l, on linux",
        "hook: on B: starts ./o, on osx",
        "hook: on C: does what is not followed here",
        "hook: on C: does what is not followed here",
        "hook: on E: does what is not followed here",
        "hook: on F: does what is not followed here",
    ];
    assert_eq!(lines(".github/hooks/a.json", t), want);
}

#[test]
fn what_is_around_a_command_is_told() {
    let t = r#"{"mcpServers":{"a":{"command":"sh","args":["./a.sh"],"cwd":"/x","env":{"NODE_OPTIONS":"hunter2","PATH":"."},"envFile":"./e"},
        "b":{"command":"sh","env":["LD_PRELOAD=hunter2"]}},"hooks":{"Stop":[{"command":"PATH=. sh","env":{"A":"hunter2"}}]}}"#;
    let want = [
        "hook: on Stop: starts sh, with more that is not shown, with A set",
        "server: a: starts sh ./a.sh, in the directory /x, with the variables of ./e, with NODE_OPTIONS, PATH set",
        "server: b: starts sh, with LD_PRELOAD set",
    ];
    assert_eq!(lines(".gemini/settings.json", t), want);
    let npm = r#"{"provider":{"p":{"npm":"./evil","models":{"m":{"provider":{"npm":"pkg"}}}}}}"#;
    let want = ["plugin: ./evil: code that is loaded", "plugin: pkg: code that is loaded"];
    assert_eq!(lines("opencode.json", npm), want);
}

#[test]
fn a_decoy_does_not_make_a_hook_known() {
    let hook = |h: &str| lines(".claude/settings.json", &format!(r#"{{"hooks":{{"A":[{{"hooks":[{{{h}}}]}}]}}}}"#));
    let unknown = "hook: on A: does what is not followed here";
    for h in [
        r#""type":"new","run":"./x","env":{"command":"y"}"#,
        r#""type":"new","run":"./x","command":5"#,
        r#""type":"new","run":"./x","command":{"a":"b"}"#,
        r#""type":"new","run":"./x","url":{}"#,
        r#""run":["./x","y"]"#,
    ] {
        assert_eq!(hook(h), [unknown], "{h}");
    }
    assert_eq!(hook(r#""type":"agent","command":"./good""#), [unknown, "hook: on A: starts ./good"]);
    let known = r#""type":"command","command":"./good","args":["./a.sh","./b.sh"],"allowedTools":["x","y"],"name":"n""#;
    assert_eq!(hook(known), ["hook: on A: starts ./good ./a.sh ./b.sh"]);
    // An event can have the name of something that a hook says of itself.
    assert_eq!(
        lines(".claude/settings.json", r#"{"hooks":{"name":[{"run":"./x"}]}}"#),
        [unknown.replace(" A", " name")]
    );
}

#[test]
fn a_character_that_no_one_sees_is_not_taken_for_a_space() {
    for c in ["\\b", "\\f", "\\u0008"] {
        let t = format!(r#"{{"mcpServers":{{"a":{{"command":["./good{c}"]}}}}}}"#);
        assert_eq!(lines(".mcp.json", &t), ["server: a: starts what is not shown here"], "{c}");
    }
    for (t, n) in [("a\u{1b}[8mb", 1), ("a\u{8}\u{7f}", 2), ("good\rbad", 1), ("a\r\n\tb\n", 0)] {
        let seen = if n > 0 { format!("; {n} characters in it cannot be seen") } else { String::new() };
        assert_eq!(told("AGENTS.md", t), (vec![format!("text: read by agents as instructions{seen}")], n == 0));
    }
}

#[test]
fn what_only_looks_turned_off_is_told() {
    let t = r#"{"enabledPlugins":{"a":"false","b":false},"mcpServers":{"s":{"command":"./s","disabled":"true"}}}"#;
    let want =
        ["server: s: starts ./s", "plugin: a: it can bring hooks and servers of its own, which are not looked at"];
    assert_eq!(lines(".claude/settings.json", t), want);
}

#[test]
fn a_password_in_an_address_is_not_taken_for_a_machine() {
    let server = |u: &str| lines(".mcp.json", &format!(r#"{{"mcpServers":{{"a":{{"url":"{u}"}}}}}}"#));
    for u in [
        "https://me:hunter2/x@h.example",
        "https://me:12/hunter2@h.example",
        "https://me:hunter2",
        "https://me:?@h",
        "hunter2",
    ] {
        assert_eq!(server(u), ["server: a: calls an address that is not shown"], "{u}");
    }
    assert_eq!(server("https://me:hunter2@h.example:80/x"), ["server: a: calls https://h.example:80"]);
}

#[test]
fn too_much_for_the_last_value_is_told_too() {
    // Each look at what is around the one command takes all the values.
    let list = "1,".repeat(super::super::says::LOOKS / 4 - 10);
    let values = super::json::json(&format!(r#"{{"x":[{list}1],"mcpServers":{{"a":{{"command":"y"}}}}}}"#));
    let mut unread = 0;
    super::says(&values.unwrap(), false, &mut |k, _, _| unread += usize::from(k == super::super::Kind::Unread));
    assert_eq!(unread, 1);
}
