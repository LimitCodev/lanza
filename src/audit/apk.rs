//! What apk recorded of its files: the SHA-1 of each, permissions and owner. All packages share one file, which says
//! nothing of when each was installed: every file is read. Alpine's are few and small.

use super::{
    check::{Audit, File, Is},
    digest::{Algo, Digest},
};
use crate::pkg::db::APK;
use crate::sys::prelude::*;
use crate::sys::{fs, io};

/// The permissions apk leaves out, being the usual ones.
const FILE: (u32, u32, u32) = (0, 0, 0o644);
const DIR: (u32, u32, u32) = (0, 0, 0o755);

pub fn audit(a: &mut Audit) {
    for p in APK {
        match fs::read(a.root.join(p)) {
            Ok(t) => {
                // One of no length is what a power cut leaves.
                a.whole &= !t.is_empty();
                let lines: Vec<&[u8]> = t.split(|&c| c == b'\n').collect();
                let mut stanzas: Vec<&[&[u8]]> = lines.split(|l| l.is_empty()).collect();
                // What no empty line ends was cut short.
                stanzas.pop();
                a.split(&stanzas, |s| s.len() as u64, |a, s| package(a, s));
                return;
            }
            Err(e) => a.whole &= e.kind() == io::ErrorKind::NotFound,
        }
    }
}

/// `uid:gid:mode`, and a digest of extended attributes at times.
fn access(v: &[u8]) -> Option<(u32, u32, u32)> {
    let mut f = str::from_utf8(v).ok()?.split(':');
    Some((f.next()?.parse().ok()?, f.next()?.parse().ok()?, u32::from_str_radix(f.next()?, 8).ok()?))
}

/// apk and Portage leave what is under `etc` as the machine's owner edited it. Start scripts are programs all the same.
pub fn config(p: &[u8]) -> bool {
    p.starts_with(b"etc/") && !p.starts_with(b"etc/init.d/")
}

/// Checks one package from its lines: a letter, a colon and a value.
fn package(a: &mut Audit, lines: &[&[u8]]) {
    let (mut name, mut ver, mut dir) = (&b""[..], &b""[..], &b""[..]);
    // apk 3 says when its digests are the start of a SHA-256: they are written as those of SHA-1.
    let new = lines.iter().any(|l| l.strip_prefix(b"f:").is_some_and(|f| f.contains(&b'S')));
    let mut files: Vec<File> = Vec::new();
    let file = |path: Vec<u8>, is, (u, g, mode)| {
        let config = config(&path);
        File { path: path.into(), is, mode: Some(mode), owner: (Some(u), Some(g)), size: None, powers: None, config }
    };
    for l in lines {
        let Some((k, v)) = l.split_at_checked(2) else { continue };
        match k {
            b"P:" => name = v,
            b"V:" => ver = v,
            b"F:" => {
                dir = v;
                if !v.is_empty() {
                    files.push(file(v.into(), Is::Dir, DIR));
                }
            }
            b"R:" => {
                let path = if dir.is_empty() { v.into() } else { [dir, b"/", v].concat() };
                files.push(file(path, Is::Plain, FILE));
            }
            b"a:" | b"M:" => {
                if let Some((f, (u, g, m))) = files.last_mut().zip(access(v)) {
                    (f.owner, f.mode) = ((Some(u), Some(g)), Some(m));
                }
            }
            b"Z:" => {
                let digest = match v.split_at_checked(2) {
                    Some((b"Q1", d)) => Digest::Base64(if new { Algo::Sha256 } else { Algo::Sha1 }, d),
                    Some((b"Q2", d)) => Digest::Base64(Algo::Sha256, d),
                    _ => continue,
                };
                if let Some(f) = files.last_mut() {
                    f.is = Is::Either(digest);
                }
            }
            _ => {}
        }
    }
    if !name.is_empty() {
        let (name, ver) = (String::from_utf8_lossy(name), String::from_utf8_lossy(ver));
        a.package((&name, &ver), None, &files, |_| false);
    }
}
