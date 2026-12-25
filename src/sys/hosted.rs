//! `sys` where it is std itself, and the four questions to the kernel that std does not ask.

pub use std::{
    borrow, cmp, collections, env, error, ffi, fmt, fs, io, mem, os, path, prelude::v1 as prelude, process, slice,
    sync, thread, time,
};

pub mod call {
    use rustix::fs::{Access, FlockOperation as Op, OFlags, StatVfsMountFlags, access, flock, statvfs};
    use std::{fs::File, io, path::Path};

    pub const NONBLOCK: i32 = OFlags::NONBLOCK.bits() as i32;
    pub const NOFOLLOW: i32 = OFlags::NOFOLLOW.bits() as i32;

    /// Whether this user, by its real id as `access` asks, may run `p`.
    pub fn may_run(p: &Path) -> bool {
        access(p, Access::EXEC_OK).is_ok()
    }

    /// Whether `p` is on a mount that runs nothing.
    pub fn mounted_noexec(p: &Path) -> bool {
        statvfs(p).is_ok_and(|v| v.f_flag.contains(StatVfsMountFlags::NOEXEC))
    }

    /// Asks for a lock on the open file, without waiting: for this process alone, or shared.
    pub fn lock(f: &File, alone: bool) -> io::Result<()> {
        let how = if alone { Op::NonBlockingLockExclusive } else { Op::NonBlockingLockShared };
        Ok(flock(f, how)?)
    }

    pub fn geteuid() -> u32 {
        rustix::process::geteuid().as_raw()
    }
}
