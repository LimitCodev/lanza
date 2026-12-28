//! File capabilities: the powers of root that a program has whoever starts it, one by one and not all as with setuid. They
//! are an attribute of the file (<https://man7.org/linux/man-pages/man7/capabilities.7.html>).

use crate::sys::prelude::*;
use crate::sys::{call, path::Path};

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
    let name = |i: usize| NAMES.get(i).map_or_else(|| format!("cap_{i}"), |n| format!("cap_{n}"));
    let all: Vec<String> = (0..64).filter(|i| given >> i & 1 != 0).map(name).collect();
    // What may be inherited is for who has it already.
    let whose = if root == 0 { String::new() } else { format!(" in containers of user {root}") };
    let every = (1 << NAMES.len()) - 1;
    let powers = if given & every == every { "every capability".into() } else { all.join(",") };
    (given != 0).then_some((powers, whose))
}
