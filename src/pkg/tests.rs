//! Tests of the package databases and their cache, on made-up roots.

use super::*;
use std::{
    os::unix::fs::{PermissionsExt as _, symlink},
    path::PathBuf,
    thread::sleep,
    time::Duration,
};

/// An empty directory to build a root in, removed at the end of the test.
struct Root(PathBuf);

impl Root {
    fn new(name: &str) -> Self {
        let p = fs::canonicalize(std::env::temp_dir()).unwrap();
        let p = p.join(format!("lsinstalled-pkg-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(p.join("usr/bin")).unwrap();
        Root(p)
    }

    fn write(&self, p: &str, t: impl AsRef<[u8]>) {
        let p = self.0.join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }

    /// `p` as a caller names it: under this root.
    fn at(&self, p: &str) -> String {
        self.0.join(p).to_string_lossy().into_owned()
    }

    /// "package version" of each path in `paths`, and the new cache.
    fn owners(&self, paths: &[&str], text: &str) -> (Vec<String>, Option<String>) {
        let paths: Vec<String> = paths.iter().map(|p| self.at(p)).collect();
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        let (o, new) = owners_or_targets(&self.0, &paths, &[], open(text), &Now::at(&self.0));
        (o.into_iter().map(|o| o.map_or("-".into(), |(n, v)| format!("{n} {v}"))).collect(), new)
    }

    /// "package version programs" of each package in `names`, and the new cache.
    fn named(&self, names: &[&str], text: &str) -> (Vec<String>, Option<String>) {
        let ((p, _), new) = named(&self.0, names, &[], text);
        let line = |p: Package| format!("{} {} {}", p.name, p.version, p.programs.join(","));
        (p.into_iter().map(|p| p.map(line).unwrap_or_default()).collect(), new)
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn open(text: &str) -> Option<Index<'_>> {
    Index::open(Source::Text(text))
}

/// `named_at` and `owners_at` with a cache of this text.
fn named(root: &Path, names: &[&str], path: &[String], text: &str) -> (Named, Option<String>) {
    named_at(root, names, path, open(text), &Now::at(root))
}

fn owners_at(root: &Path, paths: &[&str], path: &[String], text: &str) -> (Vec<Owner>, Option<String>) {
    super::owners_at(root, paths, path, open(text).as_mut(), &Now::at(root))
}

/// Lets what was just written grow old enough for a stamp to vouch for it.
fn settle() {
    sleep(Duration::from_millis(30));
}

fn stanza(name: &str, state: &str, version: &str, more: &str) -> String {
    format!("Package: {name}\nStatus: install ok {state}\nVersion: {version}\n{more}\n")
}

#[test]
fn reads_pacman_and_dpkg_and_resolves_merged_usr() {
    let dir = Root::new("both");
    let root = dir.0.clone();
    let w = |p: &str, t: &str| dir.write(p, t);
    fs::create_dir_all(root.join("usr/sbin")).unwrap();
    fs::create_dir_all(root.join("usr/lib/perl/x")).unwrap();
    symlink("usr/bin", root.join("bin")).unwrap();
    w(
        "var/lib/pacman/local/ripgrep-all-14.1.0-2/files",
        "%FILES%\nusr/\nusr/bin/\nusr/bin/rga\nusr/share/doc/x\n\n%BACKUP%\nusr/bin/no\n",
    );
    w("var/lib/pacman/local/broken/files", "%FILES%\nusr/bin/zz\n");
    w(
        "var/lib/dpkg/status",
        "Package: coreutils\nStatus: install ok installed\nVersion: 9.4-3\n\n\
         Package: perl\nVersion: 5.38\nStatus: install ok installed\n\n\
         Package: zlib1g\nStatus: install ok installed\nVersion: 1.3\n\n\
         Package: gone\nStatus: deinstall ok config-files\nVersion: 1\n",
    );
    w("var/lib/dpkg/info/coreutils:amd64.list", "/.\n/bin\n/bin/ls\n/usr/sbin/chroot\n");
    w("var/lib/dpkg/info/zlib1g.list", "/usr/lib/libz.so.1\n");
    w("var/lib/dpkg/info/gone.list", "/usr/bin/gone\n");
    w("var/lib/dpkg/info/perl.list", "/usr/lib/perl/ptar\n/usr/lib/perl/x/no\n");
    let db = db::scan(&root, &["/usr/lib/perl".into()]);
    let o = &db.owners;
    let at = |p: &str| {
        let (d, n) = p.rsplit_once('/').unwrap();
        o.get(&(dir_key(&root, &root.join(d)).unwrap() + n)).map(|(n, v)| format!("{n} {v}"))
    };
    assert_eq!(at("usr/bin/rga").as_deref(), Some("ripgrep-all 14.1.0-2"));
    assert_eq!(at("usr/bin/ls").as_deref(), Some("coreutils 9.4-3"), "dpkg lists /bin/ls; /bin is a link");
    assert_eq!(at("bin/ls"), at("usr/bin/ls"));
    assert_eq!(at("usr/lib/perl/ptar").as_deref(), Some("perl 5.38"), "a PATH directory not named bin");
    assert_eq!(o.len(), 4, "{o:?}: no docs, no %BACKUP%, no package that is not installed, no other dir");
    let st = stamps(&root);
    let all: HashSet<&str> = o.keys().map(String::as_str).collect();
    let text = index::render(&st, &[], &db);
    assert_eq!(open(&text).unwrap().owners(&all).as_ref(), Some(o));
    let one = HashSet::from(["/usr/bin/ls"]);
    assert_eq!(open(&text).unwrap().owners(&one).unwrap().len(), 1, "keeps only what was asked");
    w("var/lib/pacman/local/new-1-1/files", "%FILES%\nusr/bin/new\n");
    assert_ne!(stamps(&root), st, "installing a package changes the stamp");
    assert!(!usable(&open(&text).unwrap(), &[], &Now::at(&root)));

    // An app binary outside every indexed directory is indexed once asked for, and stays.
    w("var/lib/pacman/local/firefox-146.0-1/files", "%FILES%\nusr/lib/firefox/firefox\n");
    fs::create_dir_all(root.join("usr/lib/firefox")).unwrap();
    settle();
    let (ff, rg) = ("/usr/lib/firefox/firefox", "/usr/bin/rga");
    let fake = |p: &str| root.join(p.trim_start_matches('/')).to_string_lossy().into_owned();
    let (ff, rg) = (fake(ff), fake(rg));
    let got = |r: Vec<Option<(String, String)>>| r.into_iter().map(|o| o.map(|(n, _)| n)).collect::<Vec<_>>();
    let (r, c1) = owners_at(&root, &[&rg], &[], "");
    assert_eq!(got(r), [Some("ripgrep-all".into())]);
    let c1 = c1.expect("built");
    let (r, c2) = owners_at(&root, &[&ff, &rg], &[], &c1);
    assert_eq!(got(r), [Some("firefox".into()), Some("ripgrep-all".into())]);
    let c2 = c2.expect("rebuilt: a new directory");
    let (r, c3) = owners_at(&root, &[&rg], &[], &c2);
    assert_eq!((got(r), c3), (vec![Some("ripgrep-all".into())], None), "the cache answers");
    let (r, c4) = owners_at(&root, &[&ff], &[], &c2);
    assert_eq!((got(r), c4), (vec![Some("firefox".into())], None), "the app directory stayed");
    fs::create_dir_all(root.join("usr/lib/other")).unwrap();
    let (_, c5) = owners_at(&root, &[&fake("/usr/lib/other/x")], &[], &c2);
    let (r, c6) = owners_at(&root, &[&ff], &[], &c5.expect("rebuilt: another directory"));
    assert_eq!((got(r), c6), (vec![Some("firefox".into())], None), "a second app directory kept the first");
    let ask = |names: &[&str], text: &str| {
        let (p, new) = dir.named(names, text);
        (p, new.is_some())
    };
    let want = ["ripgrep-all 14.1.0-2 /usr/bin/rga", "zlib1g 1.3 ", "", ""].map(str::to_owned).to_vec();
    assert_eq!(ask(&["Ripgrep-All", "zlib1g", "gone", "P"], &c2), (want.clone(), false), "from the cache, any case");
    assert_eq!(ask(&["ripgrep-all", "zlib1g", "gone", "P"], &c2[..c2.len() - 3]), (want, true), "cut short: rebuilt");
    let stale = c2.replacen(&stamps(&root), "old", 1);
    let ff = vec!["firefox 146.0-1 ".to_owned()];
    assert_eq!(ask(&["firefox"], &stale), (ff, true), "rebuilt; an app directory is not on PATH");
}

/// Every state with files on disk counts, whatever dpkg was doing; the journal is newer than `status`; a `.list` is
/// named with its architecture only when several can be installed together.
#[test]
fn dpkg_states_journal_and_architectures() {
    let d = Root::new("dpkg");
    let same = |a: &str| format!("Architecture: {a}\nMulti-Arch: same\n");
    let states = ["installed", "triggers-pending", "triggers-awaited", "half-configured", "unpacked", "half-installed"];
    let mut db: String = states.iter().map(|s| stanza(s, s, "1", "Architecture: amd64\n")).collect();
    db += &stanza("old", "config-files", "1", "");
    db += &stanza("tool", "installed", "1", "");
    db += &stanza("leaving", "installed", "1", "");
    db += &stanza("libc", "installed", "2", &same("amd64"));
    db += &stanza("libc", "installed", "3", &same("i386"));
    d.write("var/lib/dpkg/status", &db);
    for s in states.iter().chain(&["old", "tool", "leaving"]) {
        d.write(&format!("var/lib/dpkg/info/{s}.list"), format!("/usr/bin/{s}\n"));
    }
    d.write("var/lib/dpkg/info/libc:amd64.list", "/usr/bin/ldd\n");
    d.write("var/lib/dpkg/info/libc:i386.list", "/usr/bin/ldd32\n");
    fs::create_dir_all(d.0.join("var/lib/dpkg/updates")).unwrap();
    settle();
    let paths = states.map(|s| format!("usr/bin/{s}"));
    let (o, new) = d.owners(&paths.iter().map(String::as_str).collect::<Vec<_>>(), "");
    assert_eq!(o, states.map(|s| format!("{s} 1")));
    let cache = new.expect("dpkg at rest: cached");
    let asked = ["usr/bin/old", "usr/bin/tool", "usr/bin/leaving", "usr/bin/ldd", "usr/bin/ldd32"];
    assert_eq!(
        d.owners(&asked, &cache),
        (["-", "tool 1", "leaving 1", "libc 2", "libc 3"].map(Into::into).into(), None)
    );

    // A dpkg at work, or killed: numbered files, applied in order, and the one being written, which is not read.
    d.write("var/lib/dpkg/updates/0001", stanza("tool", "unpacked", "3", ""));
    d.write("var/lib/dpkg/updates/0000", stanza("tool", "half-installed", "2", ""));
    d.write("var/lib/dpkg/updates/0002", "Package: leaving\nStatus: deinstall ok not-installed\n");
    d.write("var/lib/dpkg/updates/0003", stanza("libc", "config-files", "3", &same("i386")));
    d.write("var/lib/dpkg/updates/tmp.i", stanza("tool", "installed", "9", ""));
    settle();
    let (o, new) = d.owners(&asked, &cache);
    assert_eq!(o, ["-", "tool 3", "-", "libc 2", "-"], "the cache from before the journal is not used");
    assert_eq!(new, None, "nor is one written while dpkg works");
}

#[test]
fn reads_apk() {
    for (n, db) in ["lib/apk/db/installed", "usr/lib/apk/db/installed"].into_iter().enumerate() {
        let d = Root::new(&format!("apk{n}"));
        d.write(
            db,
            "C:Q1x=\nP:busybox\nV:1.37.0-r30\nA:x86_64\nF:bin\nR:busybox\na:0:0:755\nF:etc\nR:securetty\n\n\
             C:Q1y=\nP:musl\nV:1.2.5-r21\nF:lib\nR:libc.musl-x86_64.so.1\n\n\
             C:Q1z=\nP:ripgrep\nV:15.1.0-r0\nF:usr\nF:usr/bin\nR:rg\n\n",
        );
        d.write("bin/busybox", "");
        symlink("/bin/busybox", d.0.join("bin/ls")).unwrap();
        settle();
        let (o, new) = d.owners(&["bin/busybox", "usr/bin/rg", "bin/securetty"], "");
        assert_eq!(o, ["busybox 1.37.0-r30", "ripgrep 15.1.0-r0", "-"]);
        let want = ["musl 1.2.5-r21 ", "ripgrep 15.1.0-r0 /usr/bin/rg", ""].map(str::to_owned).to_vec();
        assert_eq!(d.named(&["musl", "ripgrep", "nope"], &new.unwrap()), (want, None), "from the cache");
    }
}

/// `awk` on Debian, `ls` on Alpine: links made after the package was unpacked, which no file list has.
#[test]
fn a_link_nobody_owns_belongs_to_the_package_of_its_target() {
    let d = Root::new("links");
    d.write("var/lib/pacman/local/mawk-1.3-1/files", "%FILES%\nusr/bin/mawk\n");
    d.write("var/lib/pacman/local/tex-1-1/files", "%FILES%\nusr/lib/tex/run\n");
    d.write("var/lib/pacman/local/compat-1-1/files", "%FILES%\nusr/bin/compat\n");
    for p in ["usr/bin/mawk", "usr/lib/tex/run", "home/u/tool"] {
        d.write(p, "");
    }
    fs::create_dir_all(d.0.join("etc/alternatives")).unwrap();
    symlink(d.0.join("usr/bin/mawk"), d.0.join("etc/alternatives/awk")).unwrap();
    symlink(d.0.join("etc/alternatives/awk"), d.0.join("usr/bin/awk")).unwrap();
    symlink("../lib/tex/run", d.0.join("usr/bin/tex")).unwrap();
    symlink(d.0.join("home/u/tool"), d.0.join("usr/bin/tool")).unwrap();
    symlink("gone", d.0.join("usr/bin/dangling")).unwrap();
    symlink("mawk", d.0.join("usr/bin/compat")).unwrap();
    settle();
    let asked = ["usr/bin/tool", "usr/bin/awk", "usr/bin/tex", "usr/bin/dangling", "usr/bin/compat"];
    let want = ["-", "mawk 1.3-1", "tex 1-1", "-", "compat 1-1"].map(str::to_owned).to_vec();
    let (o, new) = d.owners(&asked, "");
    assert_eq!(o, want, "a link its package lists keeps its own owner");
    assert_eq!(d.owners(&asked, &new.unwrap()), (want, None), "the target's directory is indexed: no second scan");
}

/// One odd byte in one package hides neither the others nor itself.
#[test]
fn bytes_that_are_not_utf8() {
    let d = Root::new("bytes");
    d.write("var/lib/dpkg/status", b"Package: a\nStatus: install ok installed\nMaintainer: Jos\xe9\nVersion: 1\n");
    d.write("var/lib/dpkg/info/a.list", b"/usr/share/doc/\xe9\n/usr/bin/a\n");
    d.write("var/lib/pacman/local/b-1-1/files", b"%FILES%\nusr/share/\xe9\nusr/bin/b\n");
    assert_eq!(d.owners(&["usr/bin/a", "usr/bin/b"], "").0, ["a 1", "b 1-1"]);
}

/// What was read while a package manager worked, or could not be read, is an answer and not a cache.
#[test]
fn an_unsettled_database_is_not_cached() {
    let d = Root::new("unsettled");
    let one = |text: &str| {
        settle();
        let (o, new) = d.owners(&["usr/bin/a"], text);
        (o[0].clone(), new.is_some())
    };
    d.write("var/lib/pacman/local/a-1-1/files", "%FILES%\nusr/bin/a\n");
    let (_, fresh) = d.owners(&["usr/bin/a"], "");
    assert_eq!(fresh, None, "changed just now: another change could leave the same stamp");
    assert_eq!(one(""), ("a 1-1".into(), true));
    d.write("var/lib/pacman/db.lck", "");
    assert_eq!(one(""), ("a 1-1".into(), false), "pacman at work");
    fs::remove_file(d.0.join("var/lib/pacman/db.lck")).unwrap();
    fs::create_dir(d.0.join("var/lib/pacman/local/b-1-1")).unwrap();
    assert_eq!(one(""), ("a 1-1".into(), false), "a package whose file list is not written yet");
    fs::remove_dir(d.0.join("var/lib/pacman/local/b-1-1")).unwrap();
    d.write("var/lib/dpkg/status", stanza("c", "installed", "1", ""));
    let info = d.0.join("var/lib/dpkg/info");
    d.write("var/lib/dpkg/info/c.list", "/usr/bin/c\n");
    assert_eq!(one(""), ("a 1-1".into(), true));
    fs::set_permissions(&info, fs::Permissions::from_mode(0o311)).unwrap();
    let root = fs::read_dir(&info).is_ok(); // root reads everything
    assert_eq!(one(""), ("a 1-1".into(), root), "there and not readable");
    fs::set_permissions(&info, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn says_which_package_manager_is_not_read() {
    let d = Root::new("unread");
    assert_eq!(unread(&d.0), None);
    fs::create_dir_all(d.0.join("var/lib/rpm")).unwrap();
    assert_eq!(unread(&d.0), None, "an empty directory is no database");
    d.write("var/lib/rpm/rpmdb.sqlite", "");
    assert_eq!(unread(&d.0), Some("rpm"));
}

mod distroless;
mod outside;
mod rpm;
mod spelling;
mod text;
mod versions;
