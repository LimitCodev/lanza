//! The names that are installed packages, and what is said of each.

use super::{Answer, brings, open, some};
use crate::sys::{fmt::Write as _, prelude::*};
use crate::{cmds, offpath, pkg};

/// Answers the names still open that are installed packages, with the programs each one brings. Whether every package
/// could be read.
pub fn find(out: &mut [Answer]) -> bool {
    let names: Vec<&str> = out.iter().filter(|a| open(a)).map(|a| &a.query[..]).collect();
    let (found, whole) = pkg::named(&names);
    let mut found = found.into_iter();
    for a in out.iter_mut().filter(|a| open(a)) {
        let Some(p) = found.next().flatten().or_else(|| pkg::nix::named(&a.query)) else {
            if let Some((what, mut versions)) = pkg::bypath::named(&a.query) {
                let version = versions.remove(0);
                let mut note =
                    if versions.is_empty() { what } else { format!("{what}; also installed: {}", some(&versions, 12)) };
                if let Some(Ok(there) | Err(there)) = offpath::find(&a.query, 1) {
                    let _ = write!(note, "; {there}");
                }
                *a = Answer {
                    package: Some((a.query.clone(), version)),
                    ..Answer::new(&a.query, "pkg", None, Some(note))
                };
            }
            continue;
        };
        let (path, mut note) = brings(&p.programs);
        // It has a program of the name asked, and that name starts nothing.
        let broken = p
            .programs
            .iter()
            .filter_map(|f| f.rsplit('/').next())
            .any(|f| f.eq_ignore_ascii_case(&a.query) && !cmds::exists(f));
        if !p.others.is_empty() {
            let _ = write!(note, "; also installed: {}", some(&p.others, 12));
        }
        *a = Answer {
            package: Some((p.name, p.version)),
            files: Vec::new(),
            broken,
            ..Answer::new(&a.query, "pkg", path, Some(note))
        };
    }
    whole
}
