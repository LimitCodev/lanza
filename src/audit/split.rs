//! An audit shared by the processors. Each package is looked at by itself, and what was found of it comes back as bytes: whoever
//! looked may have been another process (`sys/split.rs`). Added up in the order of the packages, it is what one alone finds.

use super::{Kind, Row, check::Audit};
use crate::sys::prelude::*;
use crate::sys::{cmp::Reverse, thread};

impl Audit<'_> {
    /// Runs `check` for each of `all`, with an audit of its own, and adds up what they found; the first time also what
    /// waits in `beside`. Returns how many packages each was. Those that `weigh` most go first: one with 40 000 files
    /// taken when the others are nearly done would leave one processor at work and seven idle.
    pub fn split<T: Sync>(
        &mut self,
        all: &[T],
        weigh: impl Fn(&T) -> u64,
        check: impl Fn(&mut Self, &T) + Sync,
    ) -> Vec<usize> {
        self.share(&all.iter().map(weigh).collect::<Vec<_>>(), &|a, i| check(a, &all[i]))
    }

    /// The same for each number of `0..weights.len()`; apart, for there to be one of it in the program.
    fn share(&mut self, weights: &[u64], check: &(dyn Fn(&mut Self, usize) + Sync)) -> Vec<usize> {
        if weights.is_empty() {
            return Vec::new();
        }
        let mut order: Vec<usize> = (0..weights.len()).collect();
        order.sort_unstable_by_key(|&i| Reverse(weights[i]));
        let beside = self.beside.take();
        let first = usize::from(beside.is_some());
        let found = thread::split(first + order.len(), &|job| {
            let mut a = self.like();
            match beside {
                Some(b) if job == 0 => b(&mut a),
                _ => check(&mut a, order[job - first]),
            }
            a.pack()
        });
        let mut job = vec![0; order.len()];
        order.iter().enumerate().for_each(|(at, &i)| job[i] = first + at);
        found.iter().take(first).for_each(|f| _ = self.add(f));
        job.into_iter().map(|j| self.add(&found[j])).collect()
    }

    fn counts(&mut self) -> [&mut usize; 7] {
        [
            &mut self.packages,
            &mut self.files,
            &mut self.compared,
            &mut self.vouched,
            &mut self.unknown,
            &mut self.unknown_files,
            &mut self.dpkg,
        ]
    }

    /// Everything that was found, as `add` reads it.
    pub fn pack(mut self) -> Vec<u8> {
        let rest = [usize::from(self.whole), usize::from(self.busy), self.undigested.len(), self.rows.len()];
        let mut o: Vec<u8> = self.counts().map(|n| *n).iter().chain(&rest).flat_map(|n| n.to_ne_bytes()).collect();
        for t in &self.undigested {
            text(&mut o, t);
        }
        for r in &self.rows {
            number(&mut o, r.kind as usize);
            number(&mut o, usize::from(r.package.is_some()));
            let (name, version) = r.package.as_ref().map_or(("", ""), |p| (&p.0, &p.1));
            for t in [&r.path, name, version, &r.note] {
                text(&mut o, t);
            }
        }
        o
    }

    /// Adds what `pack` wrote, and returns how many packages it was of.
    pub fn add(&mut self, mut b: &[u8]) -> usize {
        let before = self.packages;
        if self.read(&mut b).is_none() {
            // It cannot be, and an answer without it is not whole.
            self.whole = false;
        }
        self.packages - before
    }

    fn read(&mut self, b: &mut &[u8]) -> Option<()> {
        for n in self.counts() {
            *n += next(b)?;
        }
        self.whole &= next(b)? == 1;
        self.busy |= next(b)? == 1;
        let (undigested, rows) = (next(b)?, next(b)?);
        for _ in 0..undigested {
            self.undigested.push(words(b)?);
        }
        for _ in 0..rows {
            let (kind, owned) = (Kind::ALL.get(next(b)?)?.0, next(b)? == 1);
            let (path, name, version, note) = (words(b)?, words(b)?, words(b)?, words(b)?);
            self.rows.push(Row { kind, path, package: owned.then_some((name, version)), note });
        }
        Some(())
    }
}

fn number(o: &mut Vec<u8>, n: usize) {
    o.extend(n.to_ne_bytes());
}

fn text(o: &mut Vec<u8>, t: &str) {
    number(o, t.len());
    o.extend(t.as_bytes());
}

fn next(b: &mut &[u8]) -> Option<usize> {
    let (n, rest) = b.split_first_chunk()?;
    *b = rest;
    Some(usize::from_ne_bytes(*n))
}

fn words(b: &mut &[u8]) -> Option<String> {
    let n = next(b)?;
    let (t, rest) = b.split_at_checked(n)?;
    *b = rest;
    String::from_utf8(t.into()).ok()
}
