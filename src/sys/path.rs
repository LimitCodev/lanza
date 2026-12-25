//! Paths, read as std reads them: by their parts, for which `a//b/./` is `a/b`. They are only texts: no file is touched, but
//! in the few questions at the end, which `fs` answers.
#![allow(unsafe_code)]

use super::{
    ffi::{Display, OsStr, OsString},
    fs, io,
};
use alloc::{
    borrow::{Cow, ToOwned},
    string::String,
    vec::Vec,
};
use core::{borrow::Borrow, ops::Deref};

#[derive(PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub struct Path([u8]);

#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct PathBuf(Vec<u8>);

/// `b` without what follows its last part: slashes, and dots that stand for the same directory. A dot at the very start
/// of a path is a part of it.
fn trim(mut b: &[u8]) -> &[u8] {
    loop {
        b = match b {
            [rest @ .., b'/'] if !rest.is_empty() => rest,
            [rest @ .., b'/', b'.'] => &b[..=rest.len()],
            _ => return b,
        }
    }
}

/// The last part of `b`, which `trim` has been through, and where it starts. None for the root and for nothing.
fn last(b: &[u8]) -> Option<(usize, &[u8])> {
    let at = b.iter().rposition(|&c| c == b'/').map_or(0, |i| i + 1);
    (at < b.len()).then(|| (at, &b[at..]))
}

impl Path {
    pub fn new<S: AsRef<Path> + ?Sized>(s: &S) -> &Path {
        s.as_ref()
    }

    fn of(b: &[u8]) -> &Path {
        // SAFETY: `Path` is bytes and nothing else, by `repr(transparent)`.
        unsafe { &*(core::ptr::from_ref(b) as *const Path) }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn as_os_str(&self) -> &OsStr {
        OsStr::from_bytes(&self.0)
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

    pub fn is_absolute(&self) -> bool {
        self.0.first() == Some(&b'/')
    }

    pub fn join(&self, p: impl AsRef<Path>) -> PathBuf {
        let mut b = PathBuf(Vec::with_capacity(self.0.len() + 1 + p.as_ref().0.len()));
        b.0.extend_from_slice(&self.0);
        b.push(p);
        b
    }

    pub fn parent(&self) -> Option<&Path> {
        let b = trim(&self.0);
        last(b).map(|(at, _)| Path::of(trim(&b[..at])))
    }

    pub fn ancestors(&self) -> impl Iterator<Item = &Path> + Clone {
        core::iter::successors(Some(self), |p| p.parent())
    }

    pub fn file_name(&self) -> Option<&OsStr> {
        let (_, name) = last(trim(&self.0))?;
        (name != b".." && name != b".").then(|| OsStr::from_bytes(name))
    }

    /// The name before its last dot, and what follows. A dot that starts the name hides the file and ends nothing.
    fn halves(&self) -> Option<(&OsStr, Option<&OsStr>)> {
        let name = self.file_name()?;
        let b = name.as_bytes();
        Some(match b.iter().rposition(|&c| c == b'.').filter(|&i| i > 0) {
            Some(i) => (OsStr::from_bytes(&b[..i]), Some(OsStr::from_bytes(&b[i + 1..]))),
            None => (name, None),
        })
    }

    pub fn file_stem(&self) -> Option<&OsStr> {
        self.halves().map(|h| h.0)
    }

    pub fn extension(&self) -> Option<&OsStr> {
        self.halves()?.1
    }

    pub fn with_extension(&self, x: impl AsRef<OsStr>) -> PathBuf {
        let Some(stem) = self.file_stem() else { return self.to_owned() };
        let at = last(trim(&self.0)).map_or(0, |l| l.0);
        let mut b = self.0[..at + stem.len()].to_vec();
        let x = x.as_ref().as_bytes();
        if !x.is_empty() {
            b.push(b'.');
            b.extend_from_slice(x);
        }
        PathBuf(b)
    }

    pub fn with_file_name(&self, name: impl AsRef<Path>) -> PathBuf {
        let dir = if self.file_name().is_some() { self.parent() } else { None };
        dir.unwrap_or(self).join(name)
    }

    /// Its parts in order: the root as `/`, then each name.
    fn parts(&self) -> Parts<'_> {
        Parts { rest: &self.0, start: true }
    }

    pub fn strip_prefix(&self, base: impl AsRef<Path>) -> Result<&Path, StripPrefixError> {
        let mut own = self.parts();
        for b in base.as_ref().parts() {
            if own.next() != Some(b) {
                return Err(StripPrefixError(()));
            }
        }
        // What is left, from its first part: past the slashes and dots that lead to it.
        let rest = own.rest;
        let left = own.next().map_or(0, |part| part.len() + own.rest.len());
        Ok(Path::of(trim(&rest[rest.len() - left..])))
    }

    pub fn is_file(&self) -> bool {
        fs::metadata(self).is_ok_and(|m| m.is_file())
    }

    pub fn is_dir(&self) -> bool {
        fs::metadata(self).is_ok_and(|m| m.is_dir())
    }

    pub fn exists(&self) -> bool {
        fs::metadata(self).is_ok()
    }

    pub fn try_exists(&self) -> io::Result<bool> {
        match fs::metadata(self) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }
}

#[derive(Debug)]
pub struct StripPrefixError(());

struct Parts<'a> {
    rest: &'a [u8],
    start: bool,
}

