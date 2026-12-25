//! Errors, and reading and writing, as `std::io` has them.

use super::{
    call,
    fs::{AsRawFd as _, File},
};
use alloc::vec::Vec;
use core::{error, fmt};

pub type Result<T> = core::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    NotFound,
    PermissionDenied,
    Interrupted,
    NotADirectory,
    BrokenPipe,
    InvalidData,
    InvalidInput,
    UnexpectedEof,
    WriteZero,
    WouldBlock,
    Other,
}

/// What went wrong: the kernel's number, or a kind of our own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Os(i32),
    Own(ErrorKind),
}

impl Error {
    pub fn raw_os_error(self) -> Option<i32> {
        if let Error::Os(n) = self { Some(n) } else { None }
    }

    pub fn kind(self) -> ErrorKind {
        match self {
            Error::Own(k) => k,
            Error::Os(1 | 13) => ErrorKind::PermissionDenied,
            Error::Os(2) => ErrorKind::NotFound,
            Error::Os(4) => ErrorKind::Interrupted,
            Error::Os(20) => ErrorKind::NotADirectory,
            Error::Os(11) => ErrorKind::WouldBlock,
            Error::Os(22) => ErrorKind::InvalidInput,
            Error::Os(32) => ErrorKind::BrokenPipe,
            Error::Os(_) => ErrorKind::Other,
        }
    }
}

impl From<ErrorKind> for Error {
    fn from(k: ErrorKind) -> Self {
        Error::Own(k)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Error::Os(n) = self else { return f.write_str("failed to write whole buffer") };
        // Those that writing an answer can meet: the only errors this program prints.
        let what = match n {
            1 => "Operation not permitted",
            5 => "Input/output error",
            11 => "Resource temporarily unavailable",
            13 => "Permission denied",
            22 => "Invalid argument",
            27 => "File too large",
            28 => "No space left on device",
            30 => "Read-only file system",
            32 => "Broken pipe",
            104 => "Connection reset by peer",
            107 => "Transport endpoint is not connected",
            110 => "Connection timed out",
            116 => "Stale file handle",
            122 => "Disk quota exceeded",
            _ => "System error",
        };
        write!(f, "{what} (os error {n})")
    }
}

impl error::Error for Error {}

pub trait Read {
    fn read(&mut self, b: &mut [u8]) -> Result<usize>;

    /// Reads to the end, onto what `b` has.
    fn read_to_end(&mut self, b: &mut Vec<u8>) -> Result<usize> {
        let start = b.len();
        loop {
            let len = b.len();
            // Who knows the size leaves room for one byte more, and the read that finds the end fits too.
            if b.capacity() == len {
                b.reserve(32.max(len));
            }
            b.resize(b.capacity(), 0);
            let n = self.read(&mut b[len..]);
            b.truncate(len + n.as_ref().map_or(0, |n| *n));
            if n? == 0 {
                return Ok(b.len() - start);
            }
        }
    }

    fn take(self, limit: u64) -> Take<Self>
    where
        Self: Sized,
    {
        Take(self, limit)
    }
}

pub struct Take<R>(R, u64);

impl<R: Read> Read for Take<R> {
    fn read(&mut self, b: &mut [u8]) -> Result<usize> {
        let most = usize::try_from(self.1).unwrap_or(usize::MAX).min(b.len());
        if most == 0 {
            return Ok(0);
        }
        let n = self.0.read(&mut b[..most])?;
        self.1 -= n as u64;
        Ok(n)
    }
}

impl Read for File {
    fn read(&mut self, b: &mut [u8]) -> Result<usize> {
        call::read(self.as_raw_fd(), b)
    }
}

pub trait Write {
    fn write(&mut self, b: &[u8]) -> Result<usize>;

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }

    fn write_all(&mut self, mut b: &[u8]) -> Result<()> {
        while !b.is_empty() {
            match self.write(b)? {
                0 => return Err(ErrorKind::WriteZero.into()),
                n => b = &b[n..],
            }
        }
        Ok(())
    }

    fn write_fmt(&mut self, args: fmt::Arguments) -> Result<()>
    where
        Self: Sized,
    {
        struct Pieces<'a, W>(&'a mut W, Result<()>);
        impl<W: Write> fmt::Write for Pieces<'_, W> {
            fn write_str(&mut self, s: &str) -> fmt::Result {
                self.1 = self.0.write_all(s.as_bytes());
                self.1.map_err(|_| fmt::Error)
            }
        }
        let mut p = Pieces(self, Ok(()));
        // It fails only when a write does, and that error is the one to give.
        let _ = fmt::write(&mut p, args);
        p.1
    }
}

impl Write for File {
    fn write(&mut self, b: &[u8]) -> Result<usize> {
        call::write(self.as_raw_fd(), b)
    }
}

/// Standard output or error: not kept, so nothing is left to write when the process ends.
pub struct Std(i32);

pub fn stdout() -> Std {
    Std(1)
}

pub fn stderr() -> Std {
    Std(2)
}

impl Std {
    pub fn lock(self) -> Self {
        self
    }
}

impl Write for Std {
    fn write(&mut self, b: &[u8]) -> Result<usize> {
        match call::write(self.0, b) {
            // Not open for writing: as with std, nobody is there to be told.
            Err(Error::Os(9)) => Ok(b.len()),
            r => r,
        }
    }

    /// As one piece: a reader does not see half a message.
    fn write_fmt(&mut self, args: fmt::Arguments) -> Result<()> {
        self.write_all(alloc::fmt::format(args).as_bytes())
    }
}

/// Gathers small writes. Unlike std's, what is not flushed is lost: `cli` flushes before it ends.
pub struct BufWriter<W> {
    to: W,
    kept: Vec<u8>,
}

impl<W: Write> BufWriter<W> {
    pub fn new(to: W) -> Self {
        BufWriter { to, kept: Vec::with_capacity(8192) }
    }
}

impl<W: Write> Write for BufWriter<W> {
    fn write(&mut self, b: &[u8]) -> Result<usize> {
        if self.kept.len() + b.len() > self.kept.capacity() {
            self.flush()?;
        }
        if b.len() >= self.kept.capacity() {
            return self.to.write(b);
        }
        self.kept.extend_from_slice(b);
        Ok(b.len())
    }

    fn flush(&mut self) -> Result<()> {
        let r = self.to.write_all(&self.kept);
        self.kept.clear();
        r
    }
}
