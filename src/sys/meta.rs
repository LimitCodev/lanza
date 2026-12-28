//! What the kernel knows of a file, as `std::fs::Metadata` has it.

use super::{call, io::Result, path::Path, root, stat::Stat, time::SystemTime};

/// What is known of a file without opening it.
pub struct Metadata(pub(super) Stat);

pub trait MetadataExt {
    fn dev(&self) -> u64;
    fn ino(&self) -> u64;
    fn mode(&self) -> u32;
    fn uid(&self) -> u32;
    fn gid(&self) -> u32;
    fn mtime(&self) -> i64;
    fn mtime_nsec(&self) -> i64;
    fn ctime(&self) -> i64;
    fn ctime_nsec(&self) -> i64;
    fn blocks(&self) -> u64;
}

impl MetadataExt for Metadata {
    fn dev(&self) -> u64 {
        self.0.dev
    }
    fn ino(&self) -> u64 {
        self.0.ino
    }
    fn mode(&self) -> u32 {
        self.0.mode
    }
    fn uid(&self) -> u32 {
        self.0.uid
    }
    fn gid(&self) -> u32 {
        self.0.gid
    }
    fn mtime(&self) -> i64 {
        self.0.mtime.0
    }
    fn mtime_nsec(&self) -> i64 {
        i64::from(self.0.mtime.1)
    }
    fn ctime(&self) -> i64 {
        self.0.ctime.0
    }
    fn ctime_nsec(&self) -> i64 {
        i64::from(self.0.ctime.1)
    }
    fn blocks(&self) -> u64 {
        self.0.blocks
    }
}

impl Metadata {
    pub fn len(&self) -> u64 {
        self.0.size
    }

    pub fn file_type(&self) -> FileType {
        FileType(self.mode() >> 12 & 0o17)
    }

    pub fn is_file(&self) -> bool {
        self.file_type().is_file()
    }

    pub fn is_dir(&self) -> bool {
        self.file_type().is_dir()
    }

    pub fn is_symlink(&self) -> bool {
        self.file_type().is_symlink()
    }

    pub fn permissions(&self) -> Permissions {
        Permissions(self.mode())
    }

    #[allow(clippy::unnecessary_wraps)] // As std has it.
    pub fn modified(&self) -> Result<SystemTime> {
        Ok(SystemTime::new(self.0.mtime.0, self.0.mtime.1))
    }
}

pub struct Permissions(u32);

pub trait PermissionsExt {
    fn mode(&self) -> u32;
}

impl PermissionsExt for Permissions {
    fn mode(&self) -> u32 {
        self.0
    }
}

/// The kind of a file: the four bits of its mode that say it, which are also what a directory's entries hold.
#[derive(Clone, Copy)]
pub struct FileType(u32);

#[allow(clippy::trivially_copy_pass_by_ref)] // As std has it.
impl FileType {
    pub(super) fn new(kind: u8) -> Self {
        FileType(u32::from(kind))
    }

    pub fn is_file(&self) -> bool {
        self.0 == 0o10
    }
    pub fn is_dir(&self) -> bool {
        self.0 == 0o4
    }
    pub fn is_symlink(&self) -> bool {
        self.0 == 0o12
    }
}

pub fn metadata(p: impl AsRef<Path>) -> Result<Metadata> {
    stat(p.as_ref(), true)
}

pub fn symlink_metadata(p: impl AsRef<Path>) -> Result<Metadata> {
    stat(p.as_ref(), false)
}

fn stat(p: &Path, follow: bool) -> Result<Metadata> {
    match root::inside() {
        Some(r) => call::fstat(root::place(r, p, follow)?.0),
        None => call::stat(p, follow),
    }
    .map(Metadata)
}
