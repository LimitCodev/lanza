//! What is said of files, directories and links.

use super::{
    super::{
        call,
        dir::{DirEntry, ReadDir},
        fs::{self, MetadataExt as _},
        io,
        meta::Metadata,
        path::Path,
        resolve::walk,
        stat, time,
    },
    Tmp, own, theirs,
};
use std::{
    os::unix::{
        ffi::OsStrExt as _,
        fs::{MetadataExt as _, symlink},
    },
    rc::Rc,
};

/// Kind, number of the error, or what it is about.
fn same<T, U>(o: &io::Result<T>, s: &std::io::Result<U>) -> bool {
    match (o, s) {
        (Ok(_), Ok(_)) => true,
        (Err(io::Error::Os(n)), Err(e)) => e.raw_os_error() == Some(*n) && format!("{:?}", e.kind()) == kind(*n),
        _ => false,
    }
}

fn kind(n: i32) -> String {
    let k = io::Error::Os(n).kind();
    // Those that this layer does not tell apart, by what std calls them.
    if k == io::ErrorKind::Other {
        format!("{:?}", std::io::Error::from_raw_os_error(n).kind())
    } else {
        format!("{k:?}")
    }
}

/// `check` for a path of more than 20 links: what differs must do so for a second. While something is mounted, wherever it is,
/// the kernel starts such a path again and goes on counting its links, and then they are too many. On GitHub's machines that
/// comes in bursts that outlast twenty tries in a row.
fn check_long(p: &std::path::Path) {
    let pause = || std::thread::sleep(std::time::Duration::from_millis(5));
    if !(0..200).any(|_| {
        std::panic::catch_unwind(|| check(p)).is_ok() || {
            pause();
            false
        }
    }) {
        check(p);
    }
}

/// Everything asked of a path, by both.
fn check(p: &std::path::Path) {
    let o = own(p);
    let (a, b) = (fs::metadata(o), std::fs::metadata(p));
    assert!(same(&a, &b), "metadata {}", p.display());
    let (c, d) = (fs::symlink_metadata(o), std::fs::symlink_metadata(p));
    assert!(same(&c, &d), "symlink_metadata {}", p.display());
    let (e, f) = (call::stat_before_statx(o, 0).map(Metadata), std::fs::metadata(p));
    assert!(same(&e, &f), "without statx {}", p.display());
    for (a, b) in [(a, b), (c, d), (e, f)] {
        let (Ok(a), Ok(b)) = (a, b) else { continue };
        assert_eq!((a.dev(), a.ino(), a.mode(), a.uid(), a.gid()), (b.dev(), b.ino(), b.mode(), b.uid(), b.gid()));
        assert_eq!((a.ctime(), a.ctime_nsec(), a.len()), (b.ctime(), b.ctime_nsec(), b.len()));
        assert_eq!((a.mtime(), a.mtime_nsec()), (b.mtime(), b.mtime_nsec()));
        assert_eq!((a.is_file(), a.is_dir(), a.is_symlink()), (b.is_file(), b.is_dir(), b.is_symlink()));
        let since = |t: Result<std::time::Duration, _>| t.unwrap_or_default();
        let own = a.modified().unwrap().duration_since(time::UNIX_EPOCH);
        let std = b.modified().unwrap().duration_since(std::time::UNIX_EPOCH);
        assert_eq!(own.unwrap_or_default(), since(std.map_err(|_| ())));
    }
    let (a, b) = (fs::canonicalize(o), std::fs::canonicalize(p));
    assert!(same(&a, &b), "canonicalize {}: {:?} {b:?}", p.display(), a.as_ref().map(|p| p.display().to_string()));
    if let (Ok(a), Ok(b)) = (a, b) {
        assert_eq!(a.as_bytes(), b.as_os_str().as_bytes(), "{}", p.display());
    }
    let (a, b) = (fs::read_link(o), std::fs::read_link(p));
    assert!(same(&a, &b), "read_link {}", p.display());
    if let (Ok(a), Ok(b)) = (a, b) {
        assert_eq!(a.as_bytes(), b.as_os_str().as_bytes());
    }
    assert!(same(&o.try_exists(), &p.try_exists()));
    assert_eq!((o.exists(), o.is_dir(), o.is_file()), (p.exists(), p.is_dir(), p.is_file()));
    assert_eq!(call::may_run(o).is_ok(), crate::sys::call::may_run(p).is_ok());
    assert_eq!(call::mounted(o, call::NOEXEC), crate::sys::call::mounted(p, crate::sys::call::NOEXEC));
    assert_eq!(call::mounted(o, call::NOSUID), crate::sys::call::mounted(p, crate::sys::call::NOSUID));
    let (mut a, mut b) = ([0; 28], [0; 28]);
    let powers = (call::capabilities(o, &mut a), crate::sys::call::capabilities(p, &mut b));
    assert_eq!((powers.0.map_err(io::Error::raw_os_error), a), (powers.1.map_err(|e| e.raw_os_error()), b));
}

