//! xbps's database (Void): the packages in one property list and the files of each in another, `.NAME-files.plist`, as
//! proplib writes them, one element on each line.

use super::{Scan, XBPS, XBPS_DB};
use crate::sys::borrow::Cow;
use crate::sys::prelude::*;

/// A file of a package, a directory or a link.
#[derive(Default)]
pub struct Entry<'t> {
    /// `files`, `conf_files`, `links` or `dirs`.
    pub part: &'t str,
    pub path: Cow<'t, str>,
    pub sha256: Option<&'t str>,
    pub size: Option<u64>,
    /// Where a link leads, from the root.
    pub target: Option<Cow<'t, str>>,
    /// The package says that it will change.
    pub moving: bool,
}

/// Whether the list is there to its end.
pub fn whole(t: &str) -> bool {
    t.trim_end().ends_with("</plist>")
}

fn within<'t>(l: &'t str, tag: &str) -> Option<&'t str> {
    l.strip_prefix('<')?.strip_prefix(tag)?.strip_prefix('>')?.strip_suffix('>')?.strip_suffix(tag)?.strip_suffix("</")
}

/// As it was before it was written in XML.
fn plain(s: &str) -> Cow<'_, str> {
    if !s.contains('&') {
        return s.into();
    }
    // The last, or `&amp;lt;` would be taken for `<`.
    let named = [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&amp;", "&")];
    named.iter().fold(s.to_owned(), |s, (from, to)| s.replace(from, to)).into()
}

/// An installed package.
#[derive(Default)]
pub struct Package<'t> {
    pub name: &'t str,
    pub version: &'t str,
    /// The SHA-256 of the list of its files: one that brings nothing has neither.
    pub list: Option<&'t str>,
}

pub fn packages(t: &str) -> Vec<Package<'_>> {
    let (mut all, mut key, mut p) = (Vec::new(), "", Package::default());
    for l in t.lines() {
        // Two deep, in the dictionary of a package, and its end.
        if let Some(l) = l.strip_prefix("\t\t").filter(|l| !l.starts_with('\t')) {
            if let Some(k) = within(l, "key") {
                key = k;
            } else if let Some(s) = within(l, "string") {
                match key {
                    "pkgver" => (p.name, p.version) = s.rsplit_once('-').unwrap_or_default(),
                    "metafile-sha256" => p.list = Some(s),
                    _ => {}
                }
            }
        } else if l == "\t</dict>" {
            let p = core::mem::take(&mut p);
            all.extend((!p.name.is_empty()).then_some(p));
        }
    }
    all
}

pub fn entries(t: &str) -> Vec<Entry<'_>> {
    let (mut all, mut part, mut key, mut e) = (Vec::new(), "", "", Entry::default());
    for l in t.lines() {
        let deep = l.len() - l.trim_start_matches('\t').len();
        let l = l.trim_start_matches('\t');
        if let Some(k) = within(l, "key") {
            *(if deep == 1 { &mut part } else { &mut key }) = k;
        } else if deep == 2 && l == "</dict>" {
            all.push(Entry { part, ..core::mem::take(&mut e) });
        } else if deep == 3 {
            let s = within(l, "string");
            match key {
                "file" => e.path = plain(s.unwrap_or_default()),
                "sha256" => e.sha256 = s,
                "target" => e.target = s.map(plain),
                "size" => e.size = within(l, "integer").and_then(|n| n.parse().ok()),
                "mutable" => e.moving = l == "<true/>",
                _ => {}
            }
        }
    }
    all
}

/// Where the files of a package are written.
pub fn files_of(name: &str) -> String {
    format!("{XBPS}/.{name}-files.plist")
}

impl Scan<'_> {
    pub(super) fn xbps(&mut self) {
        let t = self.text(XBPS_DB);
        self.whole &= t.is_empty() || whole(&t);
        for Package { name, version: ver, list } in packages(&t) {
            let said = list.is_some();
            let list = self.text(&files_of(name));
            self.whole &= if said { whole(&list) } else { list.is_empty() };
            let files = entries(&list);
            self.package(name, ver, files.iter().filter(|e| e.part != "dirs").map(|e| &*e.path));
        }
    }
}
