//! How much a stranger's system may cost with `--root`: so much memory for each process and, but for an audit, so much processor
//! time. Its lists and databases have more ways to grow without end than any of their readers could look out for; the kernel counts
//! for all of them, and what goes over is told in place of an answer.
#![allow(unsafe_code)]

use super::{
    call::{self, Res, nr, syscall},
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

/// The largest known, an audit of a desktop with 1344 packages, takes 62 MB in all.
const MEMORY: usize = 512 << 20;
/// A lookup takes milliseconds.
const SECONDS: usize = 10;

const CPU: usize = 0;
const ADDRESSES: usize = 9;
/// The signal that comes with the end of the time.
const TIME_OVER: usize = 24;
/// The kernel wants to be told of a way back from the function it calls then, which this one never takes.
const WAY_BACK: usize = 0x0400_0000;

/// The process that was limited, which is the one that tells; 0 for none.
static LIMITED: AtomicUsize = AtomicUsize::new(0);

/// Limits this process and those it makes: its memory, and unless it is an `audit`, which reads every file, its time.
pub(super) fn set(audit: bool) -> Res<()> {
    LIMITED.store(call::getpid() as usize, Relaxed);
    lower(ADDRESSES, MEMORY, 0)?;
    if audit {
        return Ok(());
    }
    // `struct sigaction`: what to call, how, the way back, and what to hold up meanwhile.
    let action = [late as extern "C" fn() -> ! as usize, WAY_BACK, 0, 0];
    // SAFETY: the kernel reads four words of `action`; `late` can be called at any moment, as it only writes and ends.
    unsafe { syscall(nr::RT_SIGACTION, [TIME_OVER, action.as_ptr() as usize, 0, 8, 0, 0]) }?;
    // Whoever holds that signal back is ended by the second limit.
    lower(CPU, SECONDS, 1)
}

/// Puts the limit `what` at `most`, and the one that cannot be raised again `more` above it, unless they are lower.
fn lower(what: usize, most: usize, more: usize) -> Res<()> {
    let mut limit = [0usize; 2];
    // SAFETY: the kernel writes two words over the two of `limit`, and then reads them.
    unsafe {
        syscall(nr::GETRLIMIT, [what, (&raw mut limit) as usize, 0, 0, 0, 0])?;
        limit = [limit[0].min(most), limit[1].min(most + more)];
        syscall(nr::SETRLIMIT, [what, limit.as_ptr() as usize, 0, 0, 0, 0]).map(drop)
    }
}

extern "C" fn late() -> ! {
    end(b"lsinstalled: reading what is in the directory of --root takes more than 10 seconds: no answer\n")
}

/// Called when the kernel gives no more memory: returns when that is not for the limit set here.
pub(super) fn no_memory() {
    if LIMITED.load(Relaxed) != 0 {
        end(b"lsinstalled: reading what is in the directory of --root takes more than 512 MB of memory: no answer\n");
    }
}

fn end(why: &[u8]) -> ! {
    // One that helps leaves its part to the first, which then comes to the same.
    if LIMITED.load(Relaxed) == call::getpid() as usize {
        let _ = call::write(2, why);
    }
    call::exit(2)
}
