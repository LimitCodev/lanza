//! What both binaries keep of std's own entry point, which costs 60 µs of a 430 µs process (19 syscalls: it reads
//! `/proc/self/maps` to find the stack's guard page, maps a signal stack and installs overflow handlers, ignores
//! SIGPIPE and polls fds 0-2): fds 0-2 open, and exit codes. SIGPIPE stays the default, so `lsinstalled --all | head -1`
//! ends quietly like any Unix tool; when the parent left it ignored, a broken pipe exits 141 quietly all the same.

use crate::sys::prelude::*;
use crate::sys::{
    error::Error,
    io::{self, Write as _},
    process::exit,
};

/// Runs `f` as the whole program `name`: its exit code, or 2 and the error on stderr.
pub fn start(name: &str, f: impl FnOnce() -> Result<i32, Box<dyn Error>>) -> ! {
    stdio_open();
    match f() {
        Ok(code) => exit(code),
        // A parent that ignores SIGPIPE (GitHub's runner does) passes that on: end as the signal would have.
        Err(e) if e.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe) => exit(141),
        Err(e) => {
            // It may quote an argument or a file on disk: no escape sequence in it reaches the terminal.
            // Nobody to tell when that fails too.
            let _ = writeln!(io::stderr(), "{name}: {}", crate::out::tsv(&[("", Some(&e.to_string()))]));
            exit(2)
        }
    }
}

/// Opens /dev/null on whichever of fds 0-2 is closed, as std's entry point did: else a file or the X socket could
/// become fd 1 and a print would go into it. Usually one open and one close.
fn stdio_open() {
    use crate::sys::os::fd::{AsRawFd as _, IntoRawFd as _};
    while let Ok(f) = crate::sys::fs::OpenOptions::new().read(true).write(true).open("/dev/null") {
        if f.as_raw_fd() > 2 {
            break;
        }
        let _ = f.into_raw_fd();
    }
}
