//! Values shared by a whole program that has one thread.
#![allow(unsafe_code)]

use core::cell::OnceCell;
pub use core::sync::atomic;

/// A value made once.
pub struct OnceLock<T>(OnceCell<T>);

// SAFETY: a `static` must be `Sync`, and the command never starts a second thread (`tests/contract.sh` sees to it).
unsafe impl<T> Sync for OnceLock<T> {}

impl<T> OnceLock<T> {
    pub const fn new() -> Self {
        OnceLock(OnceCell::new())
    }

    pub fn get(&self) -> Option<&T> {
        self.0.get()
    }

    pub fn get_or_init(&self, f: impl FnOnce() -> T) -> &T {
        self.0.get_or_init(f)
    }
}
