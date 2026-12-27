//! One package's files against what it recorded of them.
//!
//! Reading them all takes a minute on a desktop, and one in ten thousand has changed. The kernel tells which: it moves a
//! file's ctime with every change, and no call sets it back. So a file is not read when its ctime lies between the start
//! of its package's installation and the end, which the package manager's own record of it tells. Whatever does not
//! fit is read: every file of an image or a restored copy, whose times are of the copying, and every file of a package
//! whose record was touched later. Who can set the clock or write to the disk itself gets past this, and past any
//! database kept on the same disk; `deep` leaves the times aside.

use super::{
    Kind, Row,
    digest::{Algo, Digest, Hasher, of},
    dirs::{directory, other},
    times::{Installed, date},
};
use crate::sys::prelude::*;
use crate::sys::{
    borrow::Cow,
    call,
    fs::{self, Metadata},
    io::{self, ErrorKind, Read as _},
    os::unix::fs::{MetadataExt as _, OpenOptionsExt as _},
    path::Path,
};

/// The user and group that the kernel shows for those a container does not know.
const NOBODY: u32 = 65534;

/// What a file was when it was installed.
pub enum Is<'a> {
    Dir,
    File(Digest<'a>),
    Link(Cow<'a, [u8]>),
    /// apk keeps one digest for both: of what the file holds or of where the link leads.
    Either(Digest<'a>),
    /// A file whose content its package says will change, or has a digest of a kind not known here.
    Plain,
    /// Only that it was there.
    There,
}

pub struct File<'a> {
    /// From the root, without a slash before it.
    pub path: Cow<'a, [u8]>,
    pub is: Is<'a>,
    /// Permissions, the three high bits included.
    pub mode: Option<u32>,
    /// User and group.
    pub owner: (Option<u32>, Option<u32>),
    pub size: Option<u64>,
    /// Whether it is configuration, meant to be edited.
    pub config: bool,
}

pub struct Audit<'r> {
    pub root: &'r Path,
    deep: bool,
    pub rows: Vec<Row>,
    pub packages: usize,
    pub files: usize,
    /// Of which the content, or where the link leads, was compared.
    pub compared: usize,
    /// Not even read, because nothing changed them.
    pub vouched: usize,
    /// There, and nothing recorded to compare their content with.
    pub unknown: usize,
    /// How many of those are files, not links.
    pub unknown_files: usize,
    /// Packages that should have digests and have none that can be used.
    pub undigested: Vec<String>,
    /// Whether every database was read to its end, and whether one was being written.
    pub whole: bool,
    pub busy: bool,
    /// Packages of dpkg, which records little.
    pub dpkg: usize,
    /// The user and group shown for those a container does not know; `None` where the kernel knows them all.
    pub nobody: Option<u32>,
    /// What else there is to do, and can be done at the same time as the packages.
    pub beside: Option<fn(&mut Audit)>,
    buffer: Vec<u8>,
}

/// How a file answers to its record.
enum Verdict {
    Same,
    /// How, and whether as a file does when its owner edits it.
    Differs(String, bool),
    Gone,
    Unread(&'static str),
}

pub fn text(b: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(b)
}

/// Whom a file is shown to be of when its owner is not known here, by the map of `users`. A gVisor without root says that it
/// knows them all, and shows root's files as nobody's: `/usr` too. On another `kernel` such a `/usr` was given away.
pub fn nobody(users: &str, kernel: &str, usr: Option<u32>) -> Option<u32> {
    let all = users.split_whitespace().eq(["0", "0", "4294967295"]);
    let hides = kernel.trim_end().ends_with("-gvisor") && usr == Some(NOBODY);
    (!all || hides).then_some(NOBODY)
}

/// Where a link leads.
pub fn leads(p: &Path) -> Vec<u8> {
    fs::read_link(p).map(|t| call::as_bytes(&t).to_vec()).unwrap_or_default()
}

impl<'r> Audit<'r> {
    pub fn new(root: &'r Path, deep: bool) -> Self {
        let users = fs::read_to_string("/proc/self/uid_map").unwrap_or_default();
        let kernel = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
        let usr = fs::metadata(root.join("usr")).map(|m| m.uid());
        Audit::empty(root, deep, nobody(&users, &kernel, usr.ok()))
    }

    /// One that has found nothing yet, of the same machine.
    pub fn like(&self) -> Self {
        Audit::empty(self.root, self.deep, self.nobody)
    }

    fn empty(root: &'r Path, deep: bool, nobody: Option<u32>) -> Self {
        Audit {
            root,
            deep,
            rows: Vec::new(),
            packages: 0,
            files: 0,
            compared: 0,
            vouched: 0,
            unknown: 0,
            unknown_files: 0,
            undigested: Vec::new(),
            whole: true,
            busy: false,
            dpkg: 0,
            nobody,
            beside: None,
            buffer: Vec::new(),
        }
    }

