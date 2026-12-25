//! Decides whether the command is built without std (`bare`), and tells the linker to leave the C library out then. With
//! `LSINSTALLED_STD=1` it is built on std here too: what other machines get, and what `tests/twins.sh` compares with.

use std::env::var;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=LSINSTALLED_STD");
    println!("cargo::rustc-check-cfg=cfg(bare)");
    let is = |k: &str, v: &str| var(k).is_ok_and(|x| x == v);
    if is("CARGO_CFG_TARGET_ARCH", "x86_64") && is("CARGO_CFG_TARGET_OS", "linux") && !is("LSINSTALLED_STD", "1") {
        println!("cargo::rustc-cfg=bare");
        // The last: `sys/start.rs` puts right only relocations written one by one, whatever the user's flags ask for.
        for a in ["-nostartfiles", "-nostdlib", "-static-pie", "-Wl,-z,nopack-relative-relocs"] {
            println!("cargo::rustc-link-arg-bins={a}");
        }
    }
}
