//! What is installed on this machine: programs on `PATH`, desktop apps and the packages that own them, read from files.
//! The `lanza` launcher shares the lists and the matching.

pub mod appcache;
pub mod cache;
pub mod cmds;
pub mod desktop;
pub mod entry;
pub mod exec;
pub mod fold;
pub mod item;
pub mod pkg;
pub mod query;
pub mod rank;
