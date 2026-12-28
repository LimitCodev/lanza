//! Where the kernel jumps to, and what a C library would have done by then: the binary's own addresses put right, as it is
//! loaded at a random one, and made read-only; and the few symbols the compiler expects to find.
// The linker puts headers, tables and addresses at multiples of 8.
#![allow(unsafe_code, clippy::cast_ptr_alignment)]

use super::{
    bytes, call, env,
    heap::{self, Heap},
};
use core::{arch::global_asm, ffi::c_void, fmt::Write as _, panic::PanicInfo};

// Two arguments: the stack as the kernel leaves it, and where the binary starts in memory, a symbol of the linker's that
// Rust would look for through an address not yet put right. Nothing to return to: a zero ends the chain of frames.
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

#[global_allocator]
static HEAP: Heap = Heap::new();

/// The kinds of program header read here.
const DYNAMIC: u32 = 2;
const RELRO: u32 = 0x6474_e552;

extern "C" fn start(stack: *mut usize, base: *mut u8) -> ! {
    // SAFETY: called once, by `_start`, with the stack untouched and before anything else runs.
    unsafe {
        relocate(base);
        env::init(stack);
    }
    crate::main()
}

/// Adds the address the binary was loaded at to every address in its data, as the linker left them written down
/// (`R_X86_64_RELATIVE`, the only kind in a binary without libraries), and then makes that data read-only.
///
/// # Safety
/// Once, with the start of the binary, before anything reads such an address: this function reads none.
unsafe fn relocate(base: *mut u8) {
    const RELA: usize = 7;
    const RELA_SIZE: usize = 8;
    const RELATIVE: usize = 8;
    // SAFETY: the binary's own headers, in memory and as the linker made them.
    unsafe {
        let headers = base.add(base.add(32).cast::<usize>().read());
        let count = usize::from(base.add(56).cast::<u16>().read());
        // Each is 56 bytes: kind, flags, place in the file, address, address again, size there, size in memory.
        let find = |kind| {
            let h = (0..count).map(|i| headers.add(i * 56)).find(|h| h.cast::<u32>().read() == kind)?;
            Some((base.add(h.add(16).cast::<usize>().read()), h.add(40).cast::<usize>().read()))
        };
        let Some((dynamic, _)) = find(DYNAMIC) else { return };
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
        if let Some((at, len)) = find(RELRO) {
            // Whole pages: the linker ends it at the end of one.
            let from = at as usize & !4095;
            heap::read_only(from, (at as usize + len).next_multiple_of(4096) - from);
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

/// What std's ready-made parts call to unwind after a panic. Here one ends the process instead, so neither ever runs.
#[unsafe(no_mangle)]
extern "C" fn rust_eh_personality() {}

#[unsafe(no_mangle)]
extern "C" fn _Unwind_Resume() -> ! {
    call::exit(134)
}
