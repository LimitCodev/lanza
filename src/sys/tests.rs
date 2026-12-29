//! Every part against what it stands for: the same question to std and to this, on made-up values and on this machine's
//! own files.

mod files;
mod memory;
mod root;
mod split;

use super::{
    env,
    ffi::OsStr,
    fs::{self, AsRawFd as _, FileExt as _, OpenOptionsExt as _},
    io::{self, Read as _, Write as _},
    path::{Path, PathBuf},
    time,
};
use proptest::prelude::*;
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    os::unix::{ffi::OsStrExt, fs::MetadataExt as _},
};

/// A directory of the test's own, removed at its end.
struct Tmp(std::path::PathBuf);

impl Tmp {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("lsinstalled-sys-{name}-{}", std::process::id()));
        std::fs::create_dir(&d).unwrap();
        Tmp(d)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn own(p: &std::path::Path) -> &Path {
    Path::new(OsStr::from_bytes(p.as_os_str().as_bytes()))
}

fn theirs(b: &[u8]) -> &std::path::Path {
    std::path::Path::new(std::ffi::OsStr::from_bytes(b))
}

/// The bytes of an answer of std's, to compare.
fn raw(p: Option<&std::path::Path>) -> Option<&[u8]> {
    p.map(|p| p.as_os_str().as_bytes())
}

fn is(o: &Path, s: &std::path::Path) -> bool {
    o.as_bytes() == s.as_os_str().as_bytes()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 4000, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn paths_as_std_reads_them(a in "[/.ab\u{e9}]{0,9}", b in "[/.ab]{0,5}", x in "[.a]{0,2}") {
        let (o, s) = (Path::new(&a), std::path::Path::new(&a));
        prop_assert_eq!(o.is_absolute(), s.is_absolute());
        prop_assert_eq!(o.parent().map(Path::as_bytes), raw(s.parent()));
        let up: Vec<_> = o.ancestors().map(Path::as_bytes).collect();
        prop_assert_eq!(up, s.ancestors().map(|p| p.as_os_str().as_bytes()).collect::<Vec<_>>());
        prop_assert_eq!(o.file_name().map(OsStr::as_bytes), s.file_name().map(OsStrExt::as_bytes));
        prop_assert_eq!(o.file_stem().map(OsStr::as_bytes), s.file_stem().map(OsStrExt::as_bytes));
        prop_assert_eq!(o.extension().map(OsStr::as_bytes), s.extension().map(OsStrExt::as_bytes));
        prop_assert!(is(&o.join(&b), &s.join(&b)));
        // For `..a` std gives `..`, not the `.` it documents.
        if o.file_stem().is_none_or(|n| n != ".") {
            prop_assert!(is(&o.with_extension(&*x), &s.with_extension(&x)));
        }
        prop_assert!(is(&o.with_file_name(&b), &s.with_file_name(&b)));
        prop_assert_eq!(o.strip_prefix(&b).ok().map(Path::as_bytes), raw(s.strip_prefix(&b).ok()));
    }

    #[test]
    fn texts_that_are_not_utf8(b in prop::collection::vec(prop_oneof![Just(b'a'), any::<u8>()], 0..12)) {
        let (o, s) = (OsStr::from_bytes(&b), std::ffi::OsStr::from_bytes(&b));
        prop_assert_eq!(o.to_str(), s.to_str());
        prop_assert_eq!(o.to_string_lossy(), s.to_string_lossy());
        prop_assert_eq!(o.display().to_string(), s.display().to_string());
    }
}

#[test]
fn what_is_written_is_read() {
    let t = Tmp::new("io");
    let p = t.0.join("deep/er/f");
    let up = own(p.parent().unwrap());
    super::fs::DirBuilderExt::mode(&mut fs::DirBuilder::new(), 0o700).create(up).unwrap();
    fs::DirBuilder::new().create(up).unwrap();
    assert_eq!(std::fs::metadata(t.0.join("deep")).unwrap().mode() & 0o777, 0o700);
    assert!(fs::DirBuilder::new().create(own(&t.0.join("deep/er/f/x"))).is_ok(), "a directory called f");
    std::fs::remove_dir_all(&p).unwrap();
    for n in [0, 1, 31, 32, 33, 4095, 4096, 100_000] {
        let text: Vec<u8> = (0..n).map(|i| (i * 7 % 253) as u8).collect();
        let q = own(&p);
        let mut f = fs::File::options().write(true).create_new(true).mode(0o600).open(q).unwrap();
        f.write_all(&text).unwrap();
        assert!(fs::File::options().write(true).create_new(true).open(q).is_err(), "there already");
        assert_eq!(std::fs::read(&p).unwrap(), text);
        assert_eq!(fs::read(q).unwrap(), text);
        let mut b = b"before".to_vec();
        let got = fs::File::open(q).unwrap().take(50).read_to_end(&mut b).unwrap();
        assert_eq!((got, &b[6..]), (n.min(50), &text[..n.min(50)]));
        let f = fs::File::open(q).unwrap();
        let mut b = vec![0; n / 2 + 1];
        assert_eq!(f.read_exact_at(&mut b, (n / 2) as u64).is_ok(), n % 2 == 1, "to the end, or one past it");
        assert_eq!(f.metadata().unwrap().len(), n as u64);
        fs::rename(q, own(&t.0.join("moved"))).unwrap();
        fs::remove_file(own(&t.0.join("moved"))).unwrap();
        assert!(!p.exists() && !t.0.join("moved").exists());
    }
    // A byte more than the file, for the read that finds its end: twice as much is what a cold start would pay for.
    std::fs::write(&p, vec![1; 100_000]).unwrap();
    assert!(fs::read(own(&p)).unwrap().capacity() < 101_000);
    let (null, zero) = (fs::File::open("/dev/null").unwrap(), std::fs::File::open("/proc/self/stat").unwrap());
    assert!(null.as_raw_fd() > 2 && zero.metadata().is_ok());
    assert!(!fs::read("/proc/self/stat").unwrap().is_empty(), "a file that says it is empty");
    assert!(fs::read_to_string("/proc/self/exe").is_err(), "not text");
}

