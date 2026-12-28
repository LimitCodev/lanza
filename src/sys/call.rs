//! The system calls, one safe function each. The kernel checks what it is given; what is left to get right here is the
//! length of each buffer, taken from the slice itself, and that every text ends in a NUL. Not through rustix: built in one
//! go with the launcher it comes with `std` in it, and cargo has no way to ask for both.
#![allow(unsafe_code)]

use super::{
    fs::{AsRawFd as _, File},
    io::Error,
    path::Path,
    root,
    stat::{Stat, from_stat, from_statx},
};
use alloc::vec::Vec;
use core::{arch::asm, time::Duration};

pub(super) type Res<T> = Result<T, Error>;

/// Flags for `OpenOptions::custom_flags`: a FIFO does not hold up who opens it, and a link is not followed.
pub const NONBLOCK: i32 = 0o4000;
pub const NOFOLLOW: i32 = 0o400000;

/// The path that these bytes are.
pub fn as_path(b: &[u8]) -> &Path {
    Path::new(super::ffi::OsStr::from_bytes(b))
}

pub fn as_bytes(p: &Path) -> &[u8] {
    p.as_bytes()
}

/// The numbers of the calls.
pub(super) mod nr {
    pub const READ: usize = 0;
    pub const WRITE: usize = 1;
    pub const CLOSE: usize = 3;
    pub const FSTAT: usize = 5;
    pub const MMAP: usize = 9;
    pub const MPROTECT: usize = 10;
    pub const MUNMAP: usize = 11;
    pub const RT_SIGACTION: usize = 13;
    pub const PREAD64: usize = 17;
    pub const MREMAP: usize = 25;
    pub const NANOSLEEP: usize = 35;
    pub const GETPID: usize = 39;
    pub const FORK: usize = 57;
    pub const WAIT4: usize = 61;
    pub const FLOCK: usize = 73;
    pub const GETCWD: usize = 79;
    pub const GETRLIMIT: usize = 97;
    pub const GETEUID: usize = 107;
    pub const GETPPID: usize = 110;
    pub const STATFS: usize = 137;
    pub const PRCTL: usize = 157;
    pub const SETRLIMIT: usize = 160;
    pub const GETXATTR: usize = 191;
    pub const SCHED_GETAFFINITY: usize = 204;
    pub const GETDENTS64: usize = 217;
    pub const CLOCK_GETTIME: usize = 228;
    pub const EXIT_GROUP: usize = 231;
    pub const OPENAT: usize = 257;
    pub const MKDIRAT: usize = 258;
    pub const FSTATAT: usize = 262;
    pub const UNLINKAT: usize = 263;
    pub const RENAMEAT: usize = 264;
    pub const READLINKAT: usize = 267;
    pub const FACCESSAT: usize = 269;
    pub const PIPE2: usize = 293;
    pub const STATX: usize = 332;
    pub const OPENAT2: usize = 437;
}
/// Paths that are not absolute start at the current directory.
const CWD: usize = -100i32 as usize;

/// # Safety
/// The arguments must be what call `n` expects: addresses it reads or writes must be this process's to read or write.
pub(super) unsafe fn syscall(n: usize, a: [usize; 6]) -> Res<usize> {
    let r: isize;
    // SAFETY: the kernel's calling convention; it keeps every register but those named here. What the call itself does is
    // the caller's promise.
    unsafe {
        asm!("syscall", inlateout("rax") n as isize => r, in("rdi") a[0], in("rsi") a[1], in("rdx") a[2],
            in("r10") a[3], in("r8") a[4], in("r9") a[5], lateout("rcx") _, lateout("r11") _, options(nostack));
    }
    if (-4095..0).contains(&r) { Err(Error::Os(-r as i32)) } else { Ok(r as usize) }
}

/// `f` again for as long as a signal cuts it short, as std does.
pub(super) fn again<T>(mut f: impl FnMut() -> Res<T>) -> Res<T> {
    loop {
        match f() {
            Err(e) if e == Error::Os(INTR) => {}
            r => return r,
        }
    }
}

/// Runs `f` with the address of `p` as the kernel takes texts, ended by a NUL. A path with one inside names no file.
pub(super) fn path<T>(p: &Path, f: impl Fn(usize) -> Res<T>) -> Res<T> {
    let b = p.as_bytes();
    if b.contains(&0) {
        return Err(super::io::ErrorKind::InvalidInput.into());
    }
    // Nearly every path is short: without memory of its own.
    let mut short = [0; 256];
    if let Some(s) = short.get_mut(..=b.len()) {
        s[..b.len()].copy_from_slice(b);
        return f(s.as_ptr() as usize);
    }
    let mut long = Vec::with_capacity(b.len() + 1);
    long.extend_from_slice(b);
    long.push(0);
    f(long.as_ptr() as usize)
}

