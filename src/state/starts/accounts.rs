//! Who can log in or is root, and who is in a group that leads there. One record each: the file has all.

use super::{Found, MAX, by_content, exact, places::GROUPS, print};
use crate::cache;
use crate::cmds::{nowhere, told};
use crate::sys::path::Path;
use crate::sys::prelude::*;

/// Where the programs are that let nobody in.
const DIRS: [&str; 5] = ["/usr/sbin/", "/sbin/", "/usr/bin/", "/bin/", "/run/current-system/sw/bin/"];

/// Whether `shell` lets nobody in: by its whole path, as any program can have such a name elsewhere.
fn shut(shell: &str) -> bool {
    let name = DIRS.iter().find_map(|d| shell.strip_prefix(d));
    name.is_some_and(|n| ["nologin", "false", "sync", "shutdown", "halt"].contains(&n))
}

/// As the C library reads it: `00` is root too.
fn number(t: &str) -> Option<u32> {
    t.trim().parse().ok()
}

impl Found<'_> {
    pub fn accounts(&mut self) {
        let (passwd, group) = (format!("{}/etc/passwd", self.root), format!("{}/etc/group", self.root));
        let mut read = |p: &str| {
            let r = cache::try_bytes(Path::new(p), MAX);
            // Closed to this user, or larger than what is read.
            if by_content() && r.as_ref().is_err_and(|e| !nowhere(e)) {
                self.add(p, "accounts", "shut", "", "", "");
            }
            told(r)
                .map(|b| if by_content() { exact(&b) } else { String::from_utf8_lossy(&b).into_owned() })
                .unwrap_or_default()
        };
        let (users, groups) = (read(&passwd), read(&group));
        let fields = |l: &str| -> Vec<String> { l.splitn(4, ':').map(str::to_owned).collect() };
        let groups: Vec<Vec<String>> = groups.lines().map(fields).filter(|f| f.len() == 4).collect();
        // By name, whatever its number is; and by number, as the kernel knows them: a group of another name with the same one
        // is the same, and those who have it as their first are in no list of members.
        let named = |f: &[String]| GROUPS.iter().map(|g| g.0).find(|g| *g == f[0]);
        let leads: Vec<(u32, &str)> = groups.iter().filter_map(|f| Some((number(&f[2])?, named(f)?))).collect();
        for f in &groups {
            let same = || leads.iter().find(|(n, _)| number(&f[2]) == Some(*n)).map(|(_, g)| *g);
            let Some(name) = named(f).or_else(same) else { continue };
            for who in f[3].split(',').map(str::trim).filter(|m| !m.is_empty()) {
                self.add(&group, "group", name, "", "", who);
            }
        }
        for l in users.lines() {
            // What is after the numbers may be missing: an empty shell is `/bin/sh`.
            let mut f = l.splitn(7, ':');
            let mut next = || f.next().unwrap_or_default();
            let (name, password, id, first, _, home, shell) = (next(), next(), next(), next(), next(), next(), next());
            if name.is_empty() || name.starts_with('#') {
                continue;
            }
            // A number that is none here can be one for the C library, as `-0`: said as it is written.
            let (n, open) = (number(id), if password.is_empty() { "open" } else { "" });
            if n.is_none_or(|n| n == 0) || !shut(shell) {
                // The rest that says who gets in and what runs then, but for the name in full.
                let rest = print([password, first, home, shell].join(":").as_bytes());
                self.add(&passwd, "account", &n.map_or(id.into(), |n| n.to_string()), open, &rest, name);
            }
            for (_, g) in leads.iter().filter(|(g, _)| n != Some(0) && number(first) == Some(*g)) {
                self.add(&passwd, "group", g, "", "", name);
            }
        }
    }
}
