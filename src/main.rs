//! lsinstalled: what is installed on this machine, for agents and scripts. The modules are the library's, compiled here a
//! second time without std or a C library (`sys/mod.rs`): starting those took a third of the time of a
//! lookup. Where `sys` does not reach, other machines than `x86_64`, they are compiled with std (`build.rs`).
// Nothing of it is a test, and the harness needs std.
#![cfg(not(test))]
#![cfg_attr(bare, no_std)]
#![no_main]
// The launcher and the tests use the rest, through the library.
#![allow(dead_code)]

#[cfg(bare)]
extern crate alloc;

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

/// Everything after the start: called by `sys::start`.
#[cfg(bare)]
fn main() -> ! {
    entry::start("lsinstalled", || cli::run(sys::env::args_os().skip(1)))
}

/// The C `main`, called by glibc's start code; `std::env::args_os` still works, as std reads them in `.init_array`.
// SAFETY: `no_mangle` is unsafe because a second symbol of the same name would clash; this is the binary's only `main`.
#[cfg(not(bare))]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn main(_argc: i32, _argv: *const *const u8) -> i32 {
    entry::start("lsinstalled", || cli::run(sys::env::args_os().skip(1)))
}
