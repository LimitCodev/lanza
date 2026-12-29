//! `/etc/ld.so.cache`, where glibc's loader finds the libraries of the system: ldconfig's list of their names, in an order of its
//! own, each with its path. Searched as the loader does it, so that a list it cannot use finds nothing here either.
//!
//! A desktop's has 170 KB, and bringing that into a new process costs as much as reading five libraries. All but some thirty of its 3100 are
//! in one directory under their own names: that directory and the others, 3 KB, are kept in `lsinstalled/libs`.

use crate::sys::prelude::*;
use crate::sys::{
    cmp::Ordering,
    collections::{BTreeMap, HashSet},
    fmt::Write as _,
    fs,
    path::Path,
};
use crate::{cache, cmds};
use core::iter::Peekable;

const LIST: &str = "/etc/ld.so.cache";
const MAX: u64 = 64 << 20;
const KEPT: &str = "lsinstalled/libs";
const FORM: &str = "lsinstalled-libs 1";
/// One of a container has less than this, and is read each time.
const LARGE: u64 = 1 << 15;
/// The most that are elsewhere: they are looked through one by one.
const FEW: usize = 256;
/// The list as it was before 2000, which may still go before the one in use.
const OLD: &[u8] = b"ld.so-1.7.0\0";
const NEW: &[u8] = b"glibc-ld.so.cache1.1";
/// The bytes before the first library, and of each.
const HEAD: usize = 48;
const EACH: usize = 24;

/// A path, and whether it is for some processors only.
type Place = (String, bool);

#[cfg_attr(test, derive(Debug, PartialEq))]
pub enum Cache {
    /// The list, from where its own offsets count.
    Whole(Vec<u8>),
    /// The directory of nearly all, and the names that are elsewhere, or there and elsewhere.
    Short(String, Vec<(String, Place)>),
}

impl Cache {
    /// Without one the loader does with its directories; `None` when what is there cannot be read.
    pub fn read() -> Option<Self> {
        let list = Path::new(LIST);
        let large = |m: &fs::Metadata| m.len() > LARGE;
        let stamp = fs::metadata(list).ok().filter(large).map(|m| cache::stamp_of(&m));
        if let Some(stamp) = &stamp
            && let Some(kept) = cache::load(KEPT).and_then(|t| Self::kept(&t, stamp))
        {
            return Some(kept);
        }
        let began = cache::now();
        let now = cache::stamp(list);
        let whole = match cache::try_bytes(list, MAX) {
            Ok(b) => Self::new(b)?,
            Err(e) => return cmds::nowhere(&e).then(|| Cache::Whole(Vec::new())),
        };
        // Kept or not, the same is looked through.
        let Some(short) = stamp.and_then(|_| whole.short()) else { return Some(whole) };
        if !cache::fresh(&now, began)
            && let Some(text) = short.text(&now)
        {
            cache::save(KEPT, text.as_bytes());
        }
        Some(short)
    }

    fn new(mut b: Vec<u8>) -> Option<Self> {
        if b.starts_with(OLD) {
            let old = 16 + 12 * number(&b, 12)? as usize;
            b.drain(..old.next_multiple_of(8).min(b.len()));
        }
        let whole = b.starts_with(NEW) && b.len() >= HEAD + EACH * number(&b, 20)? as usize;
        whole.then_some(Cache::Whole(b))
    }

    /// The paths of the library `name`, in the order of the list.
    pub fn find(&self, name: &str) -> Vec<Place> {
        let b = match self {
            Cache::Whole(b) => b,
            Cache::Short(dir, others) => {
                let found: Vec<_> = others.iter().filter(|o| o.0 == name).map(|o| o.1.clone()).collect();
                // One that is in no list is looked for in that directory all the same.
                return if found.is_empty() { vec![(format!("{dir}/{name}"), false)] } else { found };
            }
        };
        let order = |i| compare(name.as_bytes(), text(b, HEAD + i * EACH + 4));
        let count = count(b);
        let (mut low, mut high) = (0, count);
        while low < high {
            let middle = usize::midpoint(low, high);
            // The last name goes first.
            if order(middle) == Ordering::Less { low = middle + 1 } else { high = middle }
        }
        (low..count).take_while(|&i| order(i) == Ordering::Equal).filter_map(|i| Some(entry(b, i)?.1)).collect()
    }

