//! What pacman recorded of its files: the `mtree` of each package, with type, permissions, owner, size and SHA-256.

use super::{
    check::{Audit, File, Is},
    digest::{Algo, Digest},
    globs::Globs,
    inflate::gunzip,
    times::{Installed, changed, written},
};
use crate::pkg::db::{self, PACMAN};
use crate::sys::prelude::*;
use crate::sys::{
    borrow::Cow,
    fs::{self, Metadata},
    io,
    path::{Path, PathBuf},
};

pub fn audit(a: &mut Audit) {
    a.busy |= a.root.join("var/lib/pacman/db.lck").exists();
    let conf = settings(a.root);
    let (left_out, kept) = (globs(&conf, "NoExtract"), globs(&conf, "NoUpgrade"));
    let all = db::list(&a.root.join(PACMAN), &mut a.whole).into_iter();
    // Asked about before it is read: one written again meanwhile is newer than what is said of it here.
    let all: Vec<_> = all.map(|e| (fs::symlink_metadata(e.join("mtree")), e)).collect();
    let weigh = |p: &(io::Result<Metadata>, PathBuf)| p.0.as_ref().map_or(0, Metadata::len);
    a.split(&all, weigh, |a, (mtree, e)| {
        let d = db::file_name(e);
        let Some((name, ver)) = db::pacman_name(&d) else { return };
        let list = e.join("files");
        // A package made without one, long ago, has nothing to compare with.
        let Some(t) = fs::read(e.join("mtree")).ok().and_then(|z| gunzip(&z)) else {
            a.whole = false;
            return;
        };
        // `mtree` is written before the first file, `files` after the last, and neither again: `pacman -D` rewrites `desc`.
        let from = mtree.as_ref().ok().map(changed);
        let to = fs::symlink_metadata(&list).ok().and_then(|m| written(&m));
        let installed = from.zip(to).and_then(|(from, to)| Installed::new(from, to));
        let config = backup(&list, &mut a.whole);
        let mut files = files(&t);
        for f in &mut files {
            f.config = config.iter().any(|c| *c == *f.path) || kept.fits(&f.path);
        }
        a.package((name, &ver), installed, &files, |p| left_out.fits(p));
    });
}

/// The files of `%BACKUP%`, meant to be edited: a path, a tab and a digest on each line. The last part of the file, after
/// the names of all the files.
fn backup(list: &Path, whole: &mut bool) -> Vec<Vec<u8>> {
    let t = fs::read(list).unwrap_or_else(|_| {
        *whole = false;
        Vec::new()
    });
    let mut lines: Vec<&[u8]> =
        t.rsplit(|&c| c == b'\n').skip_while(|l| l.is_empty()).take_while(|l| !l.is_empty()).collect();
    if lines.pop() != Some(b"%BACKUP%") {
        return Vec::new();
    }
    lines.iter().filter_map(|l| Some(l.split(|&c| c == b'\t').next()?.into())).collect()
}

/// The most that one file of settings, and all of them, may take: some take a few kilobytes.
const CONF: u64 = 1 << 20;

/// `pacman.conf`, and the files it names.
/// shortcut: neither patterns nor files named by those, until someone keeps `NoExtract` there: it is told as gone.
fn settings(root: &Path) -> String {
    let read =
        |p: &str| crate::cache::bytes(&root.join(p), CONF).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
    let mut t = read("etc/pacman.conf");
    let more: Vec<String> = words(&t, "Include").map(str::to_owned).collect();
    for p in more {
        // One file named a million times is no more than this either. What is left out can only have more told.
        if t.len() as u64 > CONF {
            break;
        }
        t += "\n";
        t += &read(p.trim_start_matches('/'));
    }
    t
}

/// The words after `key =`.
fn words<'t>(conf: &'t str, key: &str) -> impl Iterator<Item = &'t str> {
    conf.lines()
        .filter_map(move |l| Some(l.split_once('=').filter(|l| l.0.trim() == key)?.1.split_whitespace()))
        .flatten()
}

fn globs(conf: &str, key: &str) -> Globs {
    let mut g = Globs::default();
    words(conf, key).for_each(|w| match w.strip_prefix('!') {
        Some(w) => g.push(w, false),
        None => g.push(w, true),
    });
    g
}

/// A path as `mtree` writes it, with `\ooo` for the bytes that would break a line.
fn unescape(p: &[u8]) -> Cow<'_, [u8]> {
    if !p.contains(&b'\\') {
        return p.into();
    }
    let mut o = Vec::with_capacity(p.len());
    let mut i = 0;
    while i < p.len() {
        let octal = p.get(i + 1..i + 4).filter(|d| p[i] == b'\\' && d.iter().all(|c| matches!(c, b'0'..=b'7')));
        o.push(octal.map_or(p[i], |d| d.iter().fold(0, |n: u8, c| n.wrapping_mul(8).wrapping_add(c - b'0'))));
        i += if octal.is_some() { 4 } else { 1 };
    }
    o.into()
}

/// The keywords of a line, or of the `/set` lines before it.
#[derive(Clone, Copy, Default)]
struct Fields<'a> {
    kind: &'a [u8],
    mode: Option<u32>,
    uid: Option<u32>,
    gid: Option<u32>,
    size: Option<u64>,
    digest: Option<Digest<'a>>,
    link: &'a [u8],
}

impl<'a> Fields<'a> {
    fn read(&mut self, words: impl Iterator<Item = &'a [u8]>) {
        for w in words {
            let Some(at) = w.iter().position(|&c| c == b'=') else { continue };
            let (k, v) = (&w[..at], &w[at + 1..]);
            let number = |base| u32::from_str_radix(str::from_utf8(v).ok()?, base).ok();
            match k {
                b"type" => self.kind = v,
                b"mode" => self.mode = number(8),
                b"uid" => self.uid = number(10),
                b"gid" => self.gid = number(10),
                b"size" => self.size = str::from_utf8(v).ok().and_then(|v| v.parse().ok()),
                b"sha256digest" => self.digest = Some(Digest::Hex(Algo::Sha256, v)),
                b"md5digest" if self.digest.is_none() => self.digest = Some(Digest::Hex(Algo::Md5, v)),
                b"link" => self.link = v,
                _ => {}
            }
        }
    }
}

fn files(t: &[u8]) -> Vec<File<'_>> {
    let (mut set, mut out) = (Fields::default(), Vec::new());
    for l in t.split(|&c| c == b'\n') {
        let mut words = l.split(|&c| c == b' ').filter(|w| !w.is_empty());
        let Some(p) = words.next() else { continue };
        if p == b"/set" {
            set.read(words);
            continue;
        }
        // The package's own notes (`.PKGINFO`) are at the top and not installed.
        let Some(p) = p.strip_prefix(b"./").filter(|p| !p.starts_with(b".") || p.contains(&b'/')) else { continue };
        let mut f = set;
        f.read(words);
        let is = match (f.kind, f.digest) {
            (b"dir", _) => Is::Dir,
            (b"link", _) => Is::Link(unescape(f.link)),
            (b"file", Some(d)) => Is::File(d),
            _ => Is::There,
        };
        out.push(File {
            path: unescape(p),
            is,
            mode: f.mode,
            owner: (f.uid, f.gid),
            size: f.size,
            powers: None,
            config: false,
        });
    }
    out
}
