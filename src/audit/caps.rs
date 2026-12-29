//! File capabilities: the powers of root that a program has whoever starts it, one by one and not all as with setuid. They
//! are an attribute of the file (<https://man7.org/linux/man-pages/man7/capabilities.7.html>).

use crate::sys::prelude::*;
use crate::sys::{call, fs, path::Path};

const NAMES: [&str; 41] = [
    "chown",
    "dac_override",
    "dac_read_search",
    "fowner",
    "fsetid",
    "kill",
    "setgid",
    "setuid",
    "setpcap",
    "linux_immutable",
    "net_bind_service",
    "net_broadcast",
    "net_admin",
    "net_raw",
    "ipc_lock",
    "ipc_owner",
    "sys_module",
    "sys_rawio",
    "sys_chroot",
    "sys_ptrace",
    "sys_pacct",
    "sys_admin",
    "sys_boot",
    "sys_nice",
    "sys_resource",
    "sys_time",
    "sys_tty_config",
    "mknod",
    "lease",
    "audit_write",
    "audit_control",
    "setfcap",
    "mac_override",
    "mac_admin",
    "syslog",
    "wake_alarm",
    "block_suspend",
    "audit_read",
    "perfmon",
    "bpf",
    "checkpoint_restore",
];

/// The error of an attribute that means nothing in this container.
const OVERFLOW: i32 = 75;
const EVERY: u64 = (1 << NAMES.len()) - 1;

/// The powers that `file` gives to whoever starts it, and where, when that is not here.
pub fn of(file: &Path) -> Option<(String, String)> {
    // One word more than the longest form known: a longer one is an error and not half of it.
    let mut b = [0; 28];
    match call::capabilities(file, &mut b) {
        Ok(n) => read(&b[..n]),
        Err(e) if e.raw_os_error() == Some(OVERFLOW) => Some(("capabilities".into(), " in another container".into())),
        Err(_) => None,
    }
}

/// What the attribute gives, what of it may be inherited, and the user that is root where it counts, unless it has a form not known.
fn parts(b: &[u8]) -> Option<(u64, u64, u32)> {
    let w: Vec<u32> = b.as_chunks().0.iter().map(|w| u32::from_le_bytes(*w)).collect();
    let two = |low: u32, high: u32| u64::from(high) << 32 | u64::from(low);
    match (w.first()? >> 24, &w[1..]) {
        (1, &[low, may]) => Some((two(low, 0), two(may, 0), 0)),
        (2, &[low, may, high, may_high]) => Some((two(low, high), two(may, may_high), 0)),
        (3, &[low, may, high, may_high, root]) => Some((two(low, high), two(may, may_high), root)),
        _ => None,
    }
}

/// The attribute: its form, then what is given and what may be inherited, in one word each (form 1) or two, and the user that is
/// root where it counts (form 3).
pub fn read(b: &[u8]) -> Option<(String, String)> {
    if b.len() < 4 {
        return None;
    }
    let Some((given, _, root)) = parts(b) else {
        return Some(("capabilities of a form not known here".into(), String::new()));
    };
    // What may be inherited is for who has it already.
    let whose = if root == 0 { String::new() } else { format!(" in containers of user {root}") };
    (given != 0).then(|| (all(given), whose))
}

fn all(set: u64) -> String {
    if set & EVERY == EVERY { "every capability".into() } else { names(set) }
}

/// The powers that a text of `cap_to_text` gives, as rpm records them: `cap_net_raw=ep`, or `= cap_net_raw+ep` before libcap 2.27.
/// `None` when it has a word that is not known here.
pub fn written(t: &str) -> Option<u64> {
    let mut given = 0;
    for clause in t.split_whitespace() {
        let (names, mut rest) = clause.split_at(clause.find(['=', '+', '-'])?);
        let mut which = 0;
        for n in names.split(',').filter(|n| !n.is_empty()) {
            // One newer than libcap knows is a number.
            let n = n.strip_prefix("cap_").unwrap_or(n);
            which |= 1 << NAMES.iter().position(|k| *k == n).or_else(|| n.parse().ok().filter(|n| *n < 64))?;
        }
        // Without names, all of them.
        if which == 0 {
            which = EVERY;
        }
        while let Some(how) = rest.chars().next() {
            let end = rest[1..].find(['=', '+', '-']).map_or(rest.len(), |i| i + 1);
            let given_too = rest[1..end].contains('p');
            match how {
                '=' if !given_too => given &= !which,
                '-' if given_too => given &= !which,
                _ if given_too => given |= which,
                _ => {}
            }
            rest = &rest[end..];
        }
    }
    Some(given)
}

/// The powers in the attribute of `file` that its package did not record. Not those that lack: many images are packed without
/// any, and nobody took them away.
pub fn added(file: &Path, was: u64) -> Option<String> {
    let mut b = [0; 28];
    let n = call::capabilities(file, &mut b).ok()?;
    more(&b[..n], was)
}

pub fn more(b: &[u8], was: u64) -> Option<String> {
    // One that records them all may know of fewer than this kernel.
    let more = parts(b)?.0 & !was;
    (more != 0 && was & EVERY != EVERY).then(|| format!("has {}, which its package did not record", all(more)))
}

fn names(set: u64) -> String {
    let name = |i: usize| NAMES.get(i).map_or_else(|| format!("cap_{i}"), |n| format!("cap_{n}"));
    (0..64).filter(|i| set >> i & 1 != 0).map(name).collect::<Vec<_>>().join(",")
}

/// The powers without which the kernel does not start `file` here, though this user may run it: a container keeps some for
/// itself, and a program that is marked to have one from its start is then refused, whoever starts it.
pub fn withheld(file: &Path) -> Option<String> {
    let mut b = [0; 28];
    let n = call::capabilities(file, &mut b).ok()?;
    // First, as next to no program has the attribute.
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let set = |name: &str| {
        let line = status.lines().find_map(|l| l.strip_prefix(name))?;
        u64::from_str_radix(line.trim(), 16).ok()
    };
    let without = names(lacking(&b[..n], set("CapBnd:")?, set("CapInh:")?)?);
    (!call::mounted(file, call::NOSUID)).then_some(without)
}

/// What the attribute gives and a process does not get, of what it may have at most and what it hands on: as `get_file_caps` in
/// the kernel's `security/commoncap.c` counts it. `None` when nothing lacks, when the program is not marked to have it from the start
/// (it then has to do with less), or when it counts in other containers only.
pub fn lacking(b: &[u8], most: u64, handed: u64) -> Option<u64> {
    let (given, inherited, _) = parts(b).filter(|p| p.2 == 0)?;
    let lacks = given & !(given & most | inherited & handed);
    (b[0] & 1 != 0 && lacks != 0).then_some(lacks)
}
