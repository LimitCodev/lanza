//! The part of `std` the command uses, straight on the kernel: no C library in the binary, so nothing of one to start, to
//! load or to trust. Names, arguments and answers are std's, and every other module is compiled against either: std in the
//! library (`hosted.rs`), which the launcher and the tests use, and this in the command. `tests.rs` compares the two.
//!
//! Linux on `x86_64` and `aarch64`, one thread: an audit shares its work with processes (`split.rs`). The command for any other
//! machine is built on std (`build.rs`).
// In `sys/mod.rs`, not `sys.rs`: the library's tests include it by path, and only so are its parts found from there.

#[cfg_attr(target_arch = "x86_64", path = "x86_64.rs")]
#[cfg_attr(target_arch = "aarch64", path = "aarch64.rs")]
mod arch;
mod bytes;
pub mod call;
mod dir;
pub mod env;
pub mod ffi;
pub mod fs;
mod heap;
pub mod io;
mod limits;
mod meta;
pub mod path;
mod resolve;
pub mod root;
mod split;
#[cfg(not(test))]
mod start;
mod stat;
pub mod sync;
pub mod time;

pub use alloc::{borrow, fmt};
pub use core::{cmp, error, mem, slice};

/// The names every module has without asking, which `no_std` leaves out.
pub mod prelude {
    pub use alloc::{
        borrow::ToOwned,
        boxed::Box,
        format,
        string::{String, ToString},
        vec,
        vec::Vec,
    };
}

/// Trees in place of hash tables: a few thousand keys at most, and nothing to seed with random numbers.
pub mod collections {
    pub use alloc::collections::{BTreeMap, BTreeMap as HashMap, BTreeSet as HashSet};
}

pub mod os {
    pub mod fd {
        pub use super::super::fs::{AsRawFd, IntoRawFd};
    }
    pub mod unix {
        pub mod fs {
            pub use super::super::super::fs::{DirBuilderExt, FileExt, MetadataExt, OpenOptionsExt, PermissionsExt};
        }
    }
}

pub mod process {
    pub use super::call::{exit, getpid as id};
}

/// What the kernel says that the processor has.
#[cfg(target_arch = "aarch64")]
pub mod processor {
    pub fn sha256() -> bool {
        const HWCAP: usize = 16;
        const SHA2: usize = 1 << 6;
        super::env::told(HWCAP).is_some_and(|has| has & SHA2 != 0)
    }
}

pub mod thread {
    pub use super::{call::sleep, split::split};
}

#[cfg(test)]
mod tests;