    /// The directory where most are, and the others.
    fn short(&self) -> Option<Self> {
        let Cache::Whole(b) = self else { return None };
        let all: Vec<_> = (0..count(b)).map(|i| entry(b, i)).collect::<Option<_>>()?;
        let mut dirs: BTreeMap<&str, usize> = BTreeMap::new();
        for (_, (path, _)) in &all {
            *dirs.entry(path.rsplit_once('/')?.0).or_default() += 1;
        }
        let dir = dirs.into_iter().max_by_key(|d| d.1)?.0.to_owned();
        let own = |(name, (path, some)): &(String, Place)| {
            !some && path.strip_prefix(&dir[..]).and_then(|p| p.strip_prefix('/')) == Some(name)
        };
        let others: HashSet<String> = all.iter().filter(|l| !own(l)).map(|l| l.0.clone()).collect();
        let others: Vec<_> = all.into_iter().filter(|l| others.contains(&l.0)).collect();
        (others.len() <= FEW).then_some(Cache::Short(dir, others))
    }

    /// The short one as it is kept, under the `stamp` of the list; not when a name would break a line.
    fn text(&self, stamp: &str) -> Option<String> {
        let Cache::Short(dir, others) = self else { return None };
        let mut t = format!("{FORM} {stamp}\n{dir}\n");
        for (name, (path, some)) in others {
            let _ = writeln!(t, "{}\t{name}\t{path}", if *some { "some" } else { "all" });
        }
        t += "end\n";
        (t.lines().count() == others.len() + 3 && t.matches('\t').count() == 2 * others.len()).then_some(t)
    }

    fn kept(t: &str, stamp: &str) -> Option<Self> {
        let t =
            t.strip_prefix(FORM)?.strip_prefix(' ')?.strip_prefix(stamp)?.strip_prefix('\n')?.strip_suffix("end\n")?;
        let (dir, others) = t.split_once('\n')?;
        let line = |l: &str| {
            let (who, rest) = l.split_once('\t')?;
            let (name, path) = rest.split_once('\t')?;
            Some((name.into(), (path.into(), who == "some")))
        };
        Some(Cache::Short(dir.into(), others.lines().map(line).collect::<Option<_>>()?))
    }
}

fn count(b: &[u8]) -> usize {
    number(b, 20).unwrap_or(0) as usize
}

/// The name of the library that is `i` in the list, and its place.
fn entry(b: &[u8], i: usize) -> Option<(String, Place)> {
    let at = HEAD + i * EACH;
    let whole = |at| {
        let t = text(b, at);
        Some(str::from_utf8(&t[..t.iter().position(|&c| c == 0)?]).ok()?.to_owned())
    };
    Some((whole(at + 4)?, (whole(at + 8)?, number(b, at + 16)? != 0 || number(b, at + 20)? != 0)))
}

/// What starts where the number at `at` says.
fn text(b: &[u8], at: usize) -> &[u8] {
    number(b, at).and_then(|at| b.get(at as usize..)).unwrap_or_default()
}

fn number(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*b.get(at..)?.first_chunk()?))
}

/// `_dl_cache_libcmp`: numbers by their value and after everything else. Both end at a NUL or where they end.
fn compare(a: &[u8], b: &[u8]) -> Ordering {
    let (mut a, mut b) = (a.iter().copied().peekable(), b.iter().copied().peekable());
    loop {
        let (x, y) = (a.peek().map_or(0, |c| *c), b.peek().map_or(0, |c| *c));
        match (x.is_ascii_digit(), y.is_ascii_digit()) {
            (true, false) => return Ordering::Greater,
            (false, true) => return Ordering::Less,
            (false, false) if x != y || x == 0 => return x.cmp(&y),
            (false, false) => _ = (a.next(), b.next()),
            (true, true) => {
                let (x, y) = (value(&mut a), value(&mut b));
                if x != y {
                    return x.cmp(&y);
                }
            }
        }
    }
}

/// The number that comes next. One too large for an `int` goes round, as it does there.
fn value(s: &mut Peekable<impl Iterator<Item = u8>>) -> i32 {
    let mut n = 0i32;
    while let Some(d) = s.next_if(u8::is_ascii_digit) {
        n = n.wrapping_mul(10).wrapping_add(i32::from(d - b'0'));
    }
    n
}

#[cfg(test)]
mod tests;
