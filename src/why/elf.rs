//! What a program or a library says of itself to whoever loads it: its loader, the libraries it needs, the name it goes by and the
//! versions of its symbols. Read from a few places of the file, which may be a gigabyte. Whoever made it could write anything there:
//! what makes no sense, or is more than any real one has, is `None`.

use crate::sys::prelude::*;
use crate::sys::{fs, os::unix::fs::FileExt as _};

/// What is read at once: nearly always all the headers, or all the names, and the versions with them.
const WINDOW: usize = 4096;
const WINDOWS: usize = 256;
/// The most libraries that it may need itself.
const MANY: usize = 4096;
/// The most bytes of names and versions of one file, and of one name: ten times the most known.
const LEFT: usize = 1 << 18;
const TEXT: usize = 1 << 16;

const LOAD: u64 = 1;
const DYNAMIC: u64 = 2;
const INTERP: u64 = 3;
/// Of a version that a library may lack: the loader only warns.
const WEAK: u64 = 2;
/// Not to look where all others are looked for.
const NODEFLIB: u64 = 0x800;

pub struct Elf<'a> {
    file: &'a fs::File,
    /// What was read, and where in the file each piece starts.
    read: Vec<(u64, Vec<u8>)>,
    /// How many more bytes of names and versions it may have.
    left: usize,
    pub wide: bool,
    pub big: bool,
    pub machine: u64,
    /// 3 is what can be loaded anywhere, as a library is.
    pub kind: u64,
    /// Kind, place in the file, address and length in the file of each.
    segments: Vec<[u64; 4]>,
}

/// What a file asks of its loader.
#[derive(Default)]
pub struct Needs {
    pub libraries: Vec<String>,
    /// What others call it, whatever its file is called.
    pub name: Option<String>,
    /// Where to look for `libraries`; when `handed_on` (RPATH, and not RUNPATH), also for those of its libraries.
    pub dirs: Option<String>,
    pub handed_on: bool,
    /// It asks for a search that is not the usual one.
    pub odd: bool,
    /// The sums of the versions its symbols have; `None` when they have none.
    pub has: Option<Vec<u64>>,
    /// Those it does not start without, by library.
    pub wants: Vec<(String, Vec<Version>)>,
}

/// A symbol version: the sum of its name, by which the loader looks for it, and where in the file the name is.
pub struct Version {
    pub sum: u64,
    pub name: u64,
}

impl<'a> Elf<'a> {
    pub fn new(file: &'a fs::File) -> Option<Self> {
        let (read, segments) = (Vec::new(), Vec::new());
        let mut e = Elf { file, read, left: LEFT, wide: false, big: false, machine: 0, kind: 0, segments };
        let h = e.at(0, 6)?;
        if !h.starts_with(super::ELF) {
            return None;
        }
        (e.wide, e.big) = (h[4] == 2, h[5] == 2);
        // Its header, whole.
        e.at(0, if e.wide { 64 } else { 52 })?;
        [e.kind, e.machine] = e.numbers(16, [2, 2])?;
        Some(e)
    }

    /// Finds its segments: nothing else can be asked before.
    pub fn segments(&mut self) -> Option<()> {
        let ([off], [size, count]) = if self.wide {
            (self.numbers(32, [8])?, self.numbers(54, [2, 2])?)
        } else {
            (self.numbers(28, [4])?, self.numbers(42, [2, 2])?)
        };
        if size != if self.wide { 56 } else { 32 } || count == 0 {
            return None;
        }
        for i in 0..count {
            let at = off.checked_add(i * size)?;
            let segment = if self.wide {
                let [kind, _, off, address, _, len] = self.numbers(at, [4, 4, 8, 8, 8, 8])?;
                [kind, off, address, len]
            } else {
                let [kind, off, address, _, len] = self.numbers(at, [4; 5])?;
                [kind, off, address, len]
            };
            self.segments.push(segment);
        }
        Some(())
    }

    /// Whether nothing in it can be started, of a file that names no loader: it can be loaded anywhere, and starts nowhere. Some libraries
    /// say a word when they are started (`libc.so.6`), and programs without a loader have a start too (`ldconfig`).
    pub fn library(&mut self) -> bool {
        let size = if self.wide { 8 } else { 4 };
        self.kind == 3 && self.numbers(24, [size]) == Some([0])
    }

    /// The path of its loader, when it names one that the kernel takes; an error when the file ends before.
    pub fn loader(&mut self) -> Result<Option<String>, ()> {
        let Some(&[_, off, _, len]) = self.segments.iter().find(|s| s[0] == INTERP) else { return Ok(None) };
        // The kernel's own limit is PATH_MAX.
        let Some(len) = usize::try_from(len).ok().filter(|l| (2..=4096).contains(l)) else { return Ok(None) };
        let b = self.at(off, len).ok_or(())?;
        Ok(b.split(|&c| c == 0).next().and_then(|p| Some(str::from_utf8(p).ok()?.into())))
    }