/// The names in a directory, each with whether it is a file, a directory or a link, in order.
type Names = Vec<(Vec<u8>, [bool; 3])>;

fn list(p: &std::path::Path) -> (io::Result<Names>, std::io::Result<Names>) {
    let own = fs::read_dir(own(p)).and_then(|d| {
        d.map(|e| {
            let (e, t) = e.and_then(|e| Ok((e.file_type()?, e))).map(|(t, e)| (e, t))?;
            assert!(e.path().file_name() == Some(&*e.file_name()));
            Ok((e.file_name().as_bytes().to_vec(), [t.is_file(), t.is_dir(), t.is_symlink()]))
        })
        .collect()
    });
    let std = std::fs::read_dir(p).and_then(|d| {
        d.map(|e| {
            let (e, t) = e.and_then(|e| Ok((e.file_type()?, e))).map(|(t, e)| (e, t))?;
            Ok((e.file_name().as_bytes().to_vec(), [t.is_file(), t.is_dir(), t.is_symlink()]))
        })
        .collect()
    });
    (own, std)
}

#[test]
fn files_as_std_sees_them() {
    let t = Tmp::new("files");
    // As deep as the `..` below go up: other tests make and remove files in the directory above, between one question and the other.
    let d = &t.0.join("1/2/3");
    std::fs::create_dir_all(d.join("a/b")).unwrap();
    std::fs::write(d.join("a/f"), "x").unwrap();
    let long = "l".repeat(250);
    std::fs::create_dir(d.join(&long)).unwrap();
    std::fs::write(d.join(&long).join("f"), "").unwrap();
    std::fs::write(d.join(theirs(b"\xff\xfe")), "").unwrap();
    let links = [
        ("up", "../a"),
        ("rel", "a/b"),
        ("dir", "a/"),
        ("dot", "a/."),
        ("file", "a/f"),
        ("slash", "a/f/"),
        ("gone", "nope"),
        ("me", "me"),
        ("root", "/"),
        ("two", "rel/.."),
        ("a/b/back", "../../rel/../f"),
        ("abs", "/usr/bin/"),
    ];
    for (name, to) in links {
        symlink(to, d.join(name)).unwrap();
    }
    // As many links as the kernel follows, and one more.
    symlink("a", d.join("c0")).unwrap();
    for i in 1..=41 {
        symlink(format!("c{}", i - 1), d.join(format!("c{i}"))).unwrap();
    }
    symlink(format!("{}a", "./".repeat(400)), d.join("far")).unwrap();
    let parts = [
        "a", "b", "f", "up", "rel", "dir", "dot", "file", "slash", "gone", "me", "root", "two", "back", "abs", "c38",
        "c39", "c40", "c41", "far", ".", "..", "", "nope", &long,
    ];
    for x in parts {
        for y in parts {
            for z in ["", "/", "/..", "/.", "/f", "/b/back", "//b"] {
                let check = if [x, y].iter().any(|n| n.starts_with('c')) { check_long } else { check };
                check(&d.join(format!("{x}/{y}{z}")));
                check(&d.join(format!("{x}{z}")));
            }
        }
    }
    check(&d.join(theirs(b"\xff\xfe")));
    // Around the length up to which a path is copied without memory of its own, and the longest that the kernel takes.
    for n in [240, 250, 251, 252, 253, 254, 255, 256, 257, 258, 259, 260, 4090, 4094, 4095, 4096, 4097, 9000] {
        let mut p = d.join("a/").into_os_string();
        while p.len() + 2 < n {
            p.push(if (n - p.len()).is_multiple_of(2) { "./" } else { "/" });
        }
        p.push("/f");
        check(std::path::Path::new(&p));
    }
    for p in [
        "",
        "/",
        "//",
        "/..",
        ".",
        "..",
        "src",
        "src/../src/lib.rs",
        "/proc/self/exe",
        "/proc/self/fd/0",
        "/dev/null",
        "/dev/tty",
        "/dev/ptmx",
        "/sys",
        "/proc/self/status",
        "/tmp\0b",
    ] {
        if !p.contains('\0') {
            check(std::path::Path::new(p));
        }
        assert_eq!(fs::metadata(p).is_ok(), std::fs::metadata(p).is_ok());
    }
    for p in [d.clone(), d.join("a"), d.join("a/f"), d.join("nope"), d.join("up"), "/usr/bin".into(), "/proc".into()] {
        let (a, b) = list(&p);
        assert!(same(&a, &b), "read_dir {}", p.display());
        // Processes come and go.
        if let (Ok(a), Ok(b)) = (a, b)
            && !p.ends_with("proc")
        {
            assert_eq!(a, b, "{}", p.display());
        }
    }
}

