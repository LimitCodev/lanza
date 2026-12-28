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

/// The attribute: its form, then what is given and what may be inherited, in one word each (form 1) or two, and the user that is
/// root where it counts (form 3).
pub fn read(b: &[u8]) -> Option<(String, String)> {
    let w: Vec<u32> = b.as_chunks().0.iter().map(|w| u32::from_le_bytes(*w)).collect();
    let (given, root) = match (w.first()? >> 24, &w[1..]) {
        (1, &[low, _]) => (u64::from(low), 0),
        (2, &[low, _, high, _]) => (u64::from(high) << 32 | u64::from(low), 0),
        (3, &[low, _, high, _, root]) => (u64::from(high) << 32 | u64::from(low), root),
        _ => return Some(("capabilities of a form not known here".into(), String::new())),
    };
    // What may be inherited is for who has it already.
    let whose = if root == 0 { String::new() } else { format!(" in containers of user {root}") };
    let every = (1 << NAMES.len()) - 1;
    let powers = if given & every == every { "every capability".into() } else { names(given) };
    (given != 0).then_some((powers, whose))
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
    let w: Vec<u32> = b.as_chunks().0.iter().map(|w| u32::from_le_bytes(*w)).collect();
    let (given, inherited) = match (w.first()? >> 24, &w[1..]) {
        (1, &[low, may]) => (u64::from(low), u64::from(may)),
        (2, &[low, may, high, may_high]) | (3, &[low, may, high, may_high, 0]) => {
            (u64::from(high) << 32 | u64::from(low), u64::from(may_high) << 32 | u64::from(may))
        }
        _ => return None,
    };
    let lacks = given & !(given & most | inherited & handed);
    (w[0] & 1 != 0 && lacks != 0).then_some(lacks)
}