    pub fn needs(&mut self) -> Option<Needs> {
        let mut n = Needs::default();
        let Some(&[_, off, _, len]) = self.segments.iter().find(|s| s[0] == DYNAMIC) else { return Some(n) };
        let word: usize = if self.wide { 8 } else { 4 };
        let (mut libraries, mut one) = (Vec::new(), [None; 6]);
        let size = 2 * word as u64;
        for i in 0..len / size {
            let [tag, value] = self.numbers(off.checked_add(i * size)?, [word; 2])?;
            match tag {
                0 => break,
                1 if libraries.len() < MANY => libraries.push(value),
                1 => return None,
                5 => one[0] = Some(value),
                14 => one[1] = Some(value),
                15 => one[2] = Some(value),
                29 => one[3] = Some(value),
                0x6fff_fffc => one[4] = Some(value),
                0x6fff_fffe => one[5] = Some(value),
                0x6fff_fffb => n.odd |= value & NODEFLIB != 0,
                // Another library before it, in its place or asked where they are.
                0x7fff_fffd | 0x7fff_ffff | 0x6fff_fefb | 0x6fff_fefc => n.odd = true,
                _ => {}
            }
        }
        let [texts, name, rpath, runpath, has, wants] = one;
        let dirs = runpath.or(rpath);
        n.handed_on = runpath.is_none();
        // One that asks for nothing may have no texts either.
        let Some(texts) = texts else { return (libraries.is_empty() && dirs.is_none()).then_some(n) };
        let texts = self.place(texts)?;
        // The names are nearly always together, away from those of the symbols: from the first on, all come at once.
        let first = libraries.iter().chain(&name).chain(&dirs).min().map_or(0, |t| *t);
        self.at(texts.checked_add(first)?, 1)?;
        for l in libraries {
            n.libraries.push(self.name(texts, l)?);
        }
        if let Some(t) = name {
            n.name = Some(self.name(texts, t)?);
        }
        if let Some(t) = dirs {
            n.dirs = Some(self.name(texts, t)?);
        }
        if let Some(at) = has {
            // `struct Verdef`: form, flags, number, how many names, sum, where the names are, and the next one.
            let all = self.chain(self.place(at)?, [2, 2, 2, 2, 4, 4, 4])?;
            n.has = all.iter().all(|(_, d)| d[0] == 1).then(|| Some(all.iter().map(|(_, d)| d[4]).collect()))?;
        }
        if let Some(at) = wants {
            // `struct Verneed`: form, how many versions, library, where the versions are, and the next one.
            for (at, [form, _, library, first, _]) in self.chain(self.place(at)?, [2, 2, 4, 4, 4])? {
                let library = (form == 1).then_some(library)?;
                // `struct Vernaux`: sum, flags, number, name, and the next one.
                let versions = self.chain(at.checked_add(first)?, [4, 2, 2, 4, 4])?.into_iter().map(|(_, v)| v);
                let must = versions.filter(|v| v[1] & WEAK == 0);
                let versions = must.map(|v| Some(Version { sum: v[0], name: texts.checked_add(v[3])? }));
                n.wants.push((self.name(texts, library)?, versions.collect::<Option<_>>()?));
            }
        }
        Some(n)
    }

    /// The text at `at`, up to its NUL.
    pub fn text(&mut self, at: u64) -> Option<String> {
        let end = |b: &[u8]| b.iter().position(|&c| c == 0);
        self.at(at, 1)?;
        let mut len = end(self.from(at)?);
        if len.is_none() {
            // It goes on after what was read.
            self.load(at, self.left.min(TEXT))?;
            len = end(self.from(at)?);
        }
        self.left = self.left.checked_sub(len? + 1)?;
        String::from_utf8(self.from(at)?.get(..len?)?.into()).ok()
    }

    fn name(&mut self, texts: u64, at: u64) -> Option<String> {
        self.text(texts.checked_add(at)?)
    }

    /// Where in the file is what the loader finds at `address`.
    fn place(&self, address: u64) -> Option<u64> {
        let holds = |s: &&[u64; 4]| s[0] == LOAD && address.checked_sub(s[2]).is_some_and(|d| d < s[3]);
        let s = self.segments.iter().find(holds)?;
        s[1].checked_add(address - s[2])
    }

    /// The records from `at` on, each of numbers of these `sizes`, of which the last says how far the next one is, or 0.
    fn chain<const N: usize>(&mut self, mut at: u64, sizes: [usize; N]) -> Option<Vec<(u64, [u64; N])>> {
        let mut all = Vec::new();
        loop {
            self.left = self.left.checked_sub(size_of::<[u64; N]>())?;
            let r = self.numbers(at, sizes)?;
            all.push((at, r));
            if r[N - 1] == 0 {
                return Some(all);
            }
            at = at.checked_add(r[N - 1])?;
        }
    }

    /// The numbers at `at`, one after another, each of so many bytes.
    fn numbers<const N: usize>(&mut self, at: u64, sizes: [usize; N]) -> Option<[u64; N]> {
        let big = self.big;
        let mut b = self.at(at, sizes.iter().sum())?;
        Some(sizes.map(|n| {
            let (x, rest) = b.split_at(n);
            b = rest;
            let add = |a: u64, x: &u8| a << 8 | u64::from(*x);
            if big { x.iter().fold(0, add) } else { x.iter().rev().fold(0, add) }
        }))
    }

    /// The `len` bytes at `at`; `None` when the file ends before.
    fn at(&mut self, at: u64, len: usize) -> Option<&[u8]> {
        if self.from(at).is_none_or(|b| b.len() < len) {
            self.load(at, len)?;
        }
        self.from(at)?.get(..len)
    }

    /// What was read last of the file from `at` on.
    fn from(&self, at: u64) -> Option<&[u8]> {
        self.read.iter().rev().find_map(|(start, b)| {
            let from = usize::try_from(at.checked_sub(*start)?).ok()?;
            b.get(from..).filter(|b| !b.is_empty())
        })
    }

    fn load(&mut self, at: u64, len: usize) -> Option<()> {
        let mut b = vec![0; len.max(WINDOW)];
        let n = self.file.read_at(&mut b, at).ok().filter(|_| self.read.len() < WINDOWS)?;
        b.truncate(n);
        self.read.push((at, b));
        Some(())
    }
}
