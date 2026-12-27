//! As much of SQLite's file format as reading one table takes (<https://www.sqlite.org/fileformat2.html>): rpm keeps its
//! packages in such a file. Pages are read one at a time, never the whole file (100 MB on a desktop), and nothing in it is
//! trusted: every number is checked, and a damaged file ends in `None`.

use crate::sys::prelude::*;
use crate::sys::{collections::HashMap, fs, os::unix::fs::FileExt as _, path::Path};

/// The largest record read; rpm refuses a header above it too.
pub const MAX: usize = 256 << 20;

/// Where a record starts: the page, and the place in it.
pub type Cell = (usize, usize);

pub struct Sqlite {
    file: fs::File,
    page: usize,
    /// Bytes of a page in use: some files keep a few at its end for extensions.
    used: usize,
    pages: u32,
    /// The most bytes one table can take to read: each page once, and each record once. Hostile files have many ways to
    /// lead to the same bytes again.
    budget: usize,
    /// Pages written since the last checkpoint, by number: where each is in the write-ahead log.
    newer: HashMap<u32, u64>,
    wal: Option<fs::File>,
}

fn be(b: &[u8], at: usize, n: usize) -> Option<usize> {
    Some(b.get(at..at + n)?.iter().fold(0, |a, x| a << 8 | usize::from(*x)))
}

/// SQLite's own integers: 7 bits a byte, high first, up to 9 bytes. The value and how many bytes it took.
fn varint(b: &[u8], at: usize) -> Option<(usize, usize)> {
    let mut v = 0u64;
    for i in 0..9 {
        let x = u64::from(*b.get(at + i)?);
        if i == 8 {
            return Some((usize::try_from(v << 8 | x).ok()?, 9));
        }
        v = v << 7 | x & 0x7f;
        if x < 0x80 {
            return Some((usize::try_from(v).ok()?, i + 1));
        }
    }
    None
}

/// The log's checksum of `b`, going on from `s`; its header says which way round it read the words.
fn checksum(mut s: [u32; 2], b: &[u8], little: bool) -> [u32; 2] {
    let word = |w: &[u8; 4]| if little { u32::from_le_bytes(*w) } else { u32::from_be_bytes(*w) };
    for [x, y] in b.as_chunks::<4>().0.as_chunks().0 {
        s[0] = s[0].wrapping_add(word(x)).wrapping_add(s[1]);
        s[1] = s[1].wrapping_add(word(y)).wrapping_add(s[0]);
    }
    s
}

impl Sqlite {
    pub fn open(p: &Path) -> Option<Self> {
        let file = super::rpm::file(p)?;
        let mut h = [0; 100];
        file.read_exact_at(&mut h, 0).ok()?;
        let page = match be(&h, 16, 2)? {
            1 => 65536,
            n => n,
        };
        if !h.starts_with(b"SQLite format 3\0") || !page.is_power_of_two() || page < 512 {
            return None;
        }
        let used = page - usize::from(h[20]);
        let mut wal_path = p.as_os_str().to_owned();
        wal_path.push("-wal");
        let wal = super::rpm::file(Path::new(&wal_path));
        let mut s = Sqlite { file, page, used, pages: 0, budget: 0, newer: HashMap::new(), wal };
        s.log();
        let size = |f: &fs::File| f.metadata().map_or(0, |m| m.len());
        s.budget = usize::try_from(2 * (size(&s.file) + s.wal.as_ref().map_or(0, size))).ok()?;
        let pages = size(&s.file) / page as u64;
        s.pages = u32::try_from(pages).ok()?.max(s.newer.keys().copied().max().unwrap_or(0));
        Some(s)
    }

    /// Whether changes wait in the log: something is writing, or was killed at it.
    pub fn at_work(&self) -> bool {
        !self.newer.is_empty()
    }

    /// Finds the pages in the write-ahead log, up to its last whole transaction: frames with the header's salt and the
    /// right running checksum (a crash can leave a frame written in part), the last of each transaction marked with the
    /// size of the file.
    fn log(&mut self) -> Option<()> {
        let wal = self.wal.as_ref()?;
        let mut h = [0; 32];
        wal.read_exact_at(&mut h, 0).ok()?;
        if be(&h, 8, 4)? != self.page {
            return None;
        }
        let little = be(&h, 0, 4)? == 0x377f_0682;
        let mut sum = checksum([0; 2], &h[..24], little);
        let (mut at, mut open, mut f) = (32, Vec::new(), vec![0; 24 + self.page]);
        while wal.read_exact_at(&mut f, at).is_ok() && f[8..16] == h[16..24] {
            sum = checksum(checksum(sum, &f[..8], little), &f[24..], little);
            if f[16..24] != sum.map(u32::to_be_bytes).concat() {
                break;
            }
            open.push((u32::try_from(be(&f, 0, 4)?).ok()?, at + 24));
            if be(&f, 4, 4)? != 0 {
                self.newer.extend(open.drain(..));
            }
            at += 24 + self.page as u64;
        }
        Some(())
    }

