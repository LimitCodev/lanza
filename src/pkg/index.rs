//! The cache of owners as a sorted file that is searched where it lies: a name takes two reads, 12 KB, instead of the
//! whole file, whose 260 KB would cost the kernel sixty pages of memory for one line.
//!
//! Text, in lines, fields separated by SEP: the format's name and the sum of the head; the stamps it holds for; the directories indexed besides
//! `bin` and `sbin`; the guide; then, in order of their bytes, one line per program (path, package, version) and one per
//! installed package (`p` and the name in lower case, name, version, its programs). The lines are in blocks, and
//! the guide has the size, the sum and the first key of each; the sizes add up to the end of the file, or it was cut short. The
//! sums are for a disk that gives back other bytes than it was given: a line not found would say that there is none.

use super::all::Installed;
use super::{Owners, SEP, db::Db};
use crate::sys::prelude::*;
use crate::sys::{
    cmp::Reverse,
    collections::{BTreeMap, HashSet},
    fs,
    os::unix::fs::FileExt as _,
};

const MAGIC: &str = "lsinstalled-pkgs 7";
/// The size at which a block is full. A line takes 60 bytes; a longer one makes a longer block.
const BLOCK: usize = 4096;

/// A sum of `b` in which a changed bit moves half of the others: 16 bytes at a time, as a lookup waits for it. Not against
/// who means to: they could write the sum too.
fn sum(b: &[u8]) -> String {
    let (pairs, rest) = b.as_chunks::<16>();
    let mut last = [0; 16];
    last[..rest.len()].copy_from_slice(rest);
    let sum = pairs.iter().chain([&last]).fold(b.len() as u64, |h, p| {
        let [x, y] = [0, 8].map(|i| p[i..i + 8].iter().rev().fold(0, |n, c| n << 8 | u64::from(*c)));
        let m = u128::from(x ^ h ^ 0x9e37_79b9_7f4a_7c15) * u128::from(y ^ 0xc2b2_ae3d_27d4_eb4f);
        m as u64 ^ (m >> 64) as u64
    });
    format!("{:08x}", sum as u32 ^ (sum >> 32) as u32)
}

/// What an index is read from: the file, or the text just made.
pub enum Source<'a> {
    File(fs::File, u64),
    Text(&'a str),
}

impl Source<'_> {
    fn len(&self) -> usize {
        match self {
            Source::File(_, n) => usize::try_from(*n).unwrap_or(0),
            Source::Text(t) => t.len(),
        }
    }

    /// The bytes in `from..to`, fewer when it ends before. Whether they are all there.
    fn read(&self, from: usize, to: usize, b: &mut Vec<u8>) -> bool {
        b.clear();
        match self {
            Source::Text(t) => b.extend_from_slice(&t.as_bytes()[from.min(t.len())..to.min(t.len())]),
            Source::File(f, _) => {
                b.resize(to - from, 0);
                let mut n = 0;
                while n < b.len() {
                    let Ok(k @ 1..) = f.read_at(&mut b[n..], (from + n) as u64) else { break };
                    n += k;
                }
                b.truncate(n);
            }
        }
        b.len() == to - from
    }
}

pub struct Index<'a> {
    src: Source<'a>,
    /// The stamps it holds for.
    pub stamps: String,
    pub dirs: Vec<String>,
    /// Where each block starts, the first key in it and its sum.
    guide: Vec<(usize, String, String)>,
    /// The block read last, and which one it is: names asked together are often near.
    block: (usize, Vec<u8>),
}

impl<'a> Index<'a> {
    /// `None` when it is not a whole index of this format.
    pub fn open(src: Source<'a>) -> Option<Self> {
        let len = src.len();
        let (mut head, mut size) = (Vec::new(), 2 * BLOCK);
        let lines = loop {
            src.read(0, size, &mut head);
            let mut ends = head.iter().enumerate().filter(|c| *c.1 == b'\n').map(|c| c.0);
            if let Some(end) = ends.nth(3) {
                break str::from_utf8(&head[..end]).ok()?;
            }
            if size >= len {
                return None;
            }
            size *= 2;
        };
        let (first, rest) = lines.split_once('\n')?;
        if first.strip_prefix(MAGIC)?.strip_prefix(SEP)? != sum(rest.as_bytes()) {
            return None;
        }
        let mut f = rest.split('\n');
        let (stamps, dirs) = (f.next()?.to_owned(), f.next()?.split(':'));
        let dirs = dirs.filter(|d| !d.is_empty()).map(str::to_owned).collect();
        let (mut at, mut guide, mut g) = (lines.len() + 1, Vec::new(), f.next()?.split(SEP));
        while let (Some(n), Some(sum), Some(key)) = (g.next(), g.next(), g.next()) {
            guide.push((at, key.to_owned(), sum.to_owned()));
            at = at.checked_add(n.parse().ok()?)?;
        }
        (at == len).then_some(Index { src, stamps, dirs, guide, block: (usize::MAX, Vec::new()) })
    }

    /// Reads block `n`, unless it is the one read last. `None` when it is not all there, or not as it was written.
    fn load(&mut self, n: usize) -> Option<()> {
        if self.block.0 != n {
            self.block.0 = usize::MAX;
            let from = self.guide[n].0;
            let to = self.guide.get(n + 1).map_or(self.src.len(), |g| g.0);
            let b = &mut self.block.1;
            if !self.src.read(from, to, b) || sum(b) != self.guide[n].2 {
                return None;
            }
            self.block.0 = n;
        }
        Some(())
    }

