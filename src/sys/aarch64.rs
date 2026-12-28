//! What is of `aarch64` alone: how the kernel is called and by what numbers, and the instructions that go over long memory.
//! `x86_64.rs` has the same names.
#![allow(unsafe_code)]

use core::arch::{aarch64::uint8x16_t, asm};

pub const NAME: &str = "aarch64";

/// `R_AARCH64_RELATIVE`: an address in the binary, to which that of its start is to be added.
pub const RELATIVE: usize = 1027;

/// Flags of `open` that each processor has at a place of its own.
pub const DIRECTORY: i32 = 0o40000;
pub const NOFOLLOW: i32 = 0o100000;

/// The numbers of the calls.
pub mod nr {
    pub const GETXATTR: usize = 8;
    pub const GETCWD: usize = 17;
    pub const FLOCK: usize = 32;
    pub const MKDIRAT: usize = 34;
    pub const UNLINKAT: usize = 35;
    pub const RENAMEAT: usize = 38;
    pub const STATFS: usize = 43;
    pub const FACCESSAT: usize = 48;
    pub const OPENAT: usize = 56;
    pub const CLOSE: usize = 57;
    pub const PIPE2: usize = 59;
    pub const GETDENTS64: usize = 61;
    pub const READ: usize = 63;
    pub const WRITE: usize = 64;
    pub const PREAD64: usize = 67;
    pub const READLINKAT: usize = 78;
    pub const FSTATAT: usize = 79;
    pub const FSTAT: usize = 80;
    pub const EXIT_GROUP: usize = 94;
    pub const NANOSLEEP: usize = 101;
    pub const CLOCK_GETTIME: usize = 113;
    pub const SCHED_GETAFFINITY: usize = 123;
    pub const RT_SIGACTION: usize = 134;
    pub const GETRLIMIT: usize = 163;
    pub const SETRLIMIT: usize = 164;
    pub const PRCTL: usize = 167;
    pub const GETPID: usize = 172;
    pub const GETPPID: usize = 173;
    pub const GETEUID: usize = 175;
    pub const MUNMAP: usize = 215;
    pub const MREMAP: usize = 216;
    /// `clone`, which is `fork` with what `split::start` gives it: there is no other here.
    pub const FORK: usize = 220;
    pub const MMAP: usize = 222;
    pub const MPROTECT: usize = 226;
    pub const WAIT4: usize = 260;
    pub const STATX: usize = 291;
    pub const OPENAT2: usize = 437;
}

/// Call `n`, and the kernel's answer as it gives it.
///
/// # Safety
/// As in `call::syscall`.
#[inline]
pub unsafe fn syscall(n: usize, a: [usize; 6]) -> isize {
    let r: isize;
    // SAFETY: the kernel's calling convention; it keeps every register but the one it answers in. What the call itself does
    // is the caller's promise.
    unsafe {
        asm!("svc 0", in("x8") n, inlateout("x0") a[0] => r, in("x1") a[1], in("x2") a[2], in("x3") a[3],
            in("x4") a[4], in("x5") a[5], options(nostack));
    }
    r
}

/// Mode, user and group of a file, out of the words of `struct stat`.
pub fn owner(s: &[u64; 18]) -> (u32, u32, u32) {
    (s[2] as u32, s[3] as u32, (s[3] >> 32) as u32)
}

/// What one load takes.
pub type Sixteen = uint8x16_t;

/// Copies more than 64 bytes, 64 at a time, from the first to the last. In assembler, as the compiler would see a copy in a loop.
///
/// # Safety
/// As in `bytes::copy`; `d` must not be inside of the `n` bytes at `s`.
#[inline]
pub unsafe fn copy_up(d: *mut u8, s: *const u8, n: usize) {
    // SAFETY: the caller's promise. The last 64 bytes are read first, for the loop may write over them, and written last: it ends
    // when no more than those are left. Each turn reads its 64 before it writes them, no further up than it has read.
    unsafe {
        let last = s.add(n - 64).cast::<[Sixteen; 4]>().read_unaligned();
        asm!("2:", "ldp {a:q}, {b:q}, [{s}]", "ldp {c:q}, {e:q}, [{s}, 32]", "add {s}, {s}, 64",
            "stp {a:q}, {b:q}, [{d}]", "stp {c:q}, {e:q}, [{d}, 32]", "add {d}, {d}, 64",
            "subs {n}, {n}, 64", "b.hi 2b",
            a = out(vreg) _, b = out(vreg) _, c = out(vreg) _, e = out(vreg) _,
            s = inout(reg) s => _, d = inout(reg) d => _, n = inout(reg) n - 64 => _, options(nostack));
        d.add(n - 64).cast::<[Sixteen; 4]>().write_unaligned(last);
    }
}

/// The same from the last to the first.
///
/// # Safety
/// As in `bytes::copy`; `d` must be over `s`.
#[inline]
pub unsafe fn copy_down(d: *mut u8, s: *const u8, n: usize) {
    // SAFETY: as in `copy_up`, with the first 64 bytes in place of the last.
    unsafe {
        let first = s.cast::<[Sixteen; 4]>().read_unaligned();
        asm!("2:", "ldp {a:q}, {b:q}, [{s}, -32]", "ldp {c:q}, {e:q}, [{s}, -64]!",
            "stp {a:q}, {b:q}, [{d}, -32]", "stp {c:q}, {e:q}, [{d}, -64]!",
            "subs {n}, {n}, 64", "b.hi 2b",
            a = out(vreg) _, b = out(vreg) _, c = out(vreg) _, e = out(vreg) _,
            s = inout(reg) s.add(n) => _, d = inout(reg) d.add(n) => _, n = inout(reg) n - 64 => _, options(nostack));
        d.cast::<[Sixteen; 4]>().write_unaligned(first);
    }
}

/// Fills more than 32 bytes with `c`.
///
/// # Safety
/// As in `bytes::fill`.
#[inline]
pub unsafe fn fill(d: *mut u8, c: u8, n: usize) {
    // SAFETY: the caller's promise: 32 at a time for as long as more are left, and then the last 32.
    unsafe {
        asm!("dup {v}.16b, {c:w}", "2:", "stp {v:q}, {v:q}, [{d}], 32", "subs {n}, {n}, 32", "b.hi 2b",
            "stp {v:q}, {v:q}, [{end}, -32]", v = out(vreg) _, c = in(reg) c, d = inout(reg) d => _,
            n = inout(reg) n - 32 => _, end = in(reg) d.add(n), options(nostack));
    }
}

/// The first of sixteen bytes that is another in `b` than in `a`.
///
/// # Safety
/// Sixteen bytes must be readable at both.
#[inline]
pub unsafe fn differ(a: *const u8, b: *const u8) -> Option<usize> {
    // SAFETY: the caller's promise.
    let differ = unsafe { a.cast::<u128>().read_unaligned() ^ b.cast::<u128>().read_unaligned() };
    (differ != 0).then(|| differ.trailing_zeros() as usize / 8)
}

/// How many bytes there are at `p` before a NUL.
///
/// # Safety
/// One must be there, and all before it readable.
pub unsafe fn length(p: *const u8) -> usize {
    let end: *const u8;
    // SAFETY: reads up to the NUL that the caller answers for.
    unsafe {
        asm!("2:", "ldrb {c:w}, [{p}], 1", "cbnz {c:w}, 2b", c = out(reg) _, p = inout(reg) p => end,
            options(nostack, readonly, preserves_flags));
    }
    end as usize - p as usize - 1
}