    fn page(&self, n: usize) -> Option<Vec<u8>> {
        let n = u32::try_from(n).ok().filter(|n| (1..=self.pages).contains(n))?;
        let mut b = vec![0; self.page];
        match (self.newer.get(&n), &self.wal) {
            (Some(at), Some(wal)) => wal.read_exact_at(&mut b, *at).ok()?,
            _ => self.file.read_exact_at(&mut b, u64::from(n - 1) * self.page as u64).ok()?,
        }
        Some(b)
    }

    /// Calls `row` with each record of the table `name`.
    pub fn table(&self, name: &str, row: &mut impl FnMut(&[u8]) -> Option<()>) -> Option<()> {
        self.walk(self.root(name)?, &mut |b, (_, at)| row(&self.record(b, at)?))
    }

    /// Where each record of the table `name` is, for `cell`, and how long it is; and whether that is all of them.
    pub fn cells(&self, name: &str) -> (Vec<(Cell, u64)>, bool) {
        let mut all = Vec::new();
        let whole = self.root(name).and_then(|r| {
            self.walk(r, &mut |b, c| {
                all.push((c, varint(b, c.1)?.0 as u64));
                Some(())
            })
        });
        (all, whole.is_some())
    }

    /// The record that is at `at`.
    pub fn cell(&self, at: Cell) -> Option<Vec<u8>> {
        self.record(&self.page(at.0)?, at.1)
    }

    /// The first page of the table `name`.
    fn root(&self, name: &str) -> Option<usize> {
        let mut root = None;
        // The first page holds the list of tables: type, name, table, root page, text.
        self.walk(1, &mut |b, (_, at)| {
            let r = self.record(b, at)?;
            let c = columns(&r)?;
            if c.first()? == b"table" && c.get(1)? == &name.as_bytes() {
                root = be(c.get(3)?, 0, c[3].len());
            }
            Some(())
        })?;
        root
    }

    /// Calls `row` with each record of the tree at page `root`: the page it starts in, and where.
    fn walk(&self, root: usize, row: &mut impl FnMut(&[u8], Cell) -> Option<()>) -> Option<()> {
        let mut todo = vec![root];
        // A damaged tree that leads back to itself ends here.
        let mut left = self.budget;
        while let Some(n) = todo.pop() {
            left = left.checked_sub(self.page)?;
            let b = self.page(n)?;
            let at = if n == 1 { 100 } else { 0 };
            // Inner pages lead to others, leaves hold the records.
            let cells = match b[at] {
                5 => {
                    todo.push(be(&b, at + 8, 4)?);
                    at + 12
                }
                13 => at + 8,
                _ => return None,
            };
            for i in 0..be(&b, at + 3, 2)? {
                let c = be(&b, cells + 2 * i, 2)?;
                if b[at] == 5 {
                    todo.push(be(&b, c, 4)?);
                } else {
                    left = left.checked_sub(varint(&b, c)?.0)?;
                    row(&b, (n, c))?;
                }
            }
        }
        Some(())
    }

    /// The record of the cell at `at` in page `b`, gathered from the pages it continues in.
    fn record(&self, b: &[u8], at: usize) -> Option<Vec<u8>> {
        let (len, n) = varint(b, at)?;
        let (_, m) = varint(b, at + n)?;
        if len > MAX {
            return None;
        }
        // What stays in the first page, by the format's own rule.
        let (most, least) = (self.used - 35, (self.used - 12) * 32 / 255 - 23);
        let here = if len <= most {
            len
        } else {
            let k = least + (len - least) % (self.used - 4);
            if k <= most { k } else { least }
        };
        let at = at + n + m;
        let mut r = b.get(at..at + here)?.to_vec();
        let mut next = if len > here { be(b, at + here, 4)? } else { 0 };
        while r.len() < len {
            let p = self.page(next)?;
            next = be(&p, 0, 4)?;
            r.extend_from_slice(&p[4..self.used.min(4 + len - r.len())]);
        }
        Some(r)
    }
}

/// The columns of a record, as bytes.
pub fn columns(r: &[u8]) -> Option<Vec<&[u8]>> {
    let (head, mut h) = varint(r, 0)?;
    let (mut at, mut out) = (head, Vec::new());
    while h < head {
        let (kind, n) = varint(r, h)?;
        h += n;
        let len = match kind {
            0 | 8 | 9 => 0,
            1..=4 => kind,
            5 => 6,
            6 | 7 => 8,
            _ => kind.checked_sub(12)? / 2,
        };
        out.push(r.get(at..at.checked_add(len)?)?);
        at += len;
    }
    Some(out)
}