#[test]
fn directories_that_go_and_kinds_not_told() {
    let t = Tmp::new("dirs");
    let gone = t.0.join("gone");
    std::fs::create_dir(&gone).unwrap();
    std::fs::write(t.0.join("f"), "").unwrap();
    symlink("gone", t.0.join("link")).unwrap();
    // Some file systems leave the kind of an entry out.
    for (name, want) in [("gone", [false, true, false]), ("f", [true, false, false]), ("link", [false, false, true])] {
        let e = DirEntry { dir: Rc::new(own(&t.0).to_owned()), name: name.into(), kind: 0 };
        let k = e.file_type().unwrap();
        assert_eq!([k.is_file(), k.is_dir(), k.is_symlink()], want, "{name}");
    }
    // One that cannot be read says so once: whoever skips errors would else go on for ever.
    let file = fs::File::open("/dev/null").unwrap();
    let bad = ReadDir { dir: Rc::new(own(&t.0).to_owned()), file, room: vec![0; 64], len: 0, at: 0, done: false };
    assert_eq!(bad.take(9).map(|e| e.is_err()).collect::<Vec<_>>(), [true]);
    let (mut a, mut b) = (fs::read_dir(own(&gone)).unwrap(), std::fs::read_dir(&gone).unwrap());
    std::fs::remove_dir(&gone).unwrap();
    assert!(a.next().is_none() && b.next().is_none(), "removed while open: nothing in it, and no error");
}

#[test]
fn one_holds_the_lock_or_many_share_it() {
    let t = Tmp::new("lock");
    let p = t.0.join("l");
    std::fs::write(&p, "").unwrap();
    let open = || fs::File::open(own(&p)).unwrap();
    let (a, b) = (open(), open());
    call::lock(&a, true).unwrap();
    for alone in [true, false] {
        assert_eq!(call::lock(&b, alone).unwrap_err().kind(), io::ErrorKind::WouldBlock);
    }
    drop(a);
    call::lock(&b, false).unwrap();
    let c = open();
    call::lock(&c, false).unwrap();
    assert!(call::lock(&c, true).is_err(), "closed, a lock ends; shared, others may share it");
}

#[test]
fn a_relative_path_from_the_root() {
    for (dir, p, want) in
        [("/", "usr/bin/..", "/usr"), ("/", "..", "/"), ("/usr", "bin/", "/usr/bin"), ("/usr", ".", "/usr")]
    {
        let got = walk(Path::new(p), dir.as_bytes().to_vec()).unwrap();
        assert_eq!(got.as_bytes(), want.as_bytes(), "{p} from {dir}");
    }
}

#[test]
fn a_device_has_one_number_whoever_tells_it() {
    for (major, minor) in [(0u32, 41u32), (8, 1), (259, 3), (0, 0x1234), (0xf_f123, 0xf_ff45)] {
        let mut words = [0; 32];
        words[17] = u64::from(minor) << 32 | u64::from(major);
        assert_eq!(stat::from_statx(&words).dev, rustix::fs::makedev(major, minor));
    }
}
