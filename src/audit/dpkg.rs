//! What dpkg recorded of its files: an MD5 of each, configuration apart, and for the rest only that it was there. Not
//! their permissions, nor where a link leads.

use super::{
    check::{Audit, File, Is},
    digest::{Algo, Digest},
    globs::Globs,
    times::{Installed, written},
};
use crate::pkg::db::{self, DPKG_DIVERSIONS, DPKG_EACH, DPKG_INFO, DPKG_STATUS, DPKG_UPDATES};
use crate::sys::prelude::*;
use crate::sys::{
    collections::{BTreeMap, HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
};

pub fn audit(a: &mut Audit) {
    let text = |a: &mut Audit, p: &str| {
        db::read(&a.root.join(p)).unwrap_or_else(|e| {
            a.whole &= e.kind() == io::ErrorKind::NotFound;
            String::new()
        })
    };
    let status = text(a, DPKG_STATUS);
    let mut lists = db::list(&a.root.join(DPKG_INFO), &mut a.whole);
    lists.retain(|p| p.extension().is_some_and(|x| x == "list"));
    if status.is_empty() {
        // Lost, when there are lists: a power cut leaves files of no length.
        a.whole &= lists.is_empty() && !a.root.join(DPKG_STATUS).exists();
        return;
    }
    a.busy |= !db::list(&a.root.join(DPKG_UPDATES), &mut a.whole).is_empty();
    let mut vers = BTreeMap::new();
    db::stanzas(&status, &mut vers);
    let (edited, sizes) = recorded(&status);
    let moved = text(a, DPKG_DIVERSIONS);
    let moved = db::diversions(&moved);
    let globs = excluded(a.root);
    let of = |e: PathBuf| {
        let stem = e.file_stem()?.to_string_lossy().into_owned();
        let name = stem.split(':').next().unwrap_or(&stem).to_owned();
        let (key, ver) = vers.get_key_value(&*stem).or_else(|| vers.get_key_value(&name))?;
        Some((e, name, key, ver))
    };
    let all: Vec<_> = lists.into_iter().filter_map(of).collect();
    let weigh = |p: &(_, _, &String, _)| sizes.get(p.2).copied().unwrap_or(0);
    let counted = a.split(&all, weigh, |a, (e, name, key, ver)| {
        // One without files names the root: an empty one was lost.
        let list = fs::read(e).unwrap_or_default();
        if list.is_empty() {
            return;
        }
        a.dpkg += 1;
        let sums = fs::read(e.with_extension("md5sums"));
        a.whole &= sums.as_ref().err().is_none_or(|e| e.kind() == io::ErrorKind::NotFound);
        let sums = sums.unwrap_or_default();
        let config: Vec<Sum> = edited.iter().filter(|(k, _)| k == *key).map(|c| c.1).collect();
        let all = sums.split(|&c| c == b'\n').filter_map(sum).chain(config.iter().copied());
        let of: HashMap<&[u8], &[u8]> = all.collect();
        let paths: Vec<&[u8]> = list.split(|&c| c == b'\n').collect();
        // Not said to be directories, but what comes after one is in it: nothing is recorded of them.
        let dir = |p: &[u8], next: &[u8]| next.strip_prefix(p).is_some_and(|n| n.starts_with(b"/"));
        let files: Vec<File> = paths
            .iter()
            .enumerate()
            .filter(|(i, p)| !paths.get(i + 1).is_some_and(|n| dir(p, n)))
            .map(|(_, p)| *p)
            .filter_map(|p| Some((p, p.strip_prefix(b"/")?)))
            .filter(|(_, p)| !p.is_empty() && *p != b".")
            .map(|(full, p)| {
                let is = of.get(p).map_or(Is::There, |d| Is::File(Digest::Hex(Algo::Md5, d)));
                let aside = str::from_utf8(full).ok().and_then(|f| moved.get(f)).filter(|(_, by)| by != name);
                let path = aside.map_or(p, |(to, _)| to.trim_start_matches('/').as_bytes());
                // Asked by the name it was brought with.
                let config = config.iter().any(|c| c.0 == p);
                File { path: path.into(), is, mode: None, owner: (None, None), size: None, powers: None, config }
            })
            .collect();
        // Every file gets its name, and with it its ctime, in the moment before the list is written.
        let installed = fs::symlink_metadata(e).ok().and_then(|m| written(&m)).map(|to| Installed::just_before(to, 3));
        let before = a.unknown_files;
        a.package((name, ver), installed, &files, |p| globs.fits(p));
        if sums.is_empty() && a.unknown_files > before {
            a.undigested.push(name.clone());
        }
    });
    let listed: HashSet<&str> = all.iter().zip(counted).filter(|(_, n)| *n > 0).map(|(p, _)| p.2.as_str()).collect();
    a.whole &= vers.keys().all(|k| listed.contains(k.as_str()));
}

/// The packages of an image without a package manager, and whether it is one. All is read: nothing says when it was installed.
pub fn distroless(a: &mut Audit) -> bool {
    let before = a.packages;
    for e in db::list(&a.root.join(DPKG_EACH), &mut a.whole) {
        let f = db::file_name(&e);
        if f.ends_with(".md5sums") {
            continue;
        }
        let (Ok(t), Ok(sums)) = (db::read(&e), fs::read(e.with_file_name(format!("{f}.md5sums")))) else {
            a.whole = false;
            continue;
        };
        let Some((name, ver)) = db::field(&t, "Package").zip(db::field(&t, "Version")) else { continue };
        let files: Vec<File> = sums.split(|&c| c == b'\n').filter_map(sum).map(digested).collect();
        a.dpkg += 1;
        a.package((name, ver), None, &files, |_| false);
    }
    a.packages > before
}

fn digested((p, d): Sum) -> File {
    let is = Is::File(Digest::Hex(Algo::Md5, d));
    File { path: p.into(), is, mode: None, owner: (None, None), size: None, powers: None, config: false }
}

/// `digest  path`, the path from the root.
fn sum(l: &[u8]) -> Option<Sum<'_>> {
    let (d, p) = l.split_at_checked(32)?;
    Some((p.strip_prefix(b"  ").or_else(|| p.strip_prefix(b" *"))?, d))
}

