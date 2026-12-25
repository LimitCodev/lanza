//! The entries of a directory, as `std::fs::read_dir` gives them.

use super::{
    call,
    ffi::{OsStr, OsString},
    fs::{AsRawFd as _, File, OpenOptions, OpenOptionsExt as _},
    io::{Error, Result},
    meta::{FileType, Metadata, symlink_metadata},
    path::{Path, PathBuf},
};
use alloc::{borrow::ToOwned, rc::Rc, vec, vec::Vec};

/// What the kernel fills in one go, as with glibc.
const ROOM: usize = 32 << 10;
const DIRECTORY: i32 = 0o200000;

pub struct ReadDir {
    pub(super) dir: Rc<PathBuf>,
    pub(super) file: File,
    /// Entries as the kernel packs them, how many bytes of them there are, and where the next one starts.
    pub(super) room: Vec<u8>,
    pub(super) len: usize,
    pub(super) at: usize,
    /// Whether the last was given, or an error: asked again, a directory that cannot be read would answer so for ever.
    pub(super) done: bool,
}

pub struct DirEntry {
    pub(super) dir: Rc<PathBuf>,
    pub(super) name: OsString,
    pub(super) kind: u8,
}

pub fn read_dir(p: impl AsRef<Path>) -> Result<ReadDir> {
    let file = OpenOptions::new().read(true).custom_flags(DIRECTORY).open(&p)?;
    Ok(ReadDir { dir: Rc::new(p.as_ref().to_owned()), file, room: vec![0; ROOM], len: 0, at: 0, done: false })
}

impl Iterator for ReadDir {
    type Item = Result<DirEntry>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        loop {
            if self.at >= self.len {
                (self.at, self.len) = (0, 0);
                match call::getdents(self.file.as_raw_fd(), &mut self.room) {
                    Ok(n @ 1..) => self.len = n,
                    // Its end; one removed meanwhile has no entries either.
                    end => {
                        self.done = true;
                        return end.err().filter(|e| *e != Error::Os(2)).map(Err);
                    }
                }
            }
            // Its inode and place in the directory, 16 bytes; the size of the entry, 2; its kind; its name and a NUL.
            let e = &self.room[self.at..self.len];
            let size = usize::from(u16::from_ne_bytes([e[16], e[17]]));
            let (kind, name) = (e[18], e[19..size].split(|&c| c == 0).next().unwrap_or_default());
            self.at += size;
            if name != b"." && name != b".." {
                return Some(Ok(DirEntry { dir: self.dir.clone(), name: OsStr::from_bytes(name).to_owned(), kind }));
            }
        }
    }
}

impl DirEntry {
    pub fn path(&self) -> PathBuf {
        self.dir.join(Path::new(&self.name))
    }

    pub fn file_name(&self) -> OsString {
        self.name.clone()
    }

    /// Of the entry itself, as `file_type`: a link is not followed.
    pub fn metadata(&self) -> Result<Metadata> {
        symlink_metadata(self.path())
    }

    pub fn file_type(&self) -> Result<FileType> {
        // Some file systems do not say.
        if self.kind == 0 { Ok(self.metadata()?.file_type()) } else { Ok(FileType::new(self.kind)) }
    }
}
