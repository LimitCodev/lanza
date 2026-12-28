//! What is installed on this machine: programs on `PATH`, desktop apps and packages, read from files. Nothing it
//! describes is ever run, and nothing is written but its own caches. `lookup::find` answers by name,
//! `search::run` prints partial matches; the `lanza` launcher shares the lists and the matching.

#[cfg(test)]
extern crate alloc;

pub mod agents;
pub mod appcache;
pub mod audit;
pub mod cache;
pub mod cli;
pub mod cmds;
pub mod desktop;
pub mod entry;
pub mod exec;
pub mod fold;
pub mod item;
pub mod locale;
pub mod lookup;
pub mod needle;
pub mod offpath;
pub mod origin;
pub mod out;
pub mod pkg;
pub mod rank;
pub mod report;
pub mod search;
pub mod state;
pub mod why;
pub mod wrapper;

/// What the command has in its place: here to be compared with std.
#[cfg(all(test, any(target_arch = "x86_64", target_arch = "aarch64")))]
#[allow(dead_code, unused_imports)]
#[path = "sys/mod.rs"]
mod own;
#[path = "sys/hosted.rs"]
mod sys;