/// A path from the root, and its digest.
type Sum<'a> = (&'a [u8], &'a [u8]);

/// The configuration files of every package and their digests, as `Conffiles` in its stanza has them: a path, an MD5 and at
/// times a remark. And how much each package takes, in KB and at least one for each file, as `Installed-Size` says.
fn recorded(status: &str) -> (Vec<(String, Sum<'_>)>, HashMap<String, u64>) {
    let (mut all, mut sizes) = (Vec::new(), HashMap::new());
    for s in status.split("\n\n") {
        let Some(k) = db::key(s) else { continue };
        if let Some(n) = s.lines().find_map(|l| l.strip_prefix("Installed-Size: ")).and_then(|n| n.parse().ok()) {
            sizes.insert(k.clone(), n);
        }
        let lines = s.lines().skip_while(|l| *l != "Conffiles:").skip(1).take_while(|l| l.starts_with(' '));
        all.extend(lines.filter_map(|l| {
            let l = l.trim_end_matches(" obsolete").trim_end_matches(" remove-on-upgrade");
            let (p, d) = l.trim_start().rsplit_once(' ').filter(|(_, d)| d.len() == 32)?;
            Some((k.clone(), (p.trim_start_matches('/').as_bytes(), d.as_bytes())))
        }));
    }
    (all, sizes)
}

/// `path-exclude` and `path-include`, in dpkg's configuration and the files beside it.
fn excluded(root: &Path) -> Globs {
    let mut files = vec![root.join("etc/dpkg/dpkg.cfg")];
    let mut more = db::list(&root.join("etc/dpkg/dpkg.cfg.d"), &mut true);
    more.sort();
    files.extend(more);
    let mut g = Globs::default();
    for t in files.iter().filter_map(|f| fs::read_to_string(f).ok()) {
        for l in t.lines() {
            let l = l.trim().trim_start_matches("--");
            for (k, out) in [("path-exclude", true), ("path-include", false)] {
                if let Some(v) = l.strip_prefix(k).filter(|v| v.starts_with(['=', ' ', '\t'])) {
                    g.push(v.trim_start_matches(['=', ' ', '\t']).trim_matches('"'), out);
                }
            }
        }
    }
    g
}
