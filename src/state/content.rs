//! States by content, which `--root` takes: two images have no inode and no time in common, and a program in them is known by
//! what it holds. The running machine goes by stamps, which cost no reading of its programs.

use super::record::Program;
use crate::audit::digest::{Algo, of_file};
use crate::cache::stamp_of;
use crate::cmds::told;
use crate::origin;
use crate::sys::fmt::Write as _;
use crate::sys::prelude::*;
use crate::sys::{
    call,
    collections::HashMap,
    fs::{self, Metadata},
    io::{self, ErrorKind},
    os::unix::fs::{MetadataExt as _, PermissionsExt as _},
    path::Path,
    root,
};

/// In the place of the digest of a program that this user can see and not read.
pub const UNREAD: &str = "unread";

/// Whether a state taken now is by content.
pub fn by_content() -> bool {
    root::dir().is_some()
}

/// The path `p` as text. By content no other path has the same, and one with a byte that is not text cannot be opened by it.
pub fn named(p: &Path) -> String {
    if by_content() { exact(call::as_bytes(p)) } else { p.display().to_string() }
}

/// `b` as text that no other bytes give: a zero and two digits for each that is not text, and two zeros for a zero.
pub fn exact(b: &[u8]) -> String {
    b.utf8_chunks().fold(String::new(), |mut s, c| {
        s += &c.valid().replace('\0', "\0\0");
        c.invalid().iter().for_each(|b| {
            let _ = write!(s, "\0{b:02x}");
        });
        s
    })
}

/// `t` as a state has it, where a zero ends each field: one is told as U+FFFD, and that one, by content, as itself and `=`. So no two
/// names are told alike, and a stranger's cannot hide behind another.
pub fn kept(t: &str, by_content: bool) -> String {
    if by_content { t.replace('\u{fffd}', "\u{fffd}=") } else { t.to_owned() }.replace('\0', "\u{fffd}")
}

pub fn hex(b: &[u8]) -> String {
    b.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// The digests of programs, each file read once whatever names and links lead to it.
#[derive(Default)]
pub struct Sums {
    buffer: Vec<u8>,
    known: HashMap<(u64, u64), String>,
}

impl Sums {
    /// What stands for the program at `p`, which is no link, in the place of its stamp: its SHA-256, size and mode. `Interrupted`
    /// when it is written to all the while: its digest would be of one moment and its size of another.
    pub fn of(&mut self, p: &Path) -> io::Result<String> {
        for _ in 0..4 {
            let m = fs::metadata(p)?;
            let id = (m.dev(), m.ino());
            if let Some(s) = self.known.get(&id) {
                return Ok(s.clone());
            }
            let sum = match of_file(Algo::Sha256, p, &mut self.buffer) {
                Ok(s) => hex(&s),
                Err(e) if e.kind() == ErrorKind::PermissionDenied => UNREAD.into(),
                Err(e) => return Err(e),
            };
            if stamp_of(&fs::metadata(p)?) == stamp_of(&m) {
                let s = format!("{sum} {} {:04o}", m.len(), m.permissions().mode() & 0o7777);
                self.known.insert(id, s.clone());
                return Ok(s);
            }
        }
        Err(ErrorKind::Interrupted.into())
    }
}

/// Adds to each of `programs` what brought it, with its version: the script that npm leaves is the same in every one.
pub fn origins(programs: &mut [(String, Program)]) {
    // What is in a package changes with that.
    let mut open: Vec<_> = programs.iter_mut().filter(|(_, p)| p.package.is_none() && p.stamp != "-").collect();
    let found = origin::of(&open.iter().map(|(path, _)| &path[..]).collect::<Vec<_>>());
    for ((_, p), origin) in open.iter_mut().zip(found) {
        // The fields of a program end with a line.
        p.stamp.extend(origin.map(|o| format!(" {}", o.replace('\n', "\u{fffd}"))));
    }
}

/// The digest of a file that is not kept in memory whole, or of which only the size can be known; `None` for what is no file.
pub fn large(p: &Path, m: &Metadata) -> Option<String> {
    let sum = m.is_file().then(|| told(of_file(Algo::Sha256, p, &mut Vec::new())))?;
    Some(sum.map_or_else(|| format!("shut {}", m.len()), |s| hex(&s)))
}

/// Whether the value of a program says that this user could not read it.
pub fn unread(value: &str) -> bool {
    value.starts_with(UNREAD) || value.lines().next().is_some_and(|stamp| stamp.ends_with(origin::SHUT))
}

/// What to say of a program that has `is` in the place of its stamp, and had `was`, which is empty for a new one.
pub fn note(is: &str, was: &str) -> Vec<String> {
    let fields = |t: &str| -> [String; 4] {
        let mut f = t.splitn(4, ' ').map(str::to_owned);
        [(); 4].map(|()| f.next().unwrap_or_default())
    };
    let ([sum, size, mode, origin], [old, old_size, old_mode, old_origin]) = (fields(is), fields(was));
    // A link to a package's program has only a `-`.
    let both = !mode.is_empty() && !old_mode.is_empty();
    let mut notes = Vec::new();
    if both && size != old_size {
        notes.push(format!("{size} bytes, was {old_size}"));
    } else if both && sum != old && !unread(&sum) && !unread(&old) {
        notes.push("its content differs".into());
    }
    if both && mode != old_mode {
        notes.push(format!("mode {mode}, was {old_mode}"));
    }
    match (unread(&sum), unread(&old)) {
        (false, true) => notes.push("whoever took the other state could not read it".into()),
        (true, _) => notes.push("this user cannot read it".into()),
        _ => {}
    }
    let from = if both && origin != old_origin && !old_origin.is_empty() { &old_origin[..] } else { "" };
    notes.push(match (&origin[..], from) {
        (o, "") => o.into(),
        ("", w) => format!("was {w}"),
        (o, w) => format!("{o}, was {w}"),
    });
    notes
}
