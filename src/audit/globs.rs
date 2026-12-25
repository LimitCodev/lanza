//! The files a machine was told not to install, which are not there by choice: pacman's `NoExtract` and dpkg's
//! `path-exclude`; and those pacman was told to leave alone, `NoUpgrade`. Container images leave their documents and translations out this way.

use crate::sys::prelude::*;

/// Patterns in the order they were written: the last that fits a path decides.
#[derive(Default)]
pub struct Globs(Vec<(Vec<u8>, bool)>);

impl Globs {
    pub fn push(&mut self, glob: &str, out: bool) {
        self.0.push((glob.trim_start_matches('/').into(), out));
    }

    pub fn fits(&self, path: &[u8]) -> bool {
        self.0.iter().rev().find(|(g, _)| fits(g, path)).is_some_and(|g| g.1)
    }
}

/// `fnmatch` without flags, as both package managers call it: `*` and `?` take a slash too.
fn fits<'a>(mut g: &'a [u8], mut s: &'a [u8]) -> bool {
    // Where to go on when what follows the last star does not fit: one byte further.
    let mut star: Option<(&'a [u8], &'a [u8])> = None;
    loop {
        if let [b'*', rest @ ..] = g {
            g = rest;
            star = Some((g, s));
            continue;
        }
        if g.is_empty() && s.is_empty() {
            return true;
        }
        if let Some((rest, one)) = one(g, s) {
            (g, s) = (rest, one);
            continue;
        }
        match star {
            Some((after, [_, further @ ..])) => {
                (g, s) = (after, further);
                star = Some((after, further));
            }
            _ => return false,
        }
    }
}

/// Matches the next byte of `s`: what is left of both.
fn one<'a>(g: &'a [u8], s: &'a [u8]) -> Option<(&'a [u8], &'a [u8])> {
    let (&c, s) = s.split_first()?;
    match g {
        [b'?', g @ ..] => Some((g, s)),
        [b'[', set @ ..] => {
            let not = matches!(set, [b'!' | b'^', ..]);
            let set = &set[usize::from(not)..];
            // A bracket right after the start is one of the set.
            let end = 1 + set.iter().skip(1).position(|&x| x == b']')?;
            let (mut i, mut has) = (0, false);
            while i < end {
                let range = i + 2 < end && set[i + 1] == b'-';
                let to = if range { set[i + 2] } else { set[i] };
                has |= (set[i]..=to).contains(&c);
                i += if range { 3 } else { 1 };
            }
            (has != not).then_some((&set[end + 1..], s))
        }
        [b'\\', x, g @ ..] | [x, g @ ..] if *x == c => Some((g, s)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_fnmatch_has_it() {
        for (g, s, want) in [
            ("usr/share/doc/*", "usr/share/doc/a/b", true),
            ("usr/share/doc/*", "usr/share/doc", false),
            ("*.la", "usr/lib/x.la", true),
            ("*.la", "usr/lib/x.lax", false),
            ("usr/*/man?/*.gz", "usr/share/man1/a.1.gz", true),
            ("a*b*c", "aXbYbZc", true),
            ("a*b*c", "aXbYbZ", false),
            ("x[a-c]y", "xby", true),
            ("x[!a-c]y", "xby", false),
            ("x[]]y", "x]y", true),
            ("x\\*y", "x*y", true),
            ("x\\*y", "xzy", false),
            ("x[ab", "x[ab", false),
            ("", "", true),
            ("*", "", true),
        ] {
            assert_eq!(fits(g.as_bytes(), s.as_bytes()), want, "{g} {s}");
        }
    }

    #[test]
    fn the_last_that_fits_decides() {
        let mut g = Globs::default();
        g.push("/usr/share/man/*", true);
        g.push("/usr/share/man/es/*", false);
        assert!(g.fits(b"usr/share/man/de/x") && !g.fits(b"usr/share/man/es/x") && !g.fits(b"usr/bin/x"));
    }
}