const INTR: i32 = 4;

pub fn open(p: &Path, flags: i32, mode: u32) -> Res<i32> {
    // SAFETY: a text ended by a NUL, alive for the call.
    path(p, |p| again(|| unsafe { syscall(nr::OPENAT, [CWD, p, flags as usize, mode as usize, 0, 0]) }))
        .map(|fd| fd as i32)
}

pub fn close(fd: i32) {
    // SAFETY: no memory. Its only owner calls this, when dropped. It can only fail with the file closed all the same.
    let _ = unsafe { syscall(nr::CLOSE, [fd as usize, 0, 0, 0, 0, 0]) };
}

pub fn read(fd: i32, b: &mut [u8]) -> Res<usize> {
    // SAFETY: the kernel writes at most `b.len()` bytes at `b`.
    again(|| unsafe { syscall(nr::READ, [fd as usize, b.as_mut_ptr() as usize, b.len(), 0, 0, 0]) })
}

pub fn pread(fd: i32, b: &mut [u8], at: u64) -> Res<usize> {
    // SAFETY: as in `read`.
    again(|| unsafe { syscall(nr::PREAD64, [fd as usize, b.as_mut_ptr() as usize, b.len(), at as usize, 0, 0]) })
}

pub fn write(fd: i32, b: &[u8]) -> Res<usize> {
    // SAFETY: the kernel reads at most `b.len()` bytes at `b`.
    again(|| unsafe { syscall(nr::WRITE, [fd as usize, b.as_ptr() as usize, b.len(), 0, 0, 0]) })
}

/// Entries of the directory `fd` as the kernel packs them; 0 at the end.
pub fn getdents(fd: i32, b: &mut [u8]) -> Res<usize> {
    // SAFETY: as in `read`.
    unsafe { syscall(nr::GETDENTS64, [fd as usize, b.as_mut_ptr() as usize, b.len(), 0, 0, 0]) }
}

/// `statx`, as std asks it: the older call does not mount a directory that is mounted when used, and tells of the empty place
/// under it, whose stamp would vouch for a list that changed. The older one where a sandbox does not know the newer.
pub fn stat(p: &Path, follow: bool) -> Res<Stat> {
    const NOFOLLOW: usize = 0x100;
    const BASIC: usize = 0x7ff;
    let flags = if follow { 0 } else { NOFOLLOW };
    let mut st = [0u64; 32];
    let to = (&raw mut st) as usize;
    // SAFETY: a text ended by a NUL; the kernel writes its `struct statx`, 256 bytes, over `st`.
    match path(p, |p| unsafe { syscall(nr::STATX, [CWD, p, flags, BASIC, to, 0]) }) {
        Err(Error::Os(1 | 38)) => stat_before_statx(p, flags),
        r => r.map(|_| from_statx(&st)),
    }
}

pub(super) fn stat_before_statx(p: &Path, flags: usize) -> Res<Stat> {
    let mut st = [0u64; 18];
    let to = (&raw mut st) as usize;
    // SAFETY: a text ended by a NUL; the kernel writes its `struct stat`, 144 bytes, over `st`.
    path(p, |p| unsafe { syscall(nr::FSTATAT, [CWD, p, to, flags, 0, 0]) })?;
    Ok(from_stat(&st))
}

pub fn fstat(fd: i32) -> Res<Stat> {
    let mut st = [0u64; 18];
    // SAFETY: as in `stat_before_statx`.
    unsafe { syscall(nr::FSTAT, [fd as usize, (&raw mut st) as usize, 0, 0, 0, 0]) }?;
    Ok(from_stat(&st))
}

/// Whether this user, by its real id as `access` asks, may run `p`.
pub fn may_run(p: &Path) -> Res<()> {
    if let Some(r) = root::inside() {
        return root::may_run(r, p);
    }
    // SAFETY: a text ended by a NUL.
    path(p, |p| unsafe { syscall(nr::FACCESSAT, [CWD, p, 1, 0, 0, 0]) }).map(drop)
}

pub use super::stat::capabilities;

/// What a mount can refuse: to run a file as its owner, and to run it at all.
pub const NOSUID: u64 = 2;
pub const NOEXEC: u64 = 8;

/// Whether `p` is on a mount with `flag`: that of the system in use, for how another one is mounted here says nothing of it.
pub fn mounted(p: &Path, flag: u64) -> bool {
    root::inside().is_none() && statfs(p).is_ok_and(|s| s[10] & flag != 0)
}

/// Whether the kernel makes up what is at `p`: processes, or devices.
pub fn made_up(p: &Path) -> bool {
    const PROC: u64 = 0x9fa0;
    const SYSFS: u64 = 0x6265_6572;
    let of = |p: &Path| statfs(p).is_ok_and(|s| [PROC, SYSFS].contains(&s[0]));
    match root::inside() {
        Some(r) => root::place(r, p, false).is_ok_and(|f| root::outside(|| of(Path::new(&root::own(f.0))))),
        None => of(p),
    }
}