impl<'a> Iterator for Parts<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<&'a [u8]> {
        let start = core::mem::take(&mut self.start);
        if start && self.rest.first() == Some(&b'/') {
            let (root, rest) = self.rest.split_at(1);
            self.rest = rest;
            return Some(root);
        }
        let mut first = start;
        loop {
            let slashes = self.rest.iter().take_while(|&&c| c == b'/').count();
            self.rest = &self.rest[slashes..];
            let len = self.rest.iter().position(|&c| c == b'/').unwrap_or(self.rest.len());
            let (part, rest) = self.rest.split_at(len);
            self.rest = rest;
            match part {
                b"" => return None,
                b"." if !first => {}
                _ => return Some(part),
            }
            first = false;
        }
    }
}

impl PathBuf {
    pub fn push(&mut self, p: impl AsRef<Path>) {
        let p = p.as_ref();
        if p.is_absolute() {
            self.0.clear();
        } else if self.0.last().is_some_and(|&c| c != b'/') {
            self.0.push(b'/');
        }
        self.0.extend_from_slice(&p.0);
    }
}

impl Deref for PathBuf {
    type Target = Path;
    fn deref(&self) -> &Path {
        Path::of(&self.0)
    }
}

impl Borrow<Path> for PathBuf {
    fn borrow(&self) -> &Path {
        self
    }
}

impl ToOwned for Path {
    type Owned = PathBuf;
    fn to_owned(&self) -> PathBuf {
        PathBuf(self.0.to_vec())
    }
}

impl<T: AsRef<Path> + ?Sized> From<&T> for PathBuf {
    fn from(p: &T) -> Self {
        p.as_ref().to_owned()
    }
}

impl From<OsString> for PathBuf {
    fn from(s: OsString) -> Self {
        PathBuf(s.as_bytes().to_vec())
    }
}

impl From<String> for PathBuf {
    fn from(s: String) -> Self {
        PathBuf(s.into_bytes())
    }
}

impl From<Vec<u8>> for PathBuf {
    fn from(b: Vec<u8>) -> Self {
        PathBuf(b)
    }
}

/// What can name a file.
macro_rules! names_a_file {
    ($($t:ty: $s:ident => $b:expr),*) => {
        $(impl AsRef<Path> for $t {
            fn as_ref(&self) -> &Path {
                let $s = self;
                Path::of($b)
            }
        })*
    };
}
names_a_file!(Path: s => &s.0, PathBuf: s => &s.0, OsStr: s => s.as_bytes(), OsString: s => s.as_bytes(),
    str: s => s.as_bytes(), String: s => s.as_bytes(), Cow<'_, str>: s => s.as_bytes());
