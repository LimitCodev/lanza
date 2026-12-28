//! Where the kernel jumps to, and what a C library would have done by then: the binary's own addresses put right, as it is
//! loaded at a random one, and made read-only; and the few symbols the compiler expects to find.
// The linker puts headers, tables and addresses at multiples of 8.
#![allow(unsafe_code, clippy::cast_ptr_alignment)]

use super::{
    arch::RELATIVE,
    bytes, call, env,
    heap::{self, Heap},
};
use core::{arch::global_asm, ffi::c_void, fmt::Write as _, panic::PanicInfo};

// Two arguments: the stack as the kernel leaves it, and where the binary starts in memory, a symbol of the linker's that
// Rust would look for through an address not yet put right. Nothing to return to: a zero ends the chain of frames.
#[cfg(target_arch = "x86_64")]
global_asm!(
    ".globl _start",
    ".type _start, @function",
    "_start:",
    "xor ebp, ebp",
    "mov rdi, rsp",
    ".hidden __ehdr_start",
    "lea rsi, [rip + __ehdr_start]",
    "and rsp, -16",
    "call {start}",
    "ud2",
    start = sym start,
);
#[cfg(target_arch = "aarch64")]
global_asm!(
    ".globl _start",
    ".type _start, %function",
    "_start:",
    "mov x29, xzr",
    "mov x30, xzr",
    "mov x0, sp",
    ".hidden __ehdr_start",
    "adrp x1, __ehdr_start",
    "add x1, x1, :lo12:__ehdr_start",
    "bl {start}",
    "brk 1",
    start = sym start,
);

#[global_allocator]
static HEAP: Heap = Heap::new();

/// The kinds of program header read here.
const DYNAMIC: u32 = 2;
const RELRO: u32 = 0x6474_e552;
/// What `env::told` has the size of a page under.
const PAGE: usize = 6;

extern "C" fn start(stack: *mut usize, base: *mut u8) -> ! {
    // SAFETY: called once, by `_start`, with the stack untouched and before anything else runs.
    unsafe {
        relocate(base);
        env::init(stack);
        // Always 4 KB on `x86_64`; on `aarch64` some kernels have pages of 16 or 64.
        protect(base, if cfg!(target_arch = "x86_64") { 4096 } else { env::told(PAGE).unwrap_or(4096) });
    }
    crate::main()
}

/// Where in memory the first program header of a `kind` puts what it is about, and how long that is.
///
/// # Safety
/// `base` must be the start of the binary.
unsafe fn find(base: *mut u8, kind: u32) -> Option<(*mut u8, usize)> {
    // SAFETY: the binary's own headers, in memory and as the linker made them.
    unsafe {
        let headers = base.add(base.add(32).cast::<usize>().read());
        let count = usize::from(base.add(56).cast::<u16>().read());
        // Each is 56 bytes: kind, flags, place in the file, address, address again, size there, size in memory.
        let h = (0..count).map(|i| headers.add(i * 56)).find(|h| h.cast::<u32>().read() == kind)?;
        Some((base.add(h.add(16).cast::<usize>().read()), h.add(40).cast::<usize>().read()))
    }
}

/// Makes what `relocate` has put right read-only: the whole pages of it, as the C library does. The linker ends it at the end of one.
///
/// # Safety
/// After `relocate`, with the start of the binary.
unsafe fn protect(base: *mut u8, page: usize) {
    // SAFETY: nothing writes there any more, as the linker put there only what has to be put right.
    unsafe {
        if let Some((at, len)) = find(base, RELRO) {
            let (from, to) = (at as usize & !(page - 1), (at as usize + len) & !(page - 1));
            heap::read_only(from, to.saturating_sub(from));
        }
    }
}

/// Adds the address the binary was loaded at to every address in its data, as the linker left them written down
/// (`RELATIVE`, the only kind in a binary without libraries).
///
/// # Safety
/// Once, with the start of the binary, before anything reads such an address: this function reads none.
unsafe fn relocate(base: *mut u8) {
    const RELA: usize = 7;
    const RELA_SIZE: usize = 8;
    // SAFETY: the binary's own tables, in memory and as the linker made them.
    unsafe {
        let Some((dynamic, _)) = find(base, DYNAMIC) else { return };
        let (mut entry, mut table, mut size) = (dynamic.cast::<[usize; 2]>(), 0, 0);
        loop {
            match entry.read() {
                [0, _] => break,
                [RELA, at] => table = at,
                [RELA_SIZE, n] => size = n,
                _ => {}
            }
            entry = entry.add(1);
        }
        for i in 0..size / 24 {
            let [at, kind, value] = base.add(table).cast::<[usize; 3]>().add(i).read();
            if kind != RELATIVE {
                call::exit(127);
            }
            base.add(at).cast::<usize>().write(base as usize + value);
        }
    }
}

/// Stderr, a piece at a time and without the heap: the panic may be that there is no memory.
struct Unkept;

impl core::fmt::Write for Unkept {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        call::write(2, s.as_bytes()).map(drop).map_err(|_| core::fmt::Error)
    }
}

/// A bug: said on stderr, with the status a C program that aborts ends with.
#[panic_handler]
fn panic(i: &PanicInfo) -> ! {
    let _ = writeln!(Unkept, "lsinstalled: {i}");
    call::exit(134)
}

// SAFETY, for all seven: the names and arguments C gives them, defined once as there is no C library here. What each does
// with its pointers is the promise of whoever calls it.
#[unsafe(no_mangle)]
unsafe extern "C" fn memcpy(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void {
    // SAFETY: the caller's promise.
    unsafe { bytes::copy(d.cast(), s.cast(), n) };
    d
}

#[unsafe(no_mangle)]
unsafe extern "C" fn memmove(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void {
    // SAFETY: the caller's promise.
    unsafe { bytes::copy(d.cast(), s.cast(), n) };
    d
}

#[unsafe(no_mangle)]
unsafe extern "C" fn memset(d: *mut c_void, c: i32, n: usize) -> *mut c_void {
    // SAFETY: the caller's promise.
    unsafe { bytes::fill(d.cast(), c as u8, n) };
    d
}

#[unsafe(no_mangle)]
unsafe extern "C" fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    // SAFETY: the caller's promise.
    unsafe { bytes::compare(a.cast(), b.cast(), n) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn bcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    // SAFETY: the caller's promise.
    unsafe { bytes::compare(a.cast(), b.cast(), n) }
}

/// The compiler's own part for atomic operations on `aarch64` has a function that asks whether the processor has better ones, for the C
/// library's start code to call. Nobody does here: it goes on with those that every one has.
#[cfg(target_arch = "aarch64")]
#[unsafe(no_mangle)]
extern "C" fn getauxval(kind: usize) -> usize {
    env::told(kind).unwrap_or(0)
}

/// What std's ready-made parts call to unwind after a panic. Here one ends the process instead, so neither ever runs.
#[unsafe(no_mangle)]
extern "C" fn rust_eh_personality() {}

#[unsafe(no_mangle)]
extern "C" fn _Unwind_Resume() -> ! {
    call::exit(134)
}
