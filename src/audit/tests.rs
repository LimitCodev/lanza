//! `--audit` on made-up roots: a file is installed as a package manager does it, changed in one way, and looked at again.

mod apk;
mod caps;
mod dpkg;
mod gzip;
mod pacman;
mod plain;
mod raised;
mod rpm;
mod split;

use super::{
    Kind,
    check::Audit,
    digest::{Algo, of},
    dirs::{nobody, other},
    sure,
    times::{Installed, date},
};
use std::{
    fs,
    os::unix::fs::{MetadataExt as _, PermissionsExt as _, symlink},
    path::PathBuf,
    thread::sleep,
    time::{Duration, SystemTime},
};

/// An empty directory to build a root in, removed at the end of the test.
struct Root(PathBuf);

impl Root {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("lsinstalled-audit-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Root(p)
    }

    fn at(&self, p: &str) -> PathBuf {
        self.0.join(p)
    }

    fn write(&self, p: &str, t: impl AsRef<[u8]>) {
        let p = self.at(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }

    /// As a package manager puts a file in place: with the time it was made, years ago.
    fn install(&self, p: &str, t: &str) {
        self.write(p, t);
        self.age(p, SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000));
    }

    fn age(&self, p: &str, to: SystemTime) {
        fs::File::options().write(true).open(self.at(p)).unwrap().set_modified(to).unwrap();
    }

    /// Changes a file the way someone who hides it does: as long as before, and with the time it had.
    fn forge(&self, p: &str, t: &str) {
        tick();
        let m = fs::metadata(self.at(p)).unwrap();
        assert_eq!(m.len(), t.len() as u64);
        fs::write(self.at(p), t).unwrap();
        self.age(p, m.modified().unwrap());
    }

    fn chmod(&self, p: &str, mode: u32) {
        fs::set_permissions(self.at(p), fs::Permissions::from_mode(mode)).unwrap();
    }

    fn mode(&self, p: &str) -> u32 {
        fs::metadata(self.at(p)).unwrap().mode() & 0o7777
    }

    /// Runs `audit` on it: each line as "kind path note", without the time of the change; how many files there were, were
    /// compared, and were passed over because nothing changed them.
    fn audit(&self, audit: impl Fn(&mut Audit), deep: bool) -> (Vec<String>, [usize; 3]) {
        let mut a = Audit::new(&self.0, deep);
        audit(&mut a);
        assert!(a.whole && a.undigested.is_empty());
        let line = |r: &super::Row| {
            let kind = Kind::ALL.iter().find(|k| k.0 == r.kind).unwrap().1;
            let path = r.path.strip_prefix(&format!("{}/", self.0.display())).unwrap();
            let note = r.note.split("; last changed").next().unwrap();
            format!("{kind} {path} {note}").trim_end().to_owned()
        };
        let mut lines: Vec<String> = a.rows.iter().map(line).collect();
        lines.sort();
        (lines, [a.files, a.compared, a.vouched])
    }
}

/// Whether the database of `d` was read whole, and the packages without digests that can be used.
fn whole(d: &Root, audit: impl Fn(&mut Audit)) -> (bool, Vec<String>) {
    let mut a = Audit::new(&d.0, false);
    audit(&mut a);
    (a.whole, a.undigested)
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Lets the kernel's clock for files go on: it ticks every few ms.
fn tick() {
    sleep(Duration::from_millis(25));
}

fn hex(b: &[u8]) -> String {
    b.iter().fold(String::new(), |s, b| s + &format!("{b:02x}"))
}

#[test]
fn an_installation_ends_after_it_begins_and_does_not_last_for_ever() {
    assert!(Installed::new((100, 5), (100, 5)).is_some());
    assert!(Installed::new((100, 6), (100, 5)).is_none());
    assert!(Installed::new((100, 0), (700, 9)).is_some());
    assert!(Installed::new((99, 0), (700, 9)).is_none(), "someone wrote its record again");
}

#[test]
fn dates_as_the_calendar_has_them() {
    for (t, want) in [
        (0, "1970-01-01T00:00:00Z"),
        (951_782_399, "2000-02-28T23:59:59Z"),
        (951_782_400, "2000-02-29T00:00:00Z"),
        (1_735_689_599, "2024-12-31T23:59:59Z"),
        (4_107_542_400, "2100-03-01T00:00:00Z"),
        (-1, "1969-12-31T23:59:59Z"),
    ] {
        assert_eq!(date(t), want);
    }
}

#[test]
fn an_owner_the_kernel_has_no_name_for_is_not_another() {
    const NONE: Option<u32> = Some(65534);
    assert_eq!(other(5, Some(5), NONE), None);
    assert_eq!(other(5, None, None), None);
    assert_eq!(other(5, Some(0), NONE), Some((5, 0)));
    assert_eq!(other(65534, Some(0), NONE), None);
    assert_eq!(other(65534, Some(0), None), Some((65534, 0)), "where it knows them all it is one like the others");
    let all = "         0          0 4294967295\n";
    for (users, kernel, usr, want) in [
        (all, "7.3.6-arch1-1\n", 0, None),
        ("0 1000 1\n", "7.3.6-arch1-1\n", 0, NONE),
        (all, "4.19.0-gvisor\n", 65534, NONE),
        (all, "4.19.0-gvisor\n", 0, None),
        (all, "7.3.6-arch1-1\n", 65534, None), // Given to nobody, and that is told.
    ] {
        assert_eq!(nobody(users, kernel, Some(usr)), want, "{users} {kernel} {usr}");
    }
}

#[test]
fn only_a_whole_answer_is_sure() {
    let root = PathBuf::from("/");
    let doubt = |change: fn(&mut Audit)| {
        let mut a = Audit::new(&root, false);
        a.packages = 1;
        change(&mut a);
        !sure(&a)
    };
    assert!(!doubt(|_| ()));
    assert!(doubt(|a| a.packages = 0), "nothing to compare with");
    assert!(doubt(|a| a.whole = false));
    assert!(doubt(|a| a.busy = true));
    assert!(doubt(|a| a.undigested.push("tool".into())));
}
