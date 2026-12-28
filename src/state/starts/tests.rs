//! What starts by itself, on a made-up machine under a temporary directory.

use super::*;
use crate::state::record::State;
use std::{
    fs,
    os::unix::fs::{PermissionsExt as _, symlink},
};

struct Machine(std::path::PathBuf);

impl Machine {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("lsinstalled-starts-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("home/me")).unwrap();
        Machine(d)
    }

    fn at(&self, p: &str) -> std::path::PathBuf {
        let p = self.0.join(&p[1..]);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        p
    }

    fn put(&self, p: &str, text: &str) {
        fs::write(self.at(p), text).unwrap();
    }

    fn mode(&self, p: &str, mode: u32) {
        fs::set_permissions(self.at(p), fs::Permissions::from_mode(mode)).unwrap();
    }

    fn link(&self, p: &str, to: &str) {
        let _ = fs::remove_file(self.at(p));
        symlink(to, self.at(p)).unwrap();
    }

    fn state(&self) -> State {
        let root = self.0.to_str().unwrap();
        State::new(all(root, Some(&format!("{root}/home/me"))))
    }

    /// "path: note" of each difference, `-` before what is gone.
    fn since(&self, before: &State) -> Vec<String> {
        let (now, root) = (self.state(), self.0.to_str().unwrap());
        let mut out = Vec::new();
        for (_, key, was, is) in before.differences(&now) {
            let path = key.strip_prefix(root).unwrap();
            match (&was[..], &is[..]) {
                ([w], [i]) => out.push(format!("{path}: {}", note(key, i, w))),
                (w, i) => {
                    out.extend(w.iter().map(|w| format!("-{path}: {}", note(key, w, ""))));
                    out.extend(i.iter().map(|i| format!("{path}: {}", note(key, i, ""))));
                }
            }
        }
        out
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_unit_starts_by_its_link_and_not_by_being_there() {
    let m = Machine::new("units");
    let none = m.state();
    assert_eq!(none.records.len(), 0);
    m.put("/home/me/.config/systemd/user/bank.service", "[Service]\nExecStart=/bin/true\n");
    let there = m.state();
    assert_eq!(
        m.since(&none),
        [
            "/home/me/.config/systemd/user/bank.service: a unit: a link to it in a .wants directory says whether it starts by itself"
        ]
    );
    m.put("/home/me/.config/systemd/user/bank.service.env", "A=1\n");
    assert_eq!(
        m.since(&there),
        ["/home/me/.config/systemd/user/bank.service.env: beside the units of systemd, and not one"]
    );
    fs::remove_file(m.at("/home/me/.config/systemd/user/bank.service.env")).unwrap();
    let wants = "/home/me/.config/systemd/user/default.target.wants/bank.service";
    m.link(wants, "../bank.service");
    assert_eq!(m.since(&there), [format!("{wants}: starts by itself, with default.target")]);
    let on = m.state();
    fs::remove_file(m.at("/home/me/.config/systemd/user/bank.service")).unwrap();
    assert_eq!(
        m.since(&on),
        [
            "-/home/me/.config/systemd/user/bank.service: a unit: a link to it in a .wants directory says whether it starts by itself".to_owned(),
            format!(
                "{wants}: starts by itself, with default.target, if there is a unit of that name: not where it leads"
            )
        ]
    );
}

#[test]
fn units_by_other_names_masked_changed_or_until_the_next_boot() {
    let m = Machine::new("more-units");
    m.put("/etc/systemd/system/real.service", "");
    let before = m.state();
    m.link("/etc/systemd/system/alias.service", "real.service");
    m.link("/etc/systemd/system/no.service", "/dev/null");
    m.put("/etc/systemd/system/real.service.d/more.conf", "[Service]\n");
    m.link("/etc/systemd/system/a.target.requires/real.service", "../real.service");
    m.link("/etc/systemd/system/b.target.upholds/x@1.service", "../real.service");
    m.link("/run/systemd/system/c.target.wants/real.service", "../../../../etc/systemd/system/real.service");
    assert_eq!(
        m.since(&before),
        [
            "/etc/systemd/system/a.target.requires/real.service: starts by itself, with a.target",
            "/etc/systemd/system/alias.service: another name of real.service",
            "/etc/systemd/system/b.target.upholds/x@1.service: starts by itself, with b.target",
            "/etc/systemd/system/no.service: masked: it cannot start",
            "/etc/systemd/system/real.service.d/more.conf: changes how real.service runs",
            "/run/systemd/system/c.target.wants/real.service: starts by itself, with c.target; until the next boot",
        ]
    );
}

#[test]
fn the_same_text_written_again_is_the_same() {
    let m = Machine::new("again");
    let passwd = "root:x:0:0::/root:/bin/bash\nme:x:1000:1000::/home/me:/bin/zsh\nweb:x:33:33::/:/usr/sbin/nologin\n";
    m.put("/etc/passwd", passwd);
    m.put("/home/me/.bashrc", "# mine\nPATH=/x\n\nalias a=b\n");
    m.link("/etc/systemd/system/x.target.wants/a.service", "/nowhere");
    let before = m.state();
    m.put("/etc/new", passwd);
    fs::rename(m.at("/etc/new"), m.at("/etc/passwd")).unwrap();
    m.put("/home/me/.bashrc", "# mine\nPATH=/x\n\nalias a=b\n");
    m.link("/etc/systemd/system/x.target.wants/a.service", "/nowhere");
    assert_eq!(m.since(&before), [""; 0]);
    m.put("/home/me/.bashrc", "# mine\nPATH=/x\n\nalias a=b\n. nvm.sh\n");
    assert_eq!(m.since(&before), ["/home/me/.bashrc: read when a shell starts: 3 lines, was 2"]);
}

#[test]
fn accounts_and_groups_one_by_one() {
    let m = Machine::new("accounts");
    m.put("/etc/passwd", "root:x:0:0::/root:/bin/bash\nweb:x:33:33::/:/usr/sbin/nologin\n");
    m.put("/etc/group", "root:x:0:\ndocker:x:999:\nusers:x:100:me\n");
    let before = m.state();
    m.put("/etc/passwd", "root:x:0:0::/root:/bin/bash\nweb:x:33:33::/:/bin/sh\ntoor:x:0:0::/:/usr/sbin/nologin\n");
    m.put("/etc/group", "root:x:0:\ndocker:x:999:me,you\nusers:x:100:me,you\n");
    assert_eq!(
        m.since(&before),
        [
            "/etc/group: me is in group docker, which is as good as root",
            "/etc/group: you is in group docker, which is as good as root",
            "/etc/passwd: toor is root: its user number is 0",
            "/etc/passwd: web can log in, user number 33",
        ]
    );
}

#[test]
fn jobs_keys_and_what_is_passed_over() {
    let m = Machine::new("jobs");
    m.put("/etc/crontab", "SHELL=/bin/sh\n# m h\n17 * * * * root a\n");
    m.put("/etc/cron.daily/sweep", "#!/bin/sh\n");
    m.put("/etc/cron.daily/.placeholder", "");
    m.put("/home/me/.config/autostart/x.desktop", "[Desktop Entry]\nExec=x\n");
    let before = m.state();
    m.put("/etc/crontab", "SHELL=/bin/sh\n# m h\n17 * * * * root a\n@reboot root b=1\n");
    m.mode("/etc/cron.daily/sweep", 0o755);
    m.put("/home/me/.config/autostart/x.desktop", "[Desktop Entry]\nExec=x\nHidden=true\n");
    m.put("/home/me/.ssh/authorized_keys", "ssh-ed25519 AAAA secret@host\n");
    m.put("/var/lib/systemd/linger/me", "");
    assert_eq!(
        m.since(&before),
        [
            "/etc/cron.daily/sweep: run by cron; it could not be run before",
            "/etc/crontab: run by cron: 2 jobs, was 1",
            "/home/me/.config/autostart/x.desktop: starts with the desktop: not this one, it is Hidden",
            "/home/me/.ssh/authorized_keys: can log in as this user over ssh: 1 keys",
            "/var/lib/systemd/linger/me: the services of this user start at boot, without a login",
        ]
    );
    m.mode("/etc/cron.daily/sweep", 0o644);
    assert!(m.since(&before).iter().all(|l| !l.contains("sweep")));
    assert!(!m.state().text().contains("secret"), "no text of a file is kept");
}

#[test]
fn what_cannot_be_read_still_tells_that_it_changed() {
    if crate::sys::call::geteuid() == 0 {
        return;
    }
    let m = Machine::new("closed");
    m.put("/etc/sudoers", "root ALL\n");
    m.put("/var/spool/cron/crontabs/me", "* * * * * x\n");
    m.mode("/etc/sudoers", 0);
    m.mode("/var/spool/cron/crontabs", 0o300);
    let wants = "/etc/systemd/system/x.target.wants/a.service";
    m.put("/closed/a.service", "");
    m.link(wants, m.at("/closed/a.service").to_str().unwrap());
    let there = m.state();
    m.mode("/closed", 0);
    assert_eq!(m.since(&there), [format!("{wants}: starts by itself, with x.target")], "it may be there");
    m.mode("/closed", 0o700);
    fs::remove_file(m.at(wants)).unwrap();
    let before = m.state();
    assert_eq!(before.records.len(), 2);
    assert_eq!(m.since(&before), [""; 0]);
    m.put("/var/spool/cron/crontabs/you", "* * * * * x\n");
    fs::remove_file(m.at("/etc/sudoers")).unwrap();
    m.put("/etc/sudoers", "me ALL\n");
    m.mode("/etc/sudoers", 0);
    assert_eq!(
        m.since(&before),
        [
            "/etc/sudoers: says who can become root; changed, and this user cannot read it",
            "/var/spool/cron/crontabs: run by cron; changed, and this user cannot read it",
        ]
    );
    m.mode("/var/spool/cron/crontabs", 0o700);
}

#[test]
fn neither_a_pipe_nor_a_huge_file_nor_a_circle_stops_it() {
    let m = Machine::new("odd");
    let pipe = std::process::Command::new("mkfifo").arg(m.at("/home/me/.bashrc")).status();
    assert!(pipe.is_ok_and(|s| s.success()));
    m.link("/home/me/.zshrc", ".zshrc");
    m.link("/home/me/.profile", "/dev/zero");
    fs::File::create(m.at("/etc/hosts")).unwrap().set_len(1 << 40).unwrap();
    fs::create_dir(m.at("/home/me/.gitconfig")).unwrap();
    let before = m.state();
    let of = |k: &str| before.records.iter().filter(|r| r.key.ends_with(k)).count();
    assert_eq!([".bashrc", ".zshrc", ".profile", "/hosts", ".gitconfig"].map(of), [0, 1, 1, 1, 0]);
    assert_eq!(m.since(&before), [""; 0]);
}

#[test]
fn a_file_that_became_a_link_says_where_it_leads() {
    let m = Machine::new("links");
    m.put("/home/me/.bashrc", "a\n");
    m.put("/home/me/dots/bashrc", "a\n");
    let before = m.state();
    m.link("/home/me/.bashrc", "dots/bashrc");
    assert_eq!(m.since(&before), ["/home/me/.bashrc: read when a shell starts: 1 lines; a link to dots/bashrc"]);
    let linked = m.state();
    m.put("/home/me/dots/bashrc", "b\n");
    assert_eq!(m.since(&linked).len(), 1, "what it leads to changed");
}

mod doors;
mod parts;