    /// The rest of every line whose first field is `key`; `None` as in `load`.
    fn rows(&mut self, key: &str) -> Option<Vec<String>> {
        // It would run over the fields of a line.
        if key.contains(SEP) {
            return Some(Vec::new());
        }
        // From the last block that starts before `key`: lines of one key may go on in the next block, or start there.
        let first = self.guide.partition_point(|g| &g.1[..] < key).saturating_sub(1);
        let field = format!("{key}{SEP}");
        let mut found = Vec::new();
        for n in first..self.guide.len() {
            if n > first && &self.guide[n].1[..] > key {
                break;
            }
            self.load(n)?;
            let lines = self.block.1.split(|&c| c == b'\n');
            found.extend(
                lines.filter_map(|l| l.strip_prefix(field.as_bytes())).map(|l| String::from_utf8_lossy(l).into()),
            );
        }
        Some(found)
    }

    /// The owners of `want`; `None` as in `load`. Many are found in one pass over every block with programs, which costs
    /// less than as many searches.
    pub fn owners(&mut self, want: &HashSet<&str>) -> Option<Owners> {
        let pair = |r: &str| r.split_once(SEP).map(|(n, v)| (n.to_owned(), v.to_owned()));
        let mut found = Owners::new();
        if want.len() <= 32 {
            for p in want {
                if let Some(o) = self.rows(p)?.first().and_then(|r| pair(r)) {
                    found.insert((*p).to_owned(), o);
                }
            }
            return Some(found);
        }
        for n in 0..self.guide.len() {
            if !self.guide[n].1.starts_with('/') {
                break;
            }
            self.load(n)?;
            for l in String::from_utf8_lossy(&self.block.1).lines() {
                if let Some((p, rest)) = l.split_once(SEP).filter(|l| want.contains(l.0)) {
                    found.extend(pair(rest).map(|o| (p.to_owned(), o)));
                }
            }
        }
        Some(found)
    }

    /// Every installed package. `None` as in `load`.
    pub fn packages(&mut self) -> Option<Vec<Installed>> {
        let mut found = Vec::new();
        for n in 0..self.guide.len() {
            // Paths come before: a block is passed over when the next one starts with a path too.
            if self.guide.get(n + 1).is_some_and(|g| g.1.starts_with('/')) {
                continue;
            }
            self.load(n)?;
            for l in String::from_utf8_lossy(&self.block.1).lines().filter(|l| l.starts_with('p')) {
                let mut f = l.split(SEP).skip(1).map(str::to_owned);
                if let (Some(name), Some(version)) = (f.next(), f.next()) {
                    found.push((name, version, f.collect()));
                }
            }
        }
        Some(found)
    }

    /// The installed packages called `name`, case aside: name, version, programs. The one with the first program
    /// of all goes first, and those without any last, the newest before the others: a version told beside a path is that of
    /// the path, and of rpm's kernels, which have none, that of the last installed is asked for.
    /// `None` as in `rows`.
    pub fn named(&mut self, name: &str) -> Option<Vec<(String, String, Vec<String>)>> {
        let row = |r: &String| {
            let mut f = r.split(SEP).map(str::to_owned);
            Some((f.next()?, f.next()?, f.collect::<Vec<_>>()))
        };
        let rows = self.rows(&format!("p{}", name.to_ascii_lowercase()))?;
        let mut found: Vec<_> = rows.iter().filter_map(row).collect();
        // By their numbers, which is not all that a package manager looks at (`~rc1`), but 6.17.10 comes after 6.17.9.
        found.sort_by_cached_key(|p| (p.2.is_empty(), p.2.first().cloned(), Reverse(crate::offpath::key(&p.1))));
        Some(found)
    }
}

/// The text of the index of `db`, which holds for the stamps `st` and has the directories `extra` besides.
pub fn render(st: &str, extra: &[String], db: &Db) -> String {
    // No zeros either, which a file list may have after a power cut.
    let plain = |s: &&str| !s.contains([SEP, '\n', '\r', '\0']);
    let mut pkgs: BTreeMap<(&str, &str), Vec<&str>> = BTreeMap::new();
    for (n, v) in &db.bare {
        pkgs.entry((n, v)).or_default();
    }
    let mut lines = Vec::with_capacity(2 * db.owners.len() + db.bare.len());
    for (p, (n, v)) in &db.owners {
        let programs = pkgs.entry((n, v)).or_default();
        if [&p[..], n, v].iter().all(plain) {
            lines.push(format!("{p}{SEP}{n}{SEP}{v}\n"));
            programs.push(p);
        }
    }
    for ((n, v), mut programs) in pkgs {
        if plain(&n) && plain(&v) {
            let mut l = format!("p{}{SEP}{n}{SEP}{v}", n.to_ascii_lowercase());
            programs.sort_unstable();
            for p in programs {
                l.push(SEP);
                l += p;
            }
            lines.push(l + "\n");
        }
    }
    // By field, as `rows` compares: SEP itself sorts after a tab.
    lines.sort_unstable_by(|a, b| a.split(SEP).cmp(b.split(SEP)));
    let mut blocks: Vec<String> = Vec::new();
    for l in lines {
        match blocks.last_mut().filter(|b| b.len() < BLOCK) {
            Some(b) => *b += &l,
            None => blocks.push(l),
        }
    }
    let told =
        |b: &String| format!("{}{SEP}{}{SEP}{}", b.len(), sum(b.as_bytes()), b.split(SEP).next().unwrap_or_default());
    let guide: Vec<String> = blocks.iter().map(told).collect();
    let head = format!("{st}\n{}\n{}", extra.join(":"), guide.join(&SEP.to_string()));
    format!("{MAGIC}{SEP}{}\n{head}\n{}", sum(head.as_bytes()), blocks.concat())
}
