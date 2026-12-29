//! What would pass unseen: other spellings of the same thing, and names and files that are not as they should be.

use super::*;
use std::os::unix::ffi::OsStrExt as _;

const AGENT: &str = "read by a coding agent: what it runs by itself, and may do without asking";

#[test]
fn of_claudes_own_file_only_what_it_runs() {
    let m = Machine::new("json");
    let put = |t: &str| m.put("/home/me/.claude.json", t);
    put(r#"{"starts": 7, "tip": "a \"mcpServers\": {", "projects": {"/x": {"history": [], "mcpServers": {}}}}"#);
    let before = m.state();
    assert_eq!(before.records.len(), 0);
    let with = |n: u8, more: &str, run: &str| {
        put(&format!(
            r#"{{"n": {n}, "tip": "a 5\" disk", {more} "p": {{"mcpServers" : {{"a}}": {{"command": "{run}"}}}}}}}}"#
        ));
    };
    with(8, "", "x");
    assert_eq!(m.since(&before), [format!("/home/me/.claude.json: {AGENT}; with p.mcpServers.a}}")]);
    let one = m.state();
    with(9, r#""/new": {"mcpServers": { }, "allowedTools": []},"#, "x");
    assert_eq!(m.since(&one), [""; 0], "a counter, and a project that runs nothing");
    with(9, "", "y");
    assert_eq!(m.since(&one), [format!("/home/me/.claude.json: {AGENT}; changed in it: p.mcpServers.a}}")]);
    with(9, r#""\u0068ooks": {"Stop": ["z"]},"#, "x");
    assert_eq!(m.since(&one).len(), 1, "a key written in another way");
    let of = |p: &str, q: &str| {
        put(&format!(
            r#"{{"projects": {{"{p}": {{"n": [{{"m": 1}}], "allowedTools": ["Bash"]}}, "{q}": {{"n": 2}}}}}}"#
        ));
    };
    of("/mine", "/theirs");
    let mine = m.state();
    of("/theirs", "/mine");
    assert_eq!(m.since(&mine).len(), 1, "the same leave, for another project");
    for odd in [r#"{"n": 1"#, r#"{"n": "1}"#, "}{"] {
        put(odd);
        assert_eq!(m.state().records.len(), 1, "not told as one that runs nothing: {odd}");
    }
}

#[test]
fn other_settings_of_agents_count_whole_and_for_every_account() {
    let m = Machine::new("agents");
    m.put("/home/me/.claude-work/settings.json", "{}");
    let before = m.state();
    assert_eq!(before.records.len(), 1);
    m.put("/etc/claude-code/x.claude.json", "{}");
    assert_eq!(m.since(&before).len(), 1, "not Claude's own file");
    fs::remove_file(m.at("/etc/claude-code/x.claude.json")).unwrap();
    m.put("/home/me/.claude-work/settings.json", r#"{"permissions": {"defaultMode": "bypassPermissions"}}"#);
    assert_eq!(
        m.since(&before),
        [format!("/home/me/.claude-work/settings.json: {AGENT}; new in it: permissions.defaultMode")]
    );
}

#[test]
fn root_and_shells_by_what_they_are_and_not_how_they_are_written() {
    let m = Machine::new("spelling");
    m.put("/etc/group", "root:x:0:\ndocker:x:0999:\n");
    let users = "root:x:0:0::/root:/bin/bash\nweb:x:33:33::/:/usr/sbin/nologin\n";
    m.put("/etc/passwd", users);
    let before = m.state();
    m.put("/etc/group", "root:x:0:\ndocker:x:0999:\npets:x:999:web\nsudo:x:-0:web\n");
    m.put(
        "/etc/passwd",
        &format!("{users}a:x:00:1::/:/sbin/nologin\nb:x:5:999::/:/bin/false\nc:x:6:6::/:/tmp/nologin\nd::0:0\ne:x:-0:5::/:/bin/false\n\n#x\n"),
    );
    assert_eq!(
        m.since(&before),
        [
            "/etc/group: web is in group docker, which is as good as root",
            "/etc/group: web is in group sudo, which can lead to root",
            "/etc/passwd: e can log in, user number '-0'",
            "/etc/passwd: a is root: its user number is 0",
            "/etc/passwd: d is root: its user number is 0, without a password",
            "/etc/passwd: c can log in, user number 6",
            "/etc/passwd: b is in group docker, which is as good as root",
        ]
    );
}

#[test]
fn an_account_by_all_that_lets_someone_in() {
    let m = Machine::new("account");
    let put = |l: &str| m.put("/etc/passwd", l);
    put("a:x:5:6:A:/a:/bin/sh\n");
    let before = m.state();
    put("a:x:5:6:Another name:/a:/bin/sh\n");
    assert_eq!(m.since(&before), [""; 0]);
    let rest = "its password, first group, home or shell is another one now";
    for l in ["a:$6$x:5:6:A:/a:/bin/sh", "a:x:5:7:A:/a:/bin/sh", "a:x:5:6:A:/b:/bin/sh", "a:x:5:6:A:/a:/tmp/sh"] {
        put(l);
        assert_eq!(m.since(&before), [format!("/etc/passwd: a can log in, user number 5; {rest}")], "{l}");
    }
    put("b:x:5:7:A:/a:/bin/sh\n");
    assert_eq!(m.since(&before), ["/etc/passwd: b can log in, user number 5"], "someone else");
}

#[test]
fn a_desktop_file_is_hidden_by_its_own_group_alone() {
    let m = Machine::new("hidden");
    m.put("/home/me/.config/autostart/x.desktop", "[Desktop Entry]\nExec=x\n[Desktop Action a]\nHidden=true\n");
    let none = State::new(Vec::new());
    let is = |note: &str| {
        assert_eq!(m.since(&none), [format!("/home/me/.config/autostart/x.desktop: starts with the desktop{note}")]);
    };
    is("");
    m.put("/home/me/.config/autostart/x.desktop", "[Desktop Entry]\nHidden=true\nExec=x\nHidden=false\n");
    is("");
    m.put("/home/me/.config/autostart/x.desktop", "[Desktop Entry]\nExec=x\n[A]\n[Desktop Entry]\nHidden = true\n");
    is(": not this one, it is Hidden");
    m.put("/home/me/.config/autostart/x.desktop", "[Desktop Entry]\nExec=x\nHidden=1\n");
    is(": not this one, it is Hidden");
}

#[test]
fn hidden_names_where_they_count_and_services_that_are_directories() {
    let m = Machine::new("dots");
    m.put("/home/me/.config/autostart/.x.desktop", "");
    m.put("/etc/cron.d/.placeholder", "");
    m.put("/etc/pacman.d/hooks/.x.hook", "a\n");
    m.put("/etc/containers/systemd/users/1000/a.container", "a\n");
    m.put("/var/service/web/run", "#!/bin/sh\n");
    m.mode("/var/service/web/run", 0o755);
    assert_eq!(
        m.since(&State::new(Vec::new())),
        [
            "/etc/containers/systemd/users/1000/a.container: a container that systemd can start: 1 lines",
            "/etc/pacman.d/hooks/.x.hook: read by the package manager, which runs as root: 1 lines",
            "/home/me/.config/autostart/.x.desktop: starts with the desktop",
            "/var/service/web/run: run when the system starts",
        ]
    );
}

#[test]
fn units_from_elsewhere_and_directories_by_a_link() {
    let m = Machine::new("elsewhere");
    m.put("/home/me/job.service", "a");
    m.put("/usr/lib/systemd/system/p.service", "a");
    let of = |p: &str| m.at(p).to_str().unwrap().to_owned();
    let (link, wants) = ("/etc/systemd/system/job.service", "/etc/systemd/system/x.target.wants");
    m.link(link, &of("/home/me/job.service"));
    m.link("/etc/systemd/system/other.service", &of("/usr/lib/systemd/system/p.service"));
    let before = m.state();
    m.put("/home/me/job.service", "b");
    m.put("/usr/lib/systemd/system/p.service", "b");
    assert_eq!(
        m.since(&before),
        [format!("{link}: another name of job.service; the unit changed")],
        "p is its package's"
    );
    m.put("/home/me/job.service", "a");
    m.put("/etc/systemd/system/.x.service", "a");
    m.link("/etc/systemd/system/y.service", ".x.service");
    let odd = m.state();
    m.put("/etc/systemd/system/.x.service", "b");
    assert_eq!(m.since(&odd), ["/etc/systemd/system/y.service: another name of .x.service; the unit changed"]);
    fs::remove_file(m.at("/etc/systemd/system/y.service")).unwrap();
    // Too large to read, or not this user's to read: by its stamp.
    let grow = |n| fs::File::create(m.at("/home/me/big.service")).unwrap().set_len(n).unwrap();
    grow(1 << 40);
    m.link("/etc/systemd/system/z.service", &of("/home/me/big.service"));
    m.put("/etc/systemd/system/deep/x.service", "a");
    m.link("/etc/systemd/system/y.service", "deep/x.service");
    let odd = m.state();
    grow(1 << 41);
    m.put("/etc/systemd/system/deep/x.service", "b");
    assert_eq!(m.since(&odd).len(), 2);
    fs::remove_file(m.at("/etc/systemd/system/z.service")).unwrap();
    fs::remove_file(m.at("/etc/systemd/system/y.service")).unwrap();
    m.link("/home/me/wants/job.service", "../job.service");
    m.link(wants, &of("/home/me/wants"));
    assert_eq!(m.since(&before), [format!("{wants}/job.service: starts by itself, with x.target")]);
}

#[test]
fn names_that_are_no_text_and_closed_directories_are_told() {
    let m = Machine::new("names");
    m.put("/etc/profile.d/a.sh", "");
    m.put("/home/me/.config/systemd/user/a.service", "");
    let before = m.state();
    let odd = m.at("/etc/profile.d/a.sh").with_file_name(std::ffi::OsStr::from_bytes(b"\xff.sh"));
    fs::write(odd, "").unwrap();
    assert_eq!(m.since(&before), ["/etc/profile.d/\u{fffd}.sh: its name is not text: only that it is there is known"]);
    if crate::sys::call::geteuid() != 0 {
        let dir = "/home/me/.config/systemd/user";
        m.mode(dir, 0o300);
        assert!(m.since(&before).contains(&format!("{dir}: units of systemd; this user cannot read it")));
        m.mode(dir, 0o700);
    }
}

/// What each group lets do is told, and not that all of them are root.
#[test]
fn groups_by_what_they_can_do() {
    let m = Machine::new("groups");
    let before = m.state();
    m.put("/etc/group", "adm:x:4:me\nstaff:x:50:me\nmicrok8s:x:998:me\nvideo:x:44:me\n");
    assert_eq!(
        m.since(&before),
        [
            "/etc/group: me is in group adm, which can read the logs of the system",
            "/etc/group: me is in group microk8s, which is as good as root",
            "/etc/group: me is in group staff, which can write to /usr/local on Debian",
        ]
    );
}

#[test]
fn what_installers_and_agents_leave_in_other_places() {
    let m = Machine::new("places");
    m.put("/home/me/.codex/other.toml", "");
    let before = m.state();
    assert_eq!(before.records.len(), 0);
    let agents = [
        "/etc/claude-code/managed-settings.d/a.json",
        "/home/me/.codex/rules/default.rules",
        "/home/me/.copilot/hooks/a.json",
        "/home/me/.copilot/mcp-config.json",
        "/home/me/.copilot/settings.json",
        "/home/me/.gemini/policies/a.toml",
    ];
    for p in agents {
        m.put(p, "x");
    }
    let mut told = m.since(&before);
    told.sort();
    assert_eq!(told, agents.map(|p| format!("{p}: {AGENT}")));
    let before = m.state();
    let others = [
        (
            "/etc/networkd-dispatcher/routable.d/50-x",
            "run as root when the network changes: not this one, it cannot be run",
        ),
        ("/etc/sysctl.d/k8s.conf", "read when the system starts: 1 lines"),
        ("/etc/zypp/repos.d/x.repo", "says where packages come from: 1 lines"),
        ("/home/me/.bashrc.d/x.sh", "read when a shell starts: 1 lines"),
        ("/usr/share/keyrings/x.gpg", "trusted to sign packages"),
    ];
    for (p, _) in others {
        m.put(p, "x\n");
    }
    let mut told = m.since(&before);
    told.sort();
    assert_eq!(told, others.map(|(p, says)| format!("{p}: {says}")));
}
