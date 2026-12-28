//! Memory for `String` and `Vec`. A process that lives half a millisecond gains nothing by giving memory back: blocks
//! are cut one after another from pieces of 4 MB, of which only the pages touched cost anything, and a freed one waits
//! in the list of its size for the next that fits. Those above a megabyte are the kernel's own, which moves them
//! without copying.
// A block starts at a multiple of 16.
#![allow(unsafe_code, clippy::cast_ptr_alignment)]

use super::{
    bytes::copy,
    call::{Res, nr, syscall},
    limits,
};
use core::{
    alloc::{GlobalAlloc, Layout},
    cell::UnsafeCell,
    ptr::null_mut,
};

const PIECE: usize = 1 << 22;
/// Above this, a mapping of its own. High: reading the file lists of 1300 packages, each into the memory of another of its
/// size, takes 2500 pages; 4000 when those over 128 KB went back to the kernel each time.
const LARGE: usize = 1 << 20;
const PAGE: usize = 4096;
/// What every block starts at a multiple of: enough for any type used here.
const ALIGN: usize = 16;

pub struct Heap(UnsafeCell<State>);

struct State {
    at: usize,
    end: usize,
    /// The first free block of each size; each holds the address of the next.
    free: [usize; 64],
}

// SAFETY: a `static` must be `Sync`, and the command never starts a second thread (`tests/contract.sh` sees to it).
unsafe impl Sync for Heap {}

/// The size a block of `n` bytes really has, and its list: four sizes from each power of two to the next.
fn class(n: usize) -> (usize, usize) {
    if n <= 4 * ALIGN {
        let k = n.div_ceil(ALIGN).max(1);
        return (k * ALIGN, k - 1);
    }
    let step = (n - 1).ilog2() - 2;
    let k = ((n - 1) >> step) + 1;
    (k << step, (step as usize - 4) * 4 + k - 1)
}

fn large(l: &Layout) -> bool {
    l.size() > LARGE || l.align() > ALIGN
}

fn pages(n: usize) -> usize {
    n.next_multiple_of(PAGE)
}

impl Heap {
    pub const fn new() -> Self {
        Heap(UnsafeCell::new(State { at: 0, end: 0, free: [0; 64] }))
    }
}

// SAFETY: a block is given out once until it is freed: cut from memory no other has, or taken off its list. Its size is at
// least the one asked for, and it starts at a multiple of 16, or of a page for more; past that the answer is null.
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if large(&l) {
            let ok = l.align() <= PAGE && l.size() <= isize::MAX as usize - PAGE;
            return if ok { mmap(pages(l.size())).map_or(null_mut(), |p| p as *mut u8) } else { null_mut() };
        }
        let (size, list) = class(l.size());
        // SAFETY: one thread, and nothing called from here comes back to the heap. A block on a list is free, so its first
        // word is the list's.
        unsafe {
            let s = &mut *self.0.get();
            if s.free[list] != 0 {
                let p = s.free[list] as *mut usize;
                s.free[list] = *p;
                return p.cast();
            }
            if s.end - s.at < size {
                let Ok(p) = mmap(PIECE) else { return null_mut() };
                (s.at, s.end) = (p, p + PIECE);
            }
            s.at += size;
            (s.at - size) as *mut u8
        }
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        // SAFETY: the caller gives back a block of this heap with the layout it was asked for; one thread, as above.
        unsafe {
            if large(&l) {
                return munmap(p as usize, pages(l.size()));
            }
            let s = &mut *self.0.get();
            let (size, list) = class(l.size());
            if p as usize + size == s.at {
                s.at -= size;
            } else {
                *p.cast::<usize>() = s.free[list];
                s.free[list] = p as usize;
            }
        }
    }

    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        // SAFETY: a new block of that size, which the kernel already gives in zeros when it is a mapping.
        unsafe {
            let p = self.alloc(l);
            if !p.is_null() && !large(&l) {
                super::bytes::fill(p, 0, l.size());
            }
            p
        }
    }

    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        // SAFETY: as in `dealloc`; the copy is of what both blocks have room for. The caller promises that `new` fits the
        // alignment.
        unsafe {
            let to = Layout::from_size_align_unchecked(new, l.align());
            if large(&l) && large(&to) && new <= isize::MAX as usize - PAGE {
                return mremap(p as usize, pages(l.size()), pages(new)).map_or(null_mut(), |p| p as *mut u8);
            }
            if !large(&l) && !large(&to) {
                let (old, size) = (class(l.size()).0, class(new).0);
                let s = &mut *self.0.get();
                if size == old {
                    return p;
                }
                // The last one cut grows where it is: a text built piece by piece.
                if p as usize + old == s.at && p as usize + size <= s.end {
                    s.at = p as usize + size;
                    return p;
                }
            }
            let q = self.alloc(to);
            if !q.is_null() {
                copy(q, p, l.size().min(new));
                self.dealloc(p, l);
            }
            q
        }
    }
}

/// `len` new bytes, all zero.
pub fn mmap(len: usize) -> Res<usize> {
    const READ_WRITE: usize = 3;
    const PRIVATE_ANONYMOUS: usize = 0x22;
    // SAFETY: at an address the kernel picks, over nothing.
    unsafe { syscall(nr::MMAP, [0, len, READ_WRITE, PRIVATE_ANONYMOUS, usize::MAX, 0]) }
        .inspect_err(|_| limits::no_memory())
}

/// # Safety
/// `at` and `len` must be those of a block of `mmap`, which nothing uses any more.
pub unsafe fn munmap(at: usize, len: usize) {
    // SAFETY: the caller's promise.
    let _ = unsafe { syscall(nr::MUNMAP, [at, len, 0, 0, 0, 0]) };
}

/// # Safety
/// `at` and `len` must be those of a block of `mmap`, from now on only to be used at the address returned.
pub unsafe fn mremap(at: usize, len: usize, new: usize) -> Res<usize> {
    const MAY_MOVE: usize = 1;
    // SAFETY: the caller's promise.
    unsafe { syscall(nr::MREMAP, [at, len, new, MAY_MOVE, 0, 0]) }.inspect_err(|_| limits::no_memory())
}

/// Makes memory read-only.
///
/// # Safety
/// Nothing may write there afterwards.
pub unsafe fn read_only(at: usize, len: usize) {
    // SAFETY: the caller's promise.
    let _ = unsafe { syscall(nr::MPROTECT, [at, len, 1, 0, 0, 0]) };
}
