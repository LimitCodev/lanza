//! rpm's database as openSUSE has it (`lib/backend/ndb/rpmpkg.c` of rpm): slots of 16 bytes at the start, each telling where
//! the header of a package is. Numbers are little-endian, and places are told in blocks of 16 bytes.

use super::{super::sqlite::MAX, Cell, file};
use crate::sys::prelude::*;
use crate::sys::{fs::File, os::unix::fs::FileExt as _, path::Path};

const PAGE: usize = 4096;
const BLOCK: usize = 16;

pub struct Ndb {
    file: File,
    /// How many pages hold slots.
    pages: usize,
    len: u64,
}

/// The four numbers of a block; names of four letters are numbers here too.
fn four(b: &[u8; BLOCK]) -> [u32; 4] {
    let w = b.as_chunks::<4>().0;
    [0, 1, 2, 3].map(|i| u32::from_le_bytes(w[i]))
}

const FILE: u32 = u32::from_le_bytes(*b"RpmP");
const SLOT: u32 = u32::from_le_bytes(*b"Slot");
const BLOB: u32 = u32::from_le_bytes(*b"BlbS");

impl Ndb {
    pub fn open(p: &Path) -> Option<Self> {
        let file = file(p)?;
        let mut b = [0; BLOCK];
        file.read_exact_at(&mut b, 0).ok()?;
        let [name, version, _, pages] = four(&b);
        let pages = pages as usize;
        let len = file.metadata().ok()?.len();
        let there = pages > 0 && pages as u64 <= len / PAGE as u64;
        (name == FILE && version == 0 && there).then_some(Ndb { file, pages, len })
    }

    /// Where the header of each package is and how long it is, and whether that is all of them.
    pub fn cells(&self) -> (Vec<(Cell, u64)>, bool) {
        let mut all = Vec::new();
        // Headers that lie on each other are damage, and could be read for ever.
        let mut left = self.len;
        // A page at a time: how many there are is only what the file says.
        let whole = (0..self.pages).all(|n| self.slots(n, &mut left, &mut all).is_some());
        (all, whole)
    }

    fn slots(&self, n: usize, left: &mut u64, all: &mut Vec<(Cell, u64)>) -> Option<()> {
        let mut b = [0; PAGE];
        self.file.read_exact_at(&mut b, (n * PAGE) as u64).ok()?;
        // The first two blocks are the file's own.
        for s in &b.as_chunks().0[if n == 0 { 2 } else { 0 }..] {
            match four(s) {
                [SLOT, 0, 0, 0] => {}
                [SLOT, package, at, blocks] => {
                    let c = self.blob(package, at, blocks, left)?;
                    all.push((c, c.1 as u64));
                }
                _ => return None,
            }
        }
        Some(())
    }

    /// The header of `package`, said to be in so many `blocks` from `at` on.
    fn blob(&self, package: u32, at: u32, blocks: u32, left: &mut u64) -> Option<Cell> {
        let at = u64::from(at) * BLOCK as u64;
        let mut b = [0; BLOCK];
        self.file.read_exact_at(&mut b, at).ok()?;
        let [name, of, _, len] = four(&b);
        *left = left.checked_sub(len.into())?;
        // With a block before it, and a sum, its length and a name after it: 12 bytes.
        let fits = (u64::from(len) + 28).div_ceil(BLOCK as u64) == blocks.into();
        let right = name == BLOB && of == package && fits && len as usize <= MAX;
        right.then_some((usize::try_from(at).ok()? + BLOCK, len as usize))
    }

    pub fn cell(&self, (at, len): Cell) -> Option<Vec<u8>> {
        let mut b = vec![0; len];
        self.file.read_exact_at(&mut b, at as u64).ok()?;
        Some(b)
    }
}
