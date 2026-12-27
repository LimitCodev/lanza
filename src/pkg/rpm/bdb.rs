//! rpm's database as RHEL 7 and 8 and Amazon Linux 2 have it: a hash table of Berkeley DB, version 9 of its format
//! (`src/dbinc/db_page.h` of Berkeley DB). Each package is a key and its header, which goes on in pages of its own.

use super::{super::sqlite::MAX, Cell, file};
use crate::sys::prelude::*;
use crate::sys::{collections::HashSet, fs::File, os::unix::fs::FileExt as _, path::Path};

const MAGIC: u32 = 0x0006_1561;
/// How a page says what it is: of the table, sorted or not, or of something long.
const TABLE: [u8; 2] = [2, 13];
const LONG: u8 = 7;
/// What comes before the content of a page.
const HEAD: usize = 26;
/// Pages of a header read in one go.
const AT_ONCE: u32 = 16;
/// A value in pages of its own.
const APART: u8 = 3;

pub struct Bdb {
    file: File,
    page: usize,
    pages: u32,
    /// The first page of each bucket is `spares[bits of its number]` after it.
    buckets: u32,
    spares: [u32; 32],
}

fn word(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*b.get(at..)?.first_chunk()?))
}

fn half(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(*b.get(at..)?.first_chunk()?).into())
}

impl Bdb {
    pub fn open(p: &Path) -> Option<Self> {
        let file = file(p)?;
        let mut b = [0; 512];
        file.read_exact_at(&mut b, 0).ok()?;
        let page = word(&b, 20)? as usize;
        if word(&b, 12)? != MAGIC
            || !(8..=10).contains(&word(&b, 16)?)
            || !page.is_power_of_two()
            || !(512..=65536).contains(&page)
        {
            return None;
        }
        let pages = u32::try_from(file.metadata().ok()?.len() / page as u64).ok()?;
        let mut spares = [0; 32];
        for (i, s) in spares.iter_mut().enumerate() {
            *s = word(&b, 96 + 4 * i)?;
        }
        let buckets = word(&b, 72)?.checked_add(1).filter(|b| (2..=pages).contains(b))?;
        // Told three times over: a smaller number would hide packages.
        let high = buckets.checked_next_power_of_two()? - 1;
        if (word(&b, 76)?, word(&b, 80)?) != (high, high >> 1) {
            return None;
        }
        Some(Bdb { file, page, pages, buckets, spares })
    }

    fn read(&self, at: u32, b: &mut [u8]) -> Option<()> {
        self.file.read_exact_at(b, u64::from(at) * self.page as u64).ok()
    }

    /// Where the header of each package is and how long it is, and whether that is all of them.
    pub fn cells(&self) -> (Vec<(Cell, u64)>, bool) {
        let mut all = Vec::new();
        // A page in two chains, or a header told twice, is damage, and could be read for ever.
        let (mut seen, mut left) = (HashSet::new(), u64::from(self.pages) * self.page as u64);
        let whole = (0..self.buckets).all(|b| self.bucket(b, &mut seen, &mut left, &mut all).is_some());
        (all, whole)
    }

    fn bucket(&self, n: u32, seen: &mut HashSet<u32>, left: &mut u64, all: &mut Vec<(Cell, u64)>) -> Option<()> {
        let bits = (u32::BITS - n.leading_zeros()) as usize;
        let mut at = n.checked_add(*self.spares.get(bits)?)?;
        let mut b = vec![0; self.page];
        while at != 0 {
            self.read(at, &mut b)?;
            if !seen.insert(at) || word(&b, 8)? != at || !TABLE.contains(&b[25]) {
                return None;
            }
            // What is used ends where the last one begins: one with fewer than it had would hide a package.
            let n = half(&b, 20)?;
            if n % 2 != 0 || half(&b, 22)? != if n == 0 { self.page } else { half(&b, HEAD + 2 * (n - 1))? } {
                return None;
            }
            // Keys and values in turns, each from its place to that of the one before.
            for i in (1..n).step_by(2) {
                let (key, value) = (half(&b, HEAD + 2 * (i - 1))?, half(&b, HEAD + 2 * i)?);
                let whole = b.get(value..key)?;
                // Under 0, the last number given to a package.
                if word(&b, key + 1)? == 0 {
                    continue;
                }
                let place = at as usize * self.page + value;
                let len =
                    if *whole.first()? == APART { word(whole, 8)? } else { u32::try_from(whole.len() - 1).ok()? };
                *left = left.checked_sub(len.into())?;
                all.push(((place, whole.len()), u64::from(len)));
            }
            at = word(&b, 16)?;
        }
        Some(())
    }

    pub fn cell(&self, (place, len): Cell) -> Option<Vec<u8>> {
        let mut b = vec![0; len];
        self.file.read_exact_at(&mut b, place as u64).ok()?;
        if b[0] != APART {
            return (b[0] == 1).then(|| b.split_off(1));
        }
        self.long(word(&b, 4)?, word(&b, 8)? as usize)
    }

    /// `len` bytes from page `at` on, each page naming the next. They come one after another as a rule: read so.
    fn long(&self, mut at: u32, len: usize) -> Option<Vec<u8>> {
        let need = u32::try_from(len.div_ceil(self.page - HEAD)).ok().filter(|n| *n <= self.pages && len <= MAX)?;
        let mut out = Vec::with_capacity(len);
        let (mut run, mut first) = (Vec::new(), 0);
        for left in (1..=need).rev() {
            let mut i = (at.wrapping_sub(first) as usize).saturating_mul(self.page);
            if i >= run.len() {
                let n = left.min(AT_ONCE).min(self.pages.checked_sub(at)?);
                run.resize(n as usize * self.page, 0);
                self.read(at, &mut run)?;
                (first, i) = (at, 0);
            }
            let p = run.get(i..i + self.page)?;
            if p[25] != LONG || word(p, 8)? != at {
                return None;
            }
            out.extend(p.get(HEAD..HEAD + half(p, 22)?)?);
            at = word(p, 16)?;
        }
        (at == 0 && out.len() == len).then_some(out)
    }
}
