//! Texts from outside, which on Linux are bytes: names of files, arguments, the environment.
#![allow(unsafe_code)]

use alloc::{
    borrow::{Cow, ToOwned},
    string::String,
    vec::Vec,
};
use core::{borrow::Borrow, fmt, ops::Deref};

#[derive(PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub struct OsStr([u8]);

#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct OsString(Vec<u8>);

impl OsStr {
    pub fn from_bytes(b: &[u8]) -> &OsStr {
        // SAFETY: `OsStr` is bytes and nothing else, by `repr(transparent)`.
        unsafe { &*(core::ptr::from_ref(b) as *const OsStr) }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn to_str(&self) -> Option<&str> {
        str::from_utf8(&self.0).ok()
    }

    pub fn to_string_lossy(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.0)
    }

    pub fn display(&self) -> Display<'_> {
        Display(&self.0)
    }
}

impl OsString {
    pub fn from_vec(b: Vec<u8>) -> Self {
        OsString(b)
    }

    pub fn push(&mut self, s: impl AsRef<OsStr>) {
        self.0.extend_from_slice(s.as_ref().as_bytes());
    }

    pub fn into_string(self) -> Result<String, OsString> {
        String::from_utf8(self.0).map_err(|e| OsString(e.into_bytes()))
    }
}

/// The text, with a mark in place of what is not UTF-8.
pub struct Display<'a>(pub &'a [u8]);

impl fmt::Display for Display<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.utf8_chunks().try_for_each(|c| {
            f.write_str(c.valid())?;
            f.write_str(if c.invalid().is_empty() { "" } else { "\u{fffd}" })
        })
    }
}

impl Deref for OsString {
    type Target = OsStr;
    fn deref(&self) -> &OsStr {
        OsStr::from_bytes(&self.0)
    }
}

impl Borrow<OsStr> for OsString {
    fn borrow(&self) -> &OsStr {
        self
    }
}

impl ToOwned for OsStr {
    type Owned = OsString;
    fn to_owned(&self) -> OsString {
        OsString(self.0.to_vec())
    }
}

impl Default for &OsStr {
    fn default() -> Self {
        OsStr::from_bytes(b"")
    }
}

impl From<&str> for OsString {
    fn from(s: &str) -> Self {
        OsString(s.as_bytes().to_vec())
    }
}

impl From<String> for OsString {
    fn from(s: String) -> Self {
        OsString(s.into_bytes())
    }
}

impl AsRef<OsStr> for OsStr {
    fn as_ref(&self) -> &OsStr {
        self
    }
}

impl AsRef<OsStr> for str {
    fn as_ref(&self) -> &OsStr {
        OsStr::from_bytes(self.as_bytes())
    }
}

impl AsRef<OsStr> for String {
    fn as_ref(&self) -> &OsStr {
        OsStr::from_bytes(self.as_bytes())
    }
}

impl PartialEq<str> for OsStr {
    fn eq(&self, s: &str) -> bool {
        self.0 == *s.as_bytes()
    }
}