#[test]
fn small_writes_are_gathered_and_errors_said() {
    struct Slow(Vec<u8>, usize);
    impl io::Write for &mut Slow {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.1 += 1;
            let n = b.len().min(5000);
            self.0.extend_from_slice(&b[..n]);
            Ok(n)
        }
    }
    /// Fails once: the message ends there, though its next piece would get through.
    struct Once(bool);
    impl io::Write for &mut Once {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            if std::mem::replace(&mut self.0, true) { Ok(b.len()) } else { Err(io::Error::Os(5)) }
        }
    }
    let (mut to, mut want) = (Slow(Vec::new(), 0), String::new());
    let mut w = io::BufWriter::new(&mut to);
    for i in 0..3000 {
        let s = "x".repeat(if i % 500 == 0 { 20_000 } else { i % 13 });
        writeln!(w, "{i} {s}").unwrap();
        let _ = writeln!(want, "{i} {s}");
    }
    w.flush().unwrap();
    assert!(to.0 == want.as_bytes() && to.1 < 100);
    let (x, y) = (1.to_string(), 2.to_string());
    assert_eq!((&mut Once(false)).write_fmt(format_args!("a{x}b{y}")), Err(io::Error::Os(5)));
    let mut full = fs::File::options().write(true).open("/dev/full").unwrap();
    let e = writeln!(full, "a{}", 1).unwrap_err();
    assert_eq!(e.to_string(), std::io::Error::from_raw_os_error(28).to_string());
    for n in [1, 5, 11, 13, 22, 27, 28, 30, 32, 104, 107, 110, 116, 122] {
        assert_eq!(io::Error::Os(n).to_string(), std::io::Error::from_raw_os_error(n).to_string());
    }
}

#[allow(unsafe_code)]
#[test]
fn environment_and_clocks() {
    // The stack of a process: two arguments, and variables of which one is the start of another.
    let texts: Vec<&[u8]> =
        vec![b"prog\0", b"\xff\0", b"PATHS=no\0", b"PATH=/bin:/x\0", b"EMPTY=\0", b"PATH=second\0", b"BAD=\xff\0"];
    let mut stack = vec![2];
    stack.extend(texts[..2].iter().map(|t| t.as_ptr() as usize));
    stack.push(0);
    stack.extend(texts[2..].iter().map(|t| t.as_ptr() as usize));
    // Then what the processor has (on `aarch64`, SHA-256), the size of a page and the end.
    stack.extend([0, 16, 1 << 6, 6, 65536, 0, 0]);
    // SAFETY: laid out as the kernel does; this test alone reads it, and it is there until the end.
    unsafe { env::init(stack.as_mut_ptr()) };
    let args: Vec<_> = env::args_os().map(|a| a.as_bytes().to_vec()).collect();
    assert_eq!(args, [b"prog".to_vec(), b"\xff".to_vec()]);
    assert_eq!((env::told(6), env::told(16), env::told(7)), (Some(65536), Some(1 << 6), None));
    #[cfg(target_arch = "aarch64")]
    assert!(super::processor::sha256());
    let get = |k| env::var_os(k).map(|v| v.as_bytes().to_vec());
    assert_eq!((get("PATH"), get("EMPTY")), (Some(b"/bin:/x".to_vec()), Some(Vec::new())));
    assert_eq!((get("PAT"), get("NO"), get("BAD")), (None, None, Some(b"\xff".to_vec())));
    assert!(env::var("BAD").is_err() && env::var("PATH").is_ok());

    let (o, s) = (time::Instant::now(), std::time::Instant::now());
    super::call::sleep(time::Duration::from_millis(20));
    assert!(
        o.elapsed() >= time::Duration::from_millis(20) && s.elapsed() + time::Duration::from_millis(5) > o.elapsed()
    );
    let now = time::SystemTime::now().duration_since(time::UNIX_EPOCH).unwrap();
    let std = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    assert!(std.abs_diff(now) < time::Duration::from_secs(1));
    assert_eq!((super::call::getpid(), super::call::geteuid()), (std::process::id(), crate::sys::call::geteuid()));
    assert_eq!(env::consts::ARCH, std::env::consts::ARCH);
    let map: BTreeMap<PathBuf, u8> = [(PathBuf::from("a".to_owned()), 1)].into();
    assert_eq!(map.get(Path::new("a")), Some(&1), "borrowed and owned order alike");
}
