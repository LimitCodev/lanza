//! `sys` where it is std itself, and the few questions to the kernel that std does not ask.

pub use std::{
    borrow, cmp, collections, env, error, ffi, fmt, fs, io, mem, os, path, prelude::v1 as prelude, process, slice,
    sync, time,
};

#[cfg(target_arch = "aarch64")]
pub mod processor {
    pub fn sha256() -> bool {
        std::arch::is_aarch64_feature_detected!("sha2")
    }
}

pub mod thread {
    use rustix::process::{Resource, getrlimit};
    pub use std::thread::*;
    use std::{
        fs::File,
        iter::from_fn,
        num::NonZero,
        os::fd::AsRawFd as _,
        sync::atomic::{AtomicUsize, Ordering::Relaxed},
    };

    /// As in `split.rs`, which has the reasons.
    const MOST: usize = 8;
    const SPARE: usize = 8;

    /// What `f` says of each of `0..jobs`, in order, on as many processors as this process may use, up to `MOST`.
    pub fn split(jobs: usize, f: &(dyn Fn(usize) -> Vec<u8> + Sync)) -> Vec<Vec<u8>> {
        let next = AtomicUsize::new(0);
        let claim = || Some(next.fetch_add(1, Relaxed)).filter(|i| *i < jobs);
        let work = || from_fn(claim).map(|i| (i, f(i))).collect::<Vec<_>>();
        // Threads have their open files in common: those from the first free number up to the limit.
        let used = File::open("/dev/null").map_or(usize::MAX, |f| f.as_raw_fd() as usize);
        let limit = getrlimit(Resource::Nofile).current.map_or(usize::MAX, |n| n as usize);
        let workers = available_parallelism().map_or(1, NonZero::get).min(MOST).min(limit.saturating_sub(used) / SPARE);
        let mut done = scope(|s| {
            let helpers: Vec<_> =
                (1..workers.min(jobs)).map_while(|_| Builder::new().spawn_scoped(s, work).ok()).collect();
            let mut done = work();
            // One that failed has said why, and there is no answer without its part.
            for h in helpers {
                done.extend(h.join().expect("a thread failed"));
            }
            done
        });
        done.sort_by_key(|d| d.0);
        done.into_iter().map(|d| d.1).collect()
    }
}

/// `sys/root.rs`, which is not there without the calls of its own.
pub mod root {
    pub fn enter(_: &str, _: bool) -> Result<(), String> {
        Err("--root is not in this build, which is on std".into())
    }

    pub fn dir() -> Option<&'static str> {
        None
    }

    pub fn outside<T>(f: impl FnOnce() -> T) -> T {
        f()
    }
}

pub mod call {
    use rustix::fs::{Access, FlockOperation as Op, OFlags, StatVfsMountFlags, access, flock, getxattr, statvfs};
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

    /// What a mount can refuse: to run a file as its owner, and to run it at all.
    pub const NOSUID: StatVfsMountFlags = StatVfsMountFlags::NOSUID;
    pub const NOEXEC: StatVfsMountFlags = StatVfsMountFlags::NOEXEC;

    /// The powers attached to the program `p`, read into `b`: how many bytes.
    pub fn capabilities(p: &Path, b: &mut [u8]) -> io::Result<usize> {
        Ok(getxattr(p, "security.capability", b)?)
    }

    /// Whether `p` is on a mount with `flag`.
    pub fn mounted(p: &Path, flag: StatVfsMountFlags) -> bool {
        statvfs(p).is_ok_and(|v| v.f_flag.contains(flag))
    }

    /// Asked with `--root` only.
    pub fn made_up(_: &Path) -> bool {
        false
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
