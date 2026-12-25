//! What `--audit` and `--since` print: lines of a few kinds, each with a path, a package and a note, and a last one that says
//! how much was looked at. Without that one the output was cut.

use crate::out;
use crate::sys::fmt::Write as _;
use crate::sys::io::{self, Write};
use crate::sys::prelude::*;

pub struct Row<K> {
    pub kind: K,
    pub path: String,
    pub package: Option<(String, String)>,
    pub note: String,
}

/// Lines of one kind, unless all are asked for: a directory of documents that someone deleted must not hide the rest.
pub const CAP: usize = 100;

fn line(o: &mut impl Write, kind: &str, [path, package, version, note]: [&str; 4], json: bool) -> io::Result<()> {
    let f = [("kind", kind), ("path", path), ("package", package), ("version", version), ("note", note)]
        .map(|(k, v)| (k, Some(v)));
    writeln!(o, "{}", if json { out::json(&f) } else { out::tsv(&f) })
}

/// Prints the header and `rows`, in the order of `kinds` and at most `cap` of each. Returns what was left out, to be said
/// in the last line; `all` is the command that shows it.
pub fn rows<K: Copy + PartialEq>(
    o: &mut impl Write,
    rows: &[Row<K>],
    kinds: &[(K, &str)],
    cap: impl Fn(K) -> usize,
    all: &str,
    json: bool,
) -> io::Result<String> {
    if !json {
        writeln!(o, "kind\tpath\tpackage\tversion\tnote")?;
    }
    let mut hidden = String::new();
    for &(k, name) in kinds {
        let of = rows.iter().filter(|r| r.kind == k);
        for r in of.clone().take(cap(k)) {
            let (p, v) = r.package.as_ref().map_or(("", ""), |p| (&p.0, &p.1));
            line(o, name, [&r.path, p, v, &r.note], json)?;
        }
        let more = of.skip(cap(k)).count();
        if more > 0 {
            let _ = write!(hidden, "; not shown: {more} {name}, see {all}");
        }
    }
    Ok(hidden)
}

/// Prints the last line.
pub fn last(o: &mut impl Write, kind: &str, version: &str, note: &str, json: bool) -> io::Result<()> {
    line(o, kind, ["", "", version, note], json)
}
