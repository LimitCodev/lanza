//! `sys` where it is std itself, and the few questions to the kernel that std does not ask.

pub use std::{
    borrow, cmp, collections, env, error, ffi, fmt, fs, io, mem, os, path, prelude::v1 as prelude, process, slice,
    sync, thread, time,
};

pub mod call {
    use rustix::fs::{Access, FlockOperation as Op, OFlags, StatVfsMountFlags, access, flock, statvfs};
    use std::{ffi::OsStr, fs::File, io, os::unix::ffi::OsStrExt as _, path::Path};

    pub const NONBLOCK: i32 = OFlags::NONBLOCK.bits() as i32;
    pub const NOFOLLOW: i32 = OFlags::NOFOLLOW.bits() as i32;

    /// The path that these bytes are.
    pub fn as_path(b: &[u8]) -> &Path {
        Path::new(OsStr::from_bytes(b))
    }

    pub fn as_bytes(p: &Path) -> &[u8] {
        p.as_os_str().as_bytes()
    }

    /// Whether this user, by its real id as `access` asks, may run `p`.
    pub fn may_run(p: &Path) -> io::Result<()> {
        Ok(access(p, Access::EXEC_OK)?)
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
