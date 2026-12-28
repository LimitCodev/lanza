//! What is of `x86_64` alone: how the kernel is called and by what numbers, and the instructions that go over long memory.
//! `aarch64.rs` has the same names.
#![allow(unsafe_code)]

use core::arch::{
    asm,
    x86_64::{__m128i, _mm_cmpeq_epi8, _mm_loadu_si128, _mm_movemask_epi8},
};

pub const NAME: &str = "x86_64";

/// `R_X86_64_RELATIVE`: an address in the binary, to which that of its start is to be added.
pub const RELATIVE: usize = 8;

/// Flags of `open` that each processor has at a place of its own.
pub const DIRECTORY: i32 = 0o200000;
pub const NOFOLLOW: i32 = 0o400000;

/// The numbers of the calls.
pub mod nr {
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

/// Call `n`, and the kernel's answer as it gives it.
///
/// # Safety
/// As in `call::syscall`.
#[inline]
pub unsafe fn syscall(n: usize, a: [usize; 6]) -> isize {
    let r: isize;
    // SAFETY: the kernel's calling convention; it keeps every register but those named here. What the call itself does is
    // the caller's promise.
    unsafe {
        asm!("syscall", inlateout("rax") n as isize => r, in("rdi") a[0], in("rsi") a[1], in("rdx") a[2],
            in("r10") a[3], in("r8") a[4], in("r9") a[5], lateout("rcx") _, lateout("r11") _, options(nostack));
    }
    r
}

/// Mode, user and group of a file, out of the words of `struct stat`.
pub fn owner(s: &[u64; 18]) -> (u32, u32, u32) {
    (s[3] as u32, (s[3] >> 32) as u32, s[4] as u32)
}

/// What one load takes.
pub type Sixteen = __m128i;

/// Copies more than 64 bytes from the first to the last, with the processor's own string instructions, which every `x86_64`
/// has and those since 2013 run at 32 bytes a cycle.
///
/// # Safety
/// As in `bytes::copy`; `d` must not be inside of the `n` bytes at `s`.
#[inline]
pub unsafe fn copy_up(d: *mut u8, s: *const u8, n: usize) {
    // SAFETY: the caller's promise.
    unsafe {
        asm!("rep movsb", inout("rcx") n => _, inout("rdi") d => _, inout("rsi") s => _,
            options(nostack, preserves_flags));
    }
}

/// The same from the last to the first.
///
/// # Safety
/// As in `bytes::copy`; `d` must be over `s`.
#[inline]
pub unsafe fn copy_down(d: *mut u8, s: *const u8, n: usize) {
    // SAFETY: the caller's promise.
    unsafe {
        asm!("std", "rep movsb", "cld", inout("rcx") n => _, inout("rdi") d.add(n - 1) => _,
            inout("rsi") s.add(n - 1) => _, options(nostack));
    }
}

/// Fills more than 32 bytes with `c`.
///
/// # Safety
/// As in `bytes::fill`.
#[inline]
pub unsafe fn fill(d: *mut u8, c: u8, n: usize) {
    // SAFETY: the caller's promise.
    unsafe {
        asm!("rep stosb", inout("rcx") n => _, inout("rdi") d => _, in("al") c, options(nostack, preserves_flags));
    }
}

/// The first of sixteen bytes that is another in `b` than in `a`.
///
/// # Safety
/// Sixteen bytes must be readable at both.
#[inline]
pub unsafe fn differ(a: *const u8, b: *const u8) -> Option<usize> {
    // SAFETY: the caller's promise.
    let same = unsafe { _mm_movemask_epi8(_mm_cmpeq_epi8(_mm_loadu_si128(a.cast()), _mm_loadu_si128(b.cast()))) };
    let differ = same ^ 0xffff;
    (differ != 0).then(|| differ.trailing_zeros() as usize)
}

/// How many bytes there are at `p` before a NUL.
///
/// # Safety
/// One must be there, and all before it readable.
pub unsafe fn length(p: *const u8) -> usize {
    let left: usize;
    // SAFETY: reads up to the NUL that the caller answers for.
    unsafe {
        asm!("repne scasb", inout("rcx") usize::MAX => left, inout("rdi") p => _, in("al") 0u8,
            options(nostack, readonly));
    }
    usize::MAX - left - 1
}