    /// Checks `files`, which `package` (name, version) brought when it was `installed`. `left_out` says whether a path was
    /// told not to be installed.
    pub fn package(
        &mut self,
        package: (&str, &str),
        installed: Option<Installed>,
        files: &[File],
        left_out: impl Fn(&[u8]) -> bool,
    ) {
        self.packages += 1;
        let seen: Vec<_> = files
            .iter()
            .map(|f| {
                let p = self.root.join(call::as_path(&f.path));
                let m = fs::symlink_metadata(&p);
                (p, m)
            })
            .collect();
        let installed = installed.filter(|_| !self.deep);
        // Older than the installation: kept from the one before, as edited configuration is, or the record was touched.
        let older = |m: &Metadata| installed.is_some_and(|i| i.after(m));
        let touched = files.iter().zip(&seen).any(|(f, (_, m))| {
            matches!(f.is, Is::File(_)) && m.as_ref().is_ok_and(|m| m.is_file() && older(m)) && !f.config
        });
        let installed = installed.filter(|_| !touched);
        for (f, (p, m)) in files.iter().zip(&seen) {
            let dir = matches!(f.is, Is::Dir);
            self.files += usize::from(!dir);
            let (verdict, when) = match m {
                Ok(m) => {
                    // An upgrade leaves edited configuration as it is, and may touch it: its times tell of the upgrade.
                    if !dir && !f.config && installed.is_some_and(|i| i.vouches_for(m)) {
                        // dpkg names directories as it does files.
                        self.vouched += usize::from(!m.is_dir());
                        self.files -= usize::from(m.is_dir());
                        continue;
                    }
                    (self.compare(f, p, m), Some(m.ctime()))
                }
                Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                    // Machines clean their caches and make their directories again.
                    let state = matches!(f.is, Is::There) && f.path.starts_with(b"var/");
                    if dir || state || left_out(&f.path) {
                        self.files -= usize::from(!dir);
                        continue;
                    }
                    (Verdict::Gone, None)
                }
                // Of a directory only a door left open is told, and this one is shut.
                Err(_) if dir => continue,
                Err(_) => (Verdict::Unread("this user cannot look there"), None),
            };
            let (kind, mut note) = match verdict {
                Verdict::Same => continue,
                Verdict::Differs(n, edited) => (if edited && f.config { Kind::Config } else { Kind::Altered }, n),
                Verdict::Gone if f.config => (Kind::Config, "it is gone".into()),
                Verdict::Gone => (Kind::Gone, String::new()),
                // Its permissions and owner are as recorded, and its content may be any.
                Verdict::Unread(n) if f.config && m.is_ok() => (Kind::Config, n.into()),
                Verdict::Unread(n) => (Kind::Unread, n.into()),
            };
            if let Some(t) = when.filter(|_| !dir) {
                note = format!("{note}; last changed {}", date(t));
            }
            let path = p.display().to_string();
            self.rows.push(Row { kind, path, package: Some((package.0.into(), package.1.into())), note });
        }
    }

    fn compare(&mut self, f: &File, p: &Path, m: &Metadata) -> Verdict {
        if let Is::Dir = f.is {
            return directory(f, p, m, self.nobody).map_or(Verdict::Same, |n| Verdict::Differs(n, false));
        }
        let (link, file, mode) = (m.is_symlink(), m.is_file(), m.mode() & 0o7777);
        let (mut notes, mut edited, mut unread) = (Vec::new(), true, None);
        match &f.is {
            Is::Dir | Is::There if m.is_dir() => {
                self.files -= 1;
                return Verdict::Same;
            }
            Is::Dir | Is::There => {}
            Is::Link(to) if link => {
                let now = leads(p);
                if now != **to {
                    edited = false;
                    notes.push(format!("a link to {}, was to {}", text(&now), text(to)));
                }
            }
            Is::Link(to) => {
                edited = false;
                notes.push(format!("not a link, was one to {}", text(to)));
            }
            Is::Either(d) if link => {
                let now = leads(p);
                if !d.is(&of(d.algo(), &now)) {
                    edited = false;
                    notes.push(format!("a link to {}, which is not what was there", text(&now)));
                }
            }
            _ if !file => {
                edited = false;
                let to = if link { format!("a link to {}", text(&leads(p))) } else { "not a file any more".into() };
                notes.push(if link { to + ", was a file" } else { to });
            }
            Is::File(_) | Is::Either(_) | Is::Plain if f.size.is_some_and(|s| s != m.len()) => {
                notes.push(format!("{} bytes, was {}", m.len(), f.size.unwrap_or_default()));
            }
            Is::Plain => {}
            Is::File(d) | Is::Either(d) => match self.sum(d.algo(), p) {
                Ok(s) if d.is(&s) => {}
                Ok(_) => notes.push("its content differs".into()),
                Err(e) if e.kind() == ErrorKind::PermissionDenied => unread = Some("this user cannot read it"),
                Err(_) => unread = Some("reading it failed"),
            },
        }
        // The kernel gives a link no permissions of its own, and those of something else say nothing.
        if let Some(was) = f.mode.filter(|was| file && !matches!(f.is, Is::Link(_)) && *was != mode) {
            edited &= mode & !was == 0;
            notes.push(format!("mode {mode:04o}, was {was:04o}"));
        }
        for (what, now, was) in [("owner", m.uid(), f.owner.0), ("group", m.gid(), f.owner.1)] {
            if let Some((now, was)) = other(now, was, self.nobody) {
                edited &= what == "group";
                notes.push(format!("{what} {now}, was {was}"));
            }
        }
        if matches!(f.is, Is::There | Is::Plain) {
            self.unknown += 1;
            self.unknown_files += usize::from(file);
        } else {
            self.compared += usize::from(unread.is_none());
        }
        match (notes.is_empty(), unread) {
            (false, _) => Verdict::Differs(notes.join(", "), edited),
            (true, Some(u)) => Verdict::Unread(u),
            _ => Verdict::Same,
        }
    }

    /// The digest of what the file `p` holds.
    fn sum(&mut self, algo: Algo, p: &Path) -> io::Result<Vec<u8>> {
        // It may have become a FIFO or a link since it was looked at.
        let flags = call::NONBLOCK | call::NOFOLLOW;
        let mut f = fs::File::options().read(true).custom_flags(flags).open(p)?;
        self.buffer.resize(256 << 10, 0);
        let mut h = Hasher::new(algo);
        loop {
            match f.read(&mut self.buffer) {
                Ok(0) => break,
                Ok(n) => h.update(&self.buffer[..n]),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(h.finish())
    }
}
