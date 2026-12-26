//! Who can log in or is root, and who is in a group that leads there. One record each: the file has all.

use super::{Found, MAX, places::GROUPS};
use crate::cache;
use crate::cmds::told;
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
        let read =
            |p: &str| told(cache::try_bytes(Path::new(p), MAX)).map(|b| String::from_utf8_lossy(&b).into_owned());
        let (passwd, group) = (format!("{}/etc/passwd", self.root), format!("{}/etc/group", self.root));
        let (users, groups) = (read(&passwd).unwrap_or_default(), read(&group).unwrap_or_default());
        // The number of each group that leads to root, for those who have it as their first: no list of members has them.
        let mut leads = Vec::new();
        for l in groups.lines() {
            let f: Vec<&str> = l.splitn(4, ':').collect();
            if let [name, _, id, members] = f[..]
                && GROUPS.contains(&name)
            {
                leads.extend(number(id).map(|n| (n, name)));
                for who in members.split(',').map(str::trim).filter(|m| !m.is_empty()) {
                    self.add(&group, "group", name, "", "", who);
                }
            }
        }
        for l in users.lines() {
            // What is after the numbers may be missing: an empty shell is `/bin/sh`.
            let mut f = l.splitn(7, ':');
            let mut next = || f.next().unwrap_or_default();
            let (name, password, id, first, _, _, shell) = (next(), next(), next(), next(), next(), next(), next());
            if name.is_empty() || name.starts_with('#') {
                continue;
            }
            // A number that is none here can be one for the C library, as `-0`: said as it is written.
            let (n, open) = (number(id), if password.is_empty() { "open" } else { "" });
            if n.is_none_or(|n| n == 0) || !shut(shell) {
                self.add(&passwd, "account", &n.map_or(id.into(), |n| n.to_string()), open, "", name);
            }
            for (_, g) in leads.iter().filter(|(g, _)| n != Some(0) && number(first) == Some(*g)) {
                self.add(&passwd, "group", g, "", "", name);
            }
        }
    }
}