/// The kernel's `struct statfs` of what `p` is on.
fn statfs(p: &Path) -> Res<[u64; 15]> {
    let mut st = [0u64; 15];
    let to = (&raw mut st) as usize;
    // SAFETY: a text ended by a NUL; the kernel writes 120 bytes over `st`.
    path(p, |p| unsafe { syscall(nr::STATFS, [p, to, 0, 0, 0, 0]) }).map(|_| st)
}

/// Where the link `p` leads, read into `b`: how many bytes.
pub fn readlink(p: &Path, b: &mut [u8]) -> Res<usize> {
    let (at, len) = (b.as_mut_ptr() as usize, b.len());
    // SAFETY: a text ended by a NUL; the kernel writes at most `len` bytes at `b`.
    path(p, |p| unsafe { syscall(nr::READLINKAT, [CWD, p, at, len, 0, 0]) })
}

/// The same of the link open at `fd`, by its place only. Of what is no link the kernel says here that it does not exist (2), and
/// with a path that it is none (22): told as with a path.
pub fn readlink_at(fd: i32, b: &mut [u8]) -> Res<usize> {
    let (none, at, len) = (c"".as_ptr() as usize, b.as_mut_ptr() as usize, b.len());
    // SAFETY: as in `readlink`.
    let r = unsafe { syscall(nr::READLINKAT, [fd as usize, none, at, len, 0, 0]) };
    r.map_err(|e| if e == Error::Os(2) { Error::Os(22) } else { e })
}

pub fn mkdir(p: &Path, mode: u32) -> Res<()> {
    // SAFETY: a text ended by a NUL.
    path(p, |p| unsafe { syscall(nr::MKDIRAT, [CWD, p, mode as usize, 0, 0, 0]) }).map(drop)
}

pub fn unlink(p: &Path) -> Res<()> {
    // SAFETY: a text ended by a NUL.
    path(p, |p| unsafe { syscall(nr::UNLINKAT, [CWD, p, 0, 0, 0, 0]) }).map(drop)
}

pub fn rename(from: &Path, to: &Path) -> Res<()> {
    // SAFETY: two texts ended by a NUL.
    path(from, |a| path(to, |b| unsafe { syscall(nr::RENAMEAT, [CWD, a, CWD, b, 0, 0]) })).map(drop)
}

/// Asks for a lock on the open file, without waiting: for this process alone, or shared.
pub fn lock(f: &File, alone: bool) -> Res<()> {
    const NOW: usize = 4;
    // SAFETY: no memory.
    again(|| unsafe { syscall(nr::FLOCK, [f.as_raw_fd() as usize, NOW | if alone { 2 } else { 1 }, 0, 0, 0, 0]) })
        .map(drop)
}

/// The current directory, read into `b`: how many bytes, the NUL included.
pub fn getcwd(b: &mut [u8]) -> Res<usize> {
    // SAFETY: the kernel writes at most `b.len()` bytes at `b`.
    unsafe { syscall(nr::GETCWD, [b.as_mut_ptr() as usize, b.len(), 0, 0, 0, 0]) }
}

pub fn geteuid() -> u32 {
    // SAFETY: no arguments; it cannot fail.
    unsafe { syscall(nr::GETEUID, [0; 6]) }.map_or(u32::MAX, |n| n as u32)
}

pub fn getpid() -> u32 {
    // SAFETY: no arguments; it cannot fail.
    unsafe { syscall(nr::GETPID, [0; 6]) }.map_or(0, |n| n as u32)
}

/// Clock 0 tells the time of day, 1 only goes forward.
pub fn clock(which: usize) -> Duration {
    let mut t = [0u64; 2];
    // SAFETY: the kernel writes two words over the two of `t`.
    let _ = unsafe { syscall(nr::CLOCK_GETTIME, [which, (&raw mut t) as usize, 0, 0, 0, 0]) };
    Duration::new(t[0], t[1] as u32)
}

pub fn sleep(d: Duration) {
    let mut t = [d.as_secs(), u64::from(d.subsec_nanos())];
    let at = (&raw mut t) as usize;
    // SAFETY: the kernel reads two words and, when a signal cuts it short, writes there what was left.
    let _ = again(|| unsafe { syscall(nr::NANOSLEEP, [at, at, 0, 0, 0, 0]) });
}

pub fn exit(code: i32) -> ! {
    loop {
        // SAFETY: no memory; it does not come back.
        let _ = unsafe { syscall(nr::EXIT_GROUP, [code as usize, 0, 0, 0, 0, 0]) };
    }
}
