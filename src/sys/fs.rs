//! Files and directories, as `std::fs` has them.

use super::{
    call,
    io::{ErrorKind, Read as _, Result},
    path::{Path, PathBuf},
    root,
};
use alloc::{string::String, vec, vec::Vec};
use core::mem::ManuallyDrop;

pub use super::{
    dir::read_dir,
    meta::{Metadata, MetadataExt, PermissionsExt, metadata, symlink_metadata},
    resolve::canonicalize,
};

const WRONLY: i32 = 1;
const RDWR: i32 = 2;
const CREAT: i32 = 0o100;
const EXCL: i32 = 0o200;

pub trait AsRawFd {
    fn as_raw_fd(&self) -> i32;
}

pub trait IntoRawFd {
    fn into_raw_fd(self) -> i32;
}

/// An open file, closed when dropped.
pub struct File(pub(super) i32);

impl Drop for File {
    fn drop(&mut self) {
        call::close(self.0);
    }
}

impl AsRawFd for File {
    fn as_raw_fd(&self) -> i32 {
        self.0
    }
}

impl IntoRawFd for File {
    fn into_raw_fd(self) -> i32 {
        ManuallyDrop::new(self).0
    }
}

impl File {
    pub fn open(p: impl AsRef<Path>) -> Result<File> {
        Self::options().read(true).open(p)
    }

    pub fn options() -> OpenOptions {
        OpenOptions::new()
    }

    pub fn metadata(&self) -> Result<Metadata> {
        call::fstat(self.0).map(Metadata)
    }
}

pub trait FileExt {
    fn read_at(&self, b: &mut [u8], at: u64) -> Result<usize>;

    fn read_exact_at(&self, mut b: &mut [u8], mut at: u64) -> Result<()> {
        while !b.is_empty() {
            let n = self.read_at(b, at)?;
            if n == 0 {
                return Err(ErrorKind::UnexpectedEof.into());
            }
            b = &mut b[n..];
            at += n as u64;
        }
        Ok(())
    }
}

impl FileExt for File {
    fn read_at(&self, b: &mut [u8], at: u64) -> Result<usize> {
        call::pread(self.0, b, at)
    }
}

/// How to open a file. Never cut short on opening, and not closed for a program started later: neither is ever done here.
#[derive(Clone, Copy)]
pub struct OpenOptions {
    read: bool,
    write: bool,
    flags: i32,
    mode: u32,
}

pub trait OpenOptionsExt {
    fn mode(&mut self, m: u32) -> &mut Self;
    fn custom_flags(&mut self, f: i32) -> &mut Self;
}

impl OpenOptions {
    pub fn new() -> Self {
        OpenOptions { read: false, write: false, flags: 0, mode: 0o666 }
    }

    pub fn read(&mut self, on: bool) -> &mut Self {
        self.read = on;
        self
    }

    pub fn write(&mut self, on: bool) -> &mut Self {
        self.write = on;
        self
    }

    pub fn create(&mut self, on: bool) -> &mut Self {
        self.flags |= if on { CREAT } else { 0 };
        self
    }

    pub fn create_new(&mut self, on: bool) -> &mut Self {
        self.flags |= if on { CREAT | EXCL } else { 0 };
        self
    }

    /// Says that what is there stays, the only choice here.
    pub fn truncate(&mut self, _: bool) -> &mut Self {
        self
    }

    pub fn open(&self, p: impl AsRef<Path>) -> Result<File> {
        let how = match (self.read, self.write) {
            (true, false) => 0,
            (false, true) => WRONLY,
            (true, true) => RDWR,
            (false, false) => return Err(ErrorKind::InvalidInput.into()),
        };
        let flags = how | self.flags;
        match root::inside() {
            Some(_) if how != 0 || flags & CREAT != 0 => Err(root::READ_ONLY),
            Some(r) => root::open(r, p.as_ref(), flags),
            None => call::open(p.as_ref(), flags, self.mode).map(File),
        }
    }
}

impl OpenOptionsExt for OpenOptions {
    fn mode(&mut self, m: u32) -> &mut Self {
        self.mode = m;
        self
    }

    fn custom_flags(&mut self, f: i32) -> &mut Self {
        self.flags |= f;
        self
    }
}

pub fn read(p: impl AsRef<Path>) -> Result<Vec<u8>> {
    let f = File::open(p)?;
    let len = f.metadata().map_or(0, |m| m.len());
    let most = if root::inside().is_some() { root::MOST } else { u64::MAX };
    if len > most {
        return Err(ErrorKind::InvalidData.into());
    }
    // One more than its size: the read that finds its end needs room too.
    let mut b = Vec::with_capacity(usize::try_from(len).unwrap_or(0).min(1 << 30) + 1);
    f.take(most).read_to_end(&mut b)?;
    Ok(b)
}

pub fn read_to_string(p: impl AsRef<Path>) -> Result<String> {
    String::from_utf8(read(p)?).map_err(|_| ErrorKind::InvalidData.into())
}

pub fn read_link(p: impl AsRef<Path>) -> Result<PathBuf> {
    let mut b = vec![0; 256];
    let link = root::inside().map(|r| root::place(r, p.as_ref(), false)).transpose()?;
    loop {
        let n = match &link {
            Some(l) => call::readlink_at(l.0, &mut b),
            None => call::readlink(p.as_ref(), &mut b),
        }?;
        // Full: it may go on.
        if n < b.len() {
            b.truncate(n);
            return Ok(b.into());
        }
        b.resize(2 * n, 0);
    }
}

pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<()> {
    writable()?;
    call::rename(from.as_ref(), to.as_ref())
}

pub fn remove_file(p: impl AsRef<Path>) -> Result<()> {
    writable()?;
    call::unlink(p.as_ref())
}

fn writable() -> Result<()> {
    root::inside().map_or(Ok(()), |_| Err(root::READ_ONLY))
}

/// Makes a directory and those above it that are missing.
pub struct DirBuilder(u32);

pub trait DirBuilderExt {
    fn mode(&mut self, m: u32) -> &mut Self;
}

impl DirBuilderExt for DirBuilder {
    fn mode(&mut self, m: u32) -> &mut Self {
        self.0 = m;
        self
    }
}

impl DirBuilder {
    pub fn new() -> Self {
        DirBuilder(0o777)
    }

    /// The only way it works here.
    pub fn recursive(&mut self, _: bool) -> &mut Self {
        self
    }

    pub fn create(&self, p: impl AsRef<Path>) -> Result<()> {
        writable()?;
        let p = p.as_ref();
        let made = match (call::mkdir(p, self.0), p.parent()) {
            (Err(e), Some(up)) if e.kind() == ErrorKind::NotFound && !up.as_bytes().is_empty() => {
                self.create(up)?;
                call::mkdir(p, self.0)
            }
            (r, _) => r,
        };
        made.or_else(|e| if p.is_dir() { Ok(()) } else { Err(e) })
    }
}
