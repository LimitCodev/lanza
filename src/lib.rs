//! What is installed on this machine: programs on `PATH`, desktop apps and packages, read from files. Nothing it
//! describes is ever run, and nothing is written but its own caches. `lookup::find` answers by name,
//! `search::run` prints partial matches; the `lanza` launcher shares the lists and the matching.

pub mod appcache;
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
pub mod out;
pub mod pkg;
pub mod rank;
pub mod search;
pub mod why;

#[path = "sys/hosted.rs"]
mod sys;
