//! What Portage recorded of its files: the MD5 of each and where each link leads, neither permissions nor owners.

use super::{
    apk::config,
    check::{Audit, File, Is},
    digest::{Algo, Digest},
    times::{Installed, written},
};
use crate::pkg::db::portage::{Entry, entry, package, packages};
use crate::sys::prelude::*;
use crate::sys::{fs, fs::Metadata, io, path::PathBuf};

pub fn audit(a: &mut Audit) {
    let (all, busy) = packages(a.root, &mut a.whole);
    a.busy |= busy;
    a.unmoded.extend((!all.is_empty()).then_some("Portage"));
    // Asked about before it is read, as pacman's are.
    let all: Vec<_> = all.into_iter().map(|d| (fs::symlink_metadata(d.join("CONTENTS")), d)).collect();
    let weigh = |p: &(io::Result<Metadata>, PathBuf)| p.0.as_ref().map_or(0, Metadata::len);
    a.split(&all, weigh, |a, (m, d)| {
        let Some((name, ver)) = package(d) else { return };
        let Ok(t) = fs::read(d.join("CONTENTS")) else {
            a.whole = false;
            return;
        };
        a.whole &= t.is_empty() || t.ends_with(b"\n");
        let mut files = Vec::new();
        for l in t.split(|&c| c == b'\n').filter(|l| !l.is_empty()) {
            let Some((path, e)) = entry(l) else {
                a.whole = false;
                continue;
            };
            let is = match e {
                // Of a directory nothing is recorded, and where `/bin` is a link to `usr/bin` packages still bring the first.
                Entry::Dir => continue,
                Entry::File(sum) => Is::File(Digest::Hex(Algo::Md5, sum)),
                Entry::Link(to) => Is::Link(to.into()),
                Entry::Other => Is::There,
            };
            let config = config(path);
            files.push(File {
                path: path.into(),
                is,
                mode: None,
                owner: (None, None),
                size: None,
                powers: None,
                config,
            });
        }
        // It gets its name after the last file is in its place. When the first was is not told.
        let installed = m.as_ref().ok().and_then(written).map(|t| Installed::just_before(t, 10));
        a.package((&name, &ver), installed, &files, |_| false);
    });
}
