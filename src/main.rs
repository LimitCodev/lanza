//! lsinstalled: what is installed on this machine, for agents and scripts. The modules are the library's, compiled here a
//! second time without std or a C library (`sys/mod.rs`): starting those took a third of the time of a
//! lookup. Where `sys` does not reach, other machines than `x86_64` and `aarch64`, they are compiled with std (`build.rs`).
// Nothing of it is a test, and the harness needs std.
#![cfg(not(test))]
#![cfg_attr(bare, no_std)]
#![no_main]
// The launcher and the tests use the rest, through the library.
#![allow(dead_code)]

#[cfg(bare)]
extern crate alloc;

mod agents;
mod appcache;
mod audit;
mod cache;
mod cli;
mod cmds;
mod desktop;
mod entry;
mod exec;
mod fold;
mod item;
mod locale;
mod lookup;
mod needle;
mod offpath;
mod origin;
mod out;
mod pkg;
mod rank;
mod report;
mod search;
mod state;
#[cfg(bare)]
mod sys;
#[cfg(not(bare))]
#[path = "sys/hosted.rs"]
mod sys;
mod why;
mod wrapper;

/// Everything after the start: called by `sys::start`.
#[cfg(bare)]
fn main() -> ! {
    entry::start("lsinstalled", || cli::run(sys::env::args_os().skip(1)))
}

/// The C `main`, called by the C library's start code. The arguments are the ones it is given: std finds them by itself only
/// with glibc.
// SAFETY: `no_mangle` is unsafe because a second symbol of the same name would clash; this is the binary's only `main`.
#[cfg(not(bare))]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn main(count: i32, given: *const *const core::ffi::c_char) -> i32 {
    use std::os::unix::ffi::OsStrExt as _;
    // SAFETY: the C library gives `count` texts ended by a NUL, which stay as long as the process.
    let arg = |i| unsafe { core::ffi::CStr::from_ptr(*given.add(i)) }.to_bytes();
    let names = (1..usize::try_from(count).unwrap_or(0)).map(|i| std::ffi::OsStr::from_bytes(arg(i)).to_owned());
    entry::start("lsinstalled", || cli::run(names))
}
