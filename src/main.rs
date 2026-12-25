//! lsinstalled: what is installed on this machine, for agents and scripts. Everything is in the library; this is the C
//! entry point (`no_main`: see `entry` for what std's own costs).
// Tests keep std's entry: the harness needs its own `main`, and the C one, with all it calls, is left out.
#![cfg_attr(not(test), no_main)]

/// The C `main`, called by glibc's start code; `std::env::args_os` still works, as std reads them in `.init_array`.
// SAFETY: `no_mangle` is unsafe because a second symbol of the same name would clash; this is the binary's only `main`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
#[cfg(not(test))]
extern "C" fn main(_argc: i32, _argv: *const *const u8) -> i32 {
    lsinstalled::entry::start("lsinstalled", || {
        let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
        Ok(lsinstalled::query::run(&args)?)
    })
}
