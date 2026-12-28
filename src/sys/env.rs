//! The arguments and the environment, where the kernel put them: on the stack, before the program starts.
#![allow(unsafe_code)]

use super::{
    ffi::{OsStr, OsString},
    root,
};
use alloc::{borrow::ToOwned, string::String};
use core::{
    ptr::null_mut,
    sync::atomic::{AtomicPtr, Ordering},
};

/// The first word of the stack: how many arguments, the arguments, a null, the environment, a null.
static STACK: AtomicPtr<usize> = AtomicPtr::new(null_mut());

/// # Safety
/// `stack` must be what the kernel gave the process, and nothing may have changed it.
pub unsafe fn init(stack: *mut usize) {
    STACK.store(stack, Ordering::Relaxed);
}

/// The texts from word `from` of the stack to the next null.
fn texts(from: usize) -> impl Iterator<Item = *const u8> {
    let stack = STACK.load(Ordering::Relaxed);
    // SAFETY: by the promise of `init`, words up to a null, each the address of a text. They stay as they are for as long
    // as the process lives.
    let word = move |i| (!stack.is_null()).then(|| unsafe { *stack.add(i) } as *const u8);
    (from..).map_while(word).take_while(|p| !p.is_null())
}

/// What is at `p` up to its NUL.
fn text(p: *const u8) -> OsString {
    // SAFETY: from `texts`, so it ends in a NUL, and nothing changes it.
    OsStr::from_bytes(unsafe { core::slice::from_raw_parts(p, super::bytes::length(p)) }).to_owned()
}

/// The arguments, the program's own name first.
pub fn args_os() -> impl Iterator<Item = OsString> {
    texts(1).map(text)
}

pub fn var_os(name: &str) -> Option<OsString> {
    if root::inside().is_some() {
        match root::var(name) {
            Ok(v) => return Some(OsStr::from_bytes(v.as_bytes()).to_owned()),
            Err(false) => return None,
            Err(true) => {}
        }
    }
    let value = |p: *const u8| {
        // SAFETY: a text ended by a NUL, which is in no name: the first byte that differs ends the search inside it.
        let same = |(i, c): (usize, u8)| unsafe { *p.add(i) } == c;
        // SAFETY: the byte after what was compared, which was not the NUL.
        name.bytes().chain(*b"=").enumerate().all(same).then(|| unsafe { p.add(name.len() + 1) })
    };
    texts(texts(1).count() + 2).find_map(value).map(text)
}

/// Not set, or not UTF-8.
#[derive(Debug)]
pub struct VarError(());

pub fn var(name: &str) -> Result<String, VarError> {
    var_os(name).and_then(|v| v.into_string().ok()).ok_or(VarError(()))
}

pub mod consts {
    pub const ARCH: &str = "x86_64";
}
