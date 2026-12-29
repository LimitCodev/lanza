//! What xbps recorded of its files: size and SHA-256 of each and where each link leads, neither permissions nor owners.
//! Nothing says when a file came into its place: every one is read.

use super::{
    check::{Audit, File, Is},
    digest::{Algo, Digest, of},
    dirs::leads,
    globs::Globs,
};
use crate::pkg::db::xbps::{entries, files_of, packages, whole};
use crate::pkg::db::{XBPS_DB, file_name, list, read};
use crate::sys::prelude::*;
use crate::sys::{borrow::Cow, io::ErrorKind, path::Path};

pub fn audit(a: &mut Audit) {
    let mut text = |p: &str| match read(&a.root.join(p)) {
        Ok(t) => Some(t),
        Err(e) => {
            a.whole &= e.kind() == ErrorKind::NotFound;
            None
        }
    };
    let Some(db) = text(XBPS_DB) else { return };
    let all: Vec<_> = packages(&db).into_iter().map(|p| (text(&files_of(p.name)).unwrap_or_default(), p)).collect();
    a.whole &= whole(&db);
    a.unmoded.push("xbps");
    let left_out = left_out(a.root);
    a.split(
        &all,
        |p| p.0.len() as u64,
        |a, (t, p)| {
            // The list is told by its digest: neither one that is missing nor one that was changed passes.
            a.whole &= p.list.map_or(t.is_empty(), |sum| {
                Digest::Hex(Algo::Sha256, sum.as_bytes()).is(&of(Algo::Sha256, t.as_bytes()))
            });
            let files: Vec<File> = entries(t)
                .into_iter()
                .map(|e| {
                    let path = e.path.trim_start_matches('/').to_owned();
                    let is = match (e.part, e.sha256, &e.target) {
                        ("dirs", ..) => Is::Dir,
                        (_, _, Some(to)) => Is::Link(link(a.root, &path, to)),
                        (_, Some(sum), _) if !e.moving => Is::File(Digest::Hex(Algo::Sha256, sum.as_bytes())),
                        _ => Is::Plain,
                    };
                    let size = e.size.filter(|_| !e.moving);
                    let config = e.part == "conf_files";
                    File {
                        path: path.into_bytes().into(),
                        is,
                        mode: None,
                        owner: (None, None),
                        size,
                        powers: None,
                        config,
                    }
                })
                .collect();
            a.package((p.name, p.version), None, &files, |f| left_out.fits(f));
        },
    );
}

/// What this machine was told not to install, in `*.conf` of two directories: a file of the first takes the place of one of
/// the same name in the second.
fn left_out(root: &Path) -> Globs {
    let (mut globs, mut seen) = (Globs::default(), Vec::new());
    for d in ["etc/xbps.d", "usr/share/xbps.d"] {
        let mut all = list(&root.join(d), &mut true);
        all.sort();
        for p in all {
            let name = file_name(&p);
            if name.strip_suffix(".conf").is_none() || seen.contains(&name) {
                continue;
            }
            seen.push(name);
            for v in read(&p).unwrap_or_default().lines().filter_map(|l| l.trim().strip_prefix("noextract=")) {
                globs.push(v.strip_prefix('!').unwrap_or(v), !v.starts_with('!'));
            }
        }
    }
    globs
}

/// Where the link at `path` has to lead, as it is written there. The record tells it from the root, and most links tell it
/// from where they are: what is there is right when it comes to the same.
fn link(root: &Path, path: &str, to: &str) -> Cow<'static, [u8]> {
    let there = leads(&root.join(path));
    if from_root(path.as_bytes(), &there).is_some_and(|p| Some(p) == from_root(b"", to.as_bytes())) {
        there.into()
    } else {
        to.as_bytes().to_vec().into()
    }
}

/// The parts of the path that `to` leads to from the link `path`, by its text alone. `None` where that is not enough to know:
/// `..` after a name goes up from where that name leads.
fn from_root<'p>(path: &'p [u8], to: &'p [u8]) -> Option<Vec<&'p [u8]>> {
    let mut parts: Vec<&[u8]> = Vec::new();
    if !to.starts_with(b"/") {
        parts.extend(path.split(|&c| c == b'/'));
        parts.pop();
    }
    let mut named = false;
    for p in to.split(|&c| c == b'/').filter(|p| !p.is_empty() && *p != b".") {
        if p != b".." {
            named = true;
            parts.push(p);
        } else if named {
            return None;
        } else {
            parts.pop();
        }
    }
    Some(parts)
}
