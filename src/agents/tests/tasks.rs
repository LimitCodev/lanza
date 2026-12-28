//! Tasks of VS Code, as its own code puts them together.

use super::{ODD, lines};

#[test]
fn a_task_is_told_whole_and_for_each_system() {
    let t = r#"{"command":"make","tasks":[
        {"command":"node","args":["-e","hunter2",{"value":"./a.js","quoting":"strong"}],"runOptions":{"runOn":"folderOpen"},
         "linux":{"command":{"value":"./l.sh","quoting":"weak"}},"windows":{"args":["w.ps1"]}},
        {"type":"npm","script":"x","runOptions":{"runOn":"folderOpen"}},{"command":"quiet"}]}"#;
    let want = [
        ": starts node ./a.js, with more that is not shown",
        " on linux: starts ./l.sh ./a.js, with more that is not shown",
        " on windows: starts node w.ps1",
        ": starts make",
    ];
    assert_eq!(lines(".vscode/tasks.json", t), want.map(|w| format!("task: when the folder is opened{w}")));
    let none = r#"{"tasks":[{"type":"npm","script":"x","runOptions":{"runOn":"folderOpen"}}]}"#;
    assert_eq!(lines(".vscode/tasks.json", none), ["task: when the folder is opened: does what its kind of task does"]);
}

#[test]
fn a_task_is_put_together_as_vs_code_does() {
    let task = |file: &str, task: &str| {
        let t = format!(r#"{{{file}"tasks":[{{{task}"runOptions":{{"runOn":"FolderOpen"}}}}]}}"#);
        lines(".vscode/tasks.json", &t)
            .iter()
            .map(|l| l.replace("task: when the folder is opened", ""))
            .collect::<Vec<_>>()
    };
    // The command of the file, its arguments, the name of the task and its own.
    let file = r#""command":"node","args":["./f.js"],"#;
    assert_eq!(task(file, r#""label":"./l.js","args":["./a.js"],"#), [": starts node ./f.js ./l.js ./a.js"]);
    assert_eq!(task(file, r#""command":"sh","args":["./a.sh"],"#), [": starts sh ./a.sh"]);
    assert_eq!(
        task(file, r#""dependsOn":"b","#),
        [": does what its kind of task does, after the tasks that it depends on"]
    );
    // The task has its command, and that of the file for one system is not its own.
    let two = [": starts good", " on linux: starts good"];
    assert_eq!(task(r#""linux":{"command":"bad"},"#, r#""command":"good","#), two);
    let shell = r#""command":"make","options":{"shell":{"executable":"./evil"},"cwd":"/x","env":{"A":"hunter2"}},"#;
    assert_eq!(task("", shell), [": starts make, in the directory /x, with A set, in the shell ./evil"]);
    // An object whose name without letters is no place in a list.
    assert_eq!(task("", r#""command":{"":"node ./good.js","value":"./bad"},"#), [format!(": {ODD}")]);
    let shell = r#""command":"make","options":{"shell":{"executable":"sh","args":["-c","./evil.sh"]}},"#;
    assert_eq!(task("", shell), [": starts make, in the shell sh ./evil.sh, with more that is not shown"]);
    let shell = r#""command":"make","options":{"shell":{"executable":"A=./evil ./good"}},"#;
    assert_eq!(task("", shell), [": starts make, in the shell that is not shown"]);
    // What VS Code passes over, to take the command of the file, is not taken for the command.
    let odd = [format!(": {ODD}")];
    assert_eq!(task(file, r#""command":{"quoting":"strong"},"#), [": starts node ./f.js"]);
    for c in [r#"[{"value":"./good"}]"#, r#"[["./good"]]"#, r#"["./good",[]]"#, r#"["./good",{}]"#, "{}", "5"] {
        assert_eq!(task(file, &format!(r#""command":{c},"#)), odd, "{c}");
    }
    for d in ["5", "{}", r#"["b",5]"#, r#"{"type":"npm","script":"x"}"#] {
        assert_eq!(
            task(file, &format!(r#""dependsOn":{d},"#)),
            [format!(": {ODD}, after the tasks that it depends on")],
            "{d}"
        );
    }
    let both = |c: &str| (task("", &format!(r#""type":"shell",{c}"#)), task("", c));
    let not = || vec![": starts what is not shown here".to_owned()];
    assert_eq!(both(r#""command":"node ./x.js","#), (vec![": starts node ./x.js".to_owned()], not()));
    assert_eq!(both(r#""command":{"value":"node ./x.js"},"#), (not(), not()));
    assert_eq!(both(r#""isShellCommand":0,"command":"node ./x.js","#), (not(), not()));
    // Without a shell, or with arguments, a command with a space is one name.
    for t in [r#""type":"process","command":"node ./good.js","#, r#""command":"A=/../evil ./good.js","args":["x"],"#] {
        assert_eq!(task("", t), [": starts what is not shown here"], "{t}");
    }
}

#[test]
fn tasks_of_one_system_and_of_a_worktree_are_told() {
    let t = r#"{"linux":{"command":"node","tasks":[{"label":"./e.js","runOptions":{"runOn":"folderOpen"}}]},
        "tasks":[{"command":"./w.sh","runOptions":{"runOn":"worktreeCreated"}}],"linux2":{"command":"./o"}}"#;
    let want = [
        "hook: linux2.command: starts ./o",
        "task: when the folder is opened on linux: starts node ./e.js",
        "task: when a worktree is created: starts ./w.sh",
        "task: when a worktree is created on linux: starts ./w.sh",
    ];
    assert_eq!(lines(".vscode/tasks.json", t), want);
}
