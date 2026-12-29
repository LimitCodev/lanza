//! Programs and libraries made up byte by byte: what is found and what is not, what is not told, and files that make no sense.

mod made;

use super::*;
use made::{MACHINE, Made};

const LOADER: &str =
    if cfg!(target_arch = "aarch64") { "/lib/ld-linux-aarch64.so.1" } else { "/lib64/ld-linux-x86-64.so.2" };
/// A directory of its own, gone at the end.
struct Dir(std::path::PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Dir {
    fn new(name: &str) -> Self {
        let d = env::temp_dir().join(format!("lsinstalled-{name}-{}", std::process::id()));
        fs::create_dir(&d).unwrap();
        Dir(fs::canonicalize(d).unwrap())
    }

    fn put(&self, name: &str, b: &[u8]) {
        let p = self.0.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b).unwrap();
    }

    /// What `program`, put here as `bin/p`, lacks, with this directory as `DIR`. A path that this machine's loader has no part in.
    fn lacks(&self, program: &Made) -> Option<String> {
        self.put("bin/p", &program.bytes());
        self.asks(&mut Libs::default())
    }

    fn asks(&self, libs: &mut Libs) -> Option<String> {
        let p = self.0.join("bin/p");
        let f = fs::File::open(&p).unwrap();
        let mut e = Elf::new(&f)?;
        e.segments()?;
        let said = libs.lacking(&mut e, p.to_str().unwrap(), LOADER)?;
        Some(said.replace(self.0.to_str().unwrap(), "DIR"))
    }
}

/// Whether this machine has glibc's loader: where it has not, there is nothing to tell.
fn glibc() -> bool {
    Path::new(LOADER).exists()
}

const NOT_THERE: &str = "a library it needs is not there: ";

#[test]
fn a_library_is_looked_for_where_the_loader_does() {
    if !glibc() {
        return;
    }
    let d = Dir::new("libs-where");
    let lib = |name, needs| Made { needs, name, ..Made::default() };
    d.put("a/libzz-a.so", &lib("libzz-a.so.1", &["libzz-b.so"]).bytes());
    let program = Made { needs: &["libzz-a.so"], ..Made::default() };
    let both = "$ORIGIN/../a:${ORIGIN}/../b";
    assert_eq!(d.lacks(&program).unwrap(), format!("{NOT_THERE}libzz-a.so"));
    let b = Some(format!("{NOT_THERE}libzz-b.so, which DIR/bin/../a/libzz-a.so needs"));
    assert_eq!(d.lacks(&Made { rpath: both, ..program }), b);
    d.put("b/libzz-b.so", &lib("", &["libzz-a.so.1"]).bytes());
    assert_eq!(
        d.lacks(&Made { rpath: both, ..program }),
        None,
        "RPATH is for its libraries too, and they may go round"
    );
    assert_eq!(d.lacks(&Made { runpath: both, ..program }), b, "RUNPATH is not");
    assert_eq!(d.lacks(&Made { rpath: both, runpath: "$ORIGIN/../a", ..program }), b, "nor RPATH beside it");
    let first = Made { needs: &["libzz-b.so"], runpath: both, ..program };
    assert_eq!(d.lacks(&first).unwrap(), format!("{NOT_THERE}libzz-a.so.1, which DIR/bin/../b/libzz-b.so needs"));
    let known = Made { needs: &["libzz-a.so", "libzz-b.so"], runpath: both, ..program };
    assert_eq!(d.lacks(&known), None, "already there by the name asked, and by the one it says it has");
    let whole = format!("{}/b/../a/libzz-a.so", d.0.display());
    assert_eq!(d.lacks(&Made { needs: &[&whole], rpath: both, ..program }), None, "a path");
    // A link starts the program where that is.
    fs::create_dir(d.0.join("far")).unwrap();
    std::os::unix::fs::symlink("../bin/p", d.0.join("far/p")).unwrap();
    let f = fs::File::open(d.0.join("bin/p")).unwrap();
    let mut e = Elf::new(&f).unwrap();
    e.segments().unwrap();
    assert_eq!(Libs::default().lacking(&mut e, d.0.join("far/p").to_str().unwrap(), LOADER), None);
}

#[test]
fn nothing_is_told_where_something_is_not_known() {
    if !glibc() {
        return;
    }
    let d = Dir::new("libs-silent");
    let program = Made { needs: &["libzz-a.so"], rpath: "$ORIGIN/../a:$ORIGIN/../b", ..Made::default() };
    assert!(d.lacks(&program).is_some());
    for rpath in ["$ORIGIN/$LIB", "/opt/$PLATFORM", "lib", "/opt:", "$ORIGINAL/x"] {
        assert_eq!(d.lacks(&Made { rpath, ..program }), None, "{rpath}");
    }
    for more in [[(0x6fff_fffb, 0x800)], [(0x7fff_ffff, 1)], [(0x7fff_fffd, 1)]] {
        assert_eq!(d.lacks(&Made { more: &more, ..program }), None, "{more:x?}");
    }
    d.put("a/libzz-a.so", b"\x7fELF");
    assert_eq!(d.lacks(&program), None, "damaged");
    d.put("a/libzz-a.so", b"a text, as a linker script is");
    assert_eq!(d.lacks(&program), None);
    d.put("a/libzz-a.so", &Made { narrow: true, ..Made::default() }.bytes());
    assert!(d.lacks(&program).is_some(), "of another machine, which the loader passes by");
    d.put("b/glibc-hwcaps/x86-64-v3/libzz-a.so", &Made::default().bytes());
    assert_eq!(d.lacks(&program), None, "only for some processors");
    fs::remove_dir_all(d.0.join("b")).unwrap();
    std::os::unix::fs::symlink("b", d.0.join("b")).unwrap();
    assert!(d.lacks(&program).is_some(), "a link to itself leads to nothing");
    let mode = |p: &str, m| fs::set_permissions(d.0.join(p), fs::Permissions::from_mode(m)).unwrap();
    for (m, told) in [(0o4755, false), (0o2755, false), (0o755, true)] {
        mode("bin/p", m);
        assert_eq!(d.asks(&mut Libs::default()).is_some(), told, "{m:o}");
    }
    mode("a", 0);
    // Root goes in all the same.
    let shut = fs::read_dir(d.0.join("a")).is_err();
    assert_eq!(d.lacks(&program).is_none(), shut);
    mode("a", 0o755);
}

