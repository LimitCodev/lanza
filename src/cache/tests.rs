//! Tests of the stamps, and of what is read and written.

use super::*;
use std::os::unix::fs::PermissionsExt as _;

#[test]
fn a_stamp_moves_with_what_mtime_hides_and_says_when_it_is_too_fresh() {
    let p = std::env::temp_dir().join(format!("lsinstalled-stamp-{}", std::process::id()));
    fs::write(&p, "a").unwrap();
    assert!(fresh(&stamp(&p), now()), "just written");
    sleep(Duration::from_millis(30));
    let (began, old) = (now(), stamp(&p));
    assert!(!fresh(&old, began));
    assert!(fresh("1.100.0.5", Duration::new(101, 0)), "whole seconds: a wider margin");
    assert!(!fresh("1.100.5.5", Duration::new(101, 0)));
    assert_eq!(stamp(&p), old);
    let mtime = fs::metadata(&p).unwrap().modified().unwrap();
    fs::write(&p, "b").unwrap();
    fs::File::options().write(true).open(&p).unwrap().set_modified(mtime).unwrap();
    sleep(Duration::from_millis(30));
    let back = stamp(&p);
    assert_ne!(back, old, "same size, mtime put back, as tar and rsync do");
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    sleep(Duration::from_millis(30));
    assert_ne!(stamp(&p), back, "chmod");
    fs::remove_file(&p).unwrap();
    assert_eq!(stamp(&p), "-");
    assert!(!fresh("-", now()), "a missing directory can be cached: creating it moves the stamp");
}

#[test]
fn numbers_as_format_writes_them() {
    for n in [0, 7, 10, 1_798_214_931, 137_631_676, -1, i64::MAX, i64::MIN] {
        let mut s = String::from("x");
        number(&mut s, n);
        assert_eq!(s, format!("x{n}"));
    }
}

#[test]
fn reads_only_regular_files_of_a_sane_size_and_trusts_only_its_own() {
    let d = std::env::temp_dir().join(format!("lsinstalled-own-{}", std::process::id()));
    let (f, fifo, link) = (d.join("sub/f"), d.join("sub/fifo"), d.join("sub/zero"));
    replace(&f, b"hello").unwrap();
    let mode = |p: &Path| fs::metadata(p).unwrap().mode() & 0o777;
    assert_eq!((mode(&d.join("sub")), mode(&f)), (0o700, 0o600));
    assert_eq!(own(&f).as_deref(), Some(&b"hello"[..]));
    assert_eq!((bytes(&f, 5).as_deref(), bytes(&f, 4)), (Some(&b"hello"[..]), None), "too long");
    rustix::fs::mknodat(
        rustix::fs::CWD,
        &fifo,
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
        0,
    )
    .unwrap();
    std::os::unix::fs::symlink("/dev/zero", &link).unwrap();
    assert_eq!((bytes(&fifo, 9), bytes(&link, 9), own(&fifo)), (None, None, None), "neither waits nor fills memory");
    fs::set_permissions(&f, fs::Permissions::from_mode(0o620)).unwrap();
    assert_eq!(own(&f), None, "others can write it");
    assert_eq!(mine(&f).unwrap().0, b"hello", "a file that is no cache may be writable by the group");
    // What a killed writer left goes once it is old; another's, at work now, stays.
    let (dead, busy, kept) = (d.join("sub/f.tmp1.1"), d.join("sub/f.tmp2.2"), d.join("sub/f.tmp1.bak"));
    let past = SystemTime::now() - Duration::from_secs(90);
    for p in [&dead, &kept] {
        fs::File::create(p).unwrap().set_modified(past).unwrap();
    }
    fs::write(&busy, "").unwrap();
    replace(&f, b"new").unwrap();
    assert!(!dead.exists() && busy.exists() && kept.exists());
    fs::remove_file(&busy).unwrap();
    fs::remove_file(&kept).unwrap();
    assert_eq!(own(&f).as_deref(), Some(&b"new"[..]), "replaced, private again");
    assert_eq!(fs::read_dir(d.join("sub")).unwrap().count(), 3, "no temporary file left");
    fs::remove_dir_all(&d).unwrap();
}