#[test]
fn versions_that_a_library_does_not_have() {
    if !glibc() {
        return;
    }
    let d = Dir::new("libs-versions");
    let lib = Made { has: &[7, 8, 9], ..Made::default() };
    d.put("a/libzz-a.so", &lib.bytes());
    let wants = [("libzz-a.so", "ZZ_9", 9, false), ("libzz-a.so", "ZZ_10", 10, true)];
    let program = Made { needs: &["libzz-a.so"], runpath: "$ORIGIN/../a", wants: &wants, ..Made::default() };
    assert_eq!(d.lacks(&program), None, "one it has, and one it can do without");
    let wants = [wants[0], ("libzz-a.so", "ZZ_10", 10, false)];
    let program = Made { wants: &wants, ..program };
    let not = "needs ZZ_10, which DIR/bin/../a/libzz-a.so does not have";
    assert_eq!(d.lacks(&program).unwrap(), format!("it {not}"));
    d.put("a/libzz-b.so", &Made { runpath: "$ORIGIN", ..program }.bytes());
    let other = Made { needs: &["libzz-b.so"], wants: &[], ..program };
    assert_eq!(d.lacks(&other).unwrap(), format!("its library DIR/bin/../a/libzz-b.so {not}"));
    d.put("a/tls/libzz-a.so", &lib.bytes());
    assert_eq!(d.lacks(&program), None, "another one may be taken");
    fs::remove_dir_all(d.0.join("a/tls")).unwrap();
    assert!(d.lacks(&program).is_some());
    d.put("a/libzz-a.so", &Made::default().bytes());
    assert_eq!(d.lacks(&program), None, "of one without any, the loader asks none");
}

#[test]
fn words_of_any_size_and_order() {
    let d = Dir::new("libs-words");
    let has = [0x0102_0304, 5];
    let wants = [("libc.so.6", "V_1", 0x0a0b_0c0d, false), ("libm.so.6", "V_2", 3, true)];
    for (narrow, big) in [(false, false), (true, false), (false, true), (true, true)] {
        let made = Made {
            needs: &["libc.so.6", "libm.so.6"],
            name: "me",
            rpath: "/r",
            has: &has,
            wants: &wants,
            narrow,
            big,
            ..Made::default()
        };
        d.put("p", &made.bytes());
        let f = fs::File::open(d.0.join("p")).unwrap();
        let mut e = Elf::new(&f).unwrap();
        e.segments().unwrap();
        assert_eq!((e.machine, e.wide, e.big), (MACHINE.into(), !narrow, big));
        let n = e.needs().unwrap();
        assert_eq!(n.libraries, made.needs);
        assert_eq!((n.name.unwrap(), n.dirs.unwrap(), n.handed_on, n.odd), ("me".into(), "/r".into(), true, false));
        assert_eq!(n.has.unwrap(), [0x0102_0304, 5]);
        assert_eq!((n.wants[0].0.as_str(), n.wants[0].1[0].sum, n.wants[1].1.len()), ("libc.so.6", 0x0a0b_0c0d, 0));
        assert_eq!(e.text(n.wants[0].1[0].name).unwrap(), "V_1");
    }
}

#[test]
fn files_that_make_no_sense() {
    let d = Dir::new("libs-odd");
    let wants = [("libzz-a.so", "ZZ_1", 1, false), ("libzz-a.so", "ZZ_2", 2, false)];
    let made = Made {
        needs: &["libzz-a.so"],
        name: "libzz-a.so",
        rpath: "$ORIGIN",
        has: &[1, 2],
        wants: &wants,
        ..Made::default()
    };
    let good = made.bytes();
    let ask = |b: &[u8]| {
        // It is the program, and the library that this one needs.
        d.put("bin/p", b);
        d.put("bin/libzz-a.so", b);
        d.asks(&mut Libs::default())
    };
    assert_eq!(ask(&good), None);
    for len in 0..good.len() {
        ask(&good[..len]);
    }
    for at in 4..good.len() {
        for x in [0, 1, 2, 0x10, 0x7f, 0xff] {
            let mut b = good.clone();
            b[at] = x;
            ask(&b);
            // The highest bytes too.
            if let Some(b) = b.get_mut(at..at + 8).filter(|_| at % 8 == 0) {
                b.fill(x);
            }
            ask(&b);
        }
    }
    // A name without an end, and lists that never end, are more than any file has.
    let mut long = Made { needs: &vec!["x"; 5000], ..Made::default() }.bytes();
    d.put("p", &long);
    let needs = |name: &str| {
        let f = fs::File::open(d.0.join(name)).unwrap();
        let mut e = Elf::new(&f).unwrap();
        e.segments().unwrap();
        e.needs().is_some()
    };
    assert!(!needs("p"));
    long = Made { name: &"x".repeat(1 << 17), ..Made::default() }.bytes();
    d.put("p", &long);
    assert!(!needs("p"));
}
