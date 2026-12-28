//! One file under several spellings, moved aside by dpkg, or in a directory the cache has or lacks.

use super::*;

#[test]
fn a_diverted_file_belongs_to_the_package_that_put_it_there() {
    // Whatever order the lists are read in: each package takes its turn at diverting.
    for (by, other) in [("aaa", "zzz"), ("zzz", "aaa")] {
        let d = Root::new(&format!("divert-{by}"));
        d.write("var/lib/dpkg/status", stanza(by, "installed", "1", "") + &stanza(other, "installed", "2", ""));
        for p in [by, other] {
            d.write(&format!("var/lib/dpkg/info/{p}.list"), "/usr/bin/tac\n");
        }
        let files = ["usr/bin/tac", "usr/bin/tac.real"];
        settle();
        let (_, cache) = d.owners(&files, "");
        d.write("var/lib/dpkg/diversions", format!("/usr/bin/tac\n/usr/bin/tac.real\n{by}\n"));
        assert_eq!(d.owners(&files, &cache.unwrap()).0, [format!("{by} 1"), format!("{other} 2")]);
    }
}

#[test]
fn a_path_is_found_however_it_is_spelled() {
    let d = Root::new("spelling");
    d.write("var/lib/pacman/local/systemd-1-1/files", "%FILES%\nusr/lib/systemd/systemd\n");
    d.write("var/lib/pacman/local/apt-2-1/files", "%FILES%\nlib/apt/http\n");
    fs::create_dir_all(d.0.join("usr/lib/systemd")).unwrap();
    fs::create_dir_all(d.0.join("usr/lib/apt")).unwrap();
    symlink("lib", d.0.join("usr/lib64")).unwrap();
    symlink("usr/lib", d.0.join("lib")).unwrap();
    for p in ["usr/lib/systemd/systemd", "usr/lib64/systemd/systemd", "usr/lib/systemd/../systemd/systemd"] {
        assert_eq!(d.owners(&[p], "").0, ["systemd 1-1"], "{p}");
    }
    for p in ["lib/apt/http", "usr/lib/apt/http"] {
        assert_eq!(d.owners(&[p], "").0, ["apt 2-1"], "{p}: listed as /lib, on a merged /usr");
    }
}

#[test]
fn programs_of_a_package_follow_path_and_not_what_was_asked_before() {
    let d = Root::new("programs");
    d.write("var/lib/pacman/local/a-1-1/files", "%FILES%\nusr/bin/x\nusr/games/y\nusr/lib/a.so\n");
    fs::create_dir_all(d.0.join("usr/games")).unwrap();
    fs::create_dir_all(d.0.join("usr/lib")).unwrap();
    settle();
    let cache = d.owners(&["usr/lib/a.so"], "").1.unwrap();
    assert_eq!(d.named(&["a"], &cache), (vec!["a 1-1 /usr/bin/x".into()], None), "a library is no program");
    let ((p, _), new) = named(&d.0, &["a"], &["/usr/games".into()], &cache);
    assert_eq!(p[0].as_ref().unwrap().programs, ["/usr/bin/x", "/usr/games/y"], "PATH has a directory the cache lacks");
    assert!(new.is_some());
}

#[test]
fn versions_side_by_side_are_all_told() {
    let d = Root::new("side");
    d.write(
        "lib/apk/db/installed",
        "P:kernel\nV:7.3.6\n\nP:kernel\nV:7.2.1\nF:usr/bin\nR:k\n\nP:kernel\nV:7.3.6\nF:usr/bin\nR:k\n\n",
    );
    let ((p, whole), _) = named(&d.0, &["kernel"], &[], "");
    let p = p[0].as_ref().unwrap();
    let last = ("7.3.6", &["7.2.1".to_owned()][..], true);
    assert_eq!((&p.version[..], &p.others[..], whole), last, "the one its program is of first");
}

/// The version told is that of the program told, whatever order versions and names have.
#[test]
fn the_version_that_owns_the_first_program_goes_first() {
    let d = Root::new("order");
    let one = |n: &str, v: u8, f: &str| format!("P:{n}\nV:{v}\nF:usr/bin\n{f}\n\n");
    let db = [
        one("foo", 1, "R:foo21"),
        one("foo", 2, "R:foo9\nR:foo8\nR:foo7\nR:foo6\nR:foo5\nR:foo2\nR:foo4\nR:foo3"),
        one("Bar", 1, "R:zb"),
        one("bar", 2, "R:ab"),
    ];
    d.write("lib/apk/db/installed", db.concat() + "P:BAR\nV:1\n\nP:foo\nV:0\n\n");
    settle();
    let ((cold, _), cache) = named(&d.0, &["foo", "bar"], &[], "");
    let (warm, _) = named(&d.0, &["foo", "bar"], &[], &cache.unwrap());
    for p in [cold, warm.0] {
        let said =
            |i: usize| p[i].as_ref().map(|p| (&p.name[..], &p.version[..], p.others.join(" "), &p.programs[0][..]));
        assert_eq!(said(0), Some(("foo", "2", "1 0".into(), "/usr/bin/foo2")));
        assert_eq!(said(1), Some(("bar", "2", "1".into(), "/usr/bin/ab")), "each version once");
    }
    assert!(warm.1, "a cache is only kept of what was read whole");
}

/// A file list that ends in zeros after a power cut, and a name with the separator of the cache in it.
#[test]
fn odd_bytes_hide_no_package_and_find_none() {
    let d = Root::new("odd");
    d.write("var/lib/pacman/local/zlib-1.3-1/files", "%FILES%\nusr/\n");
    d.write("var/lib/pacman/local/bad-1-1/files", "%FILES%\nusr/bin/ba\0\0\0\0");
    d.write("var/lib/pacman/local/git-2-1/files", "%FILES%\nusr/bin/git\n");
    settle();
    let asked = ["zlib", "bad", "git\x1fgit", "git"];
    let want = ["zlib 1.3-1 ", "bad 1-1 ", "", "git 2-1 /usr/bin/git"].map(str::to_owned).to_vec();
    let (o, cache) = d.named(&asked, "");
    assert_eq!(o, want);
    assert_eq!(d.named(&asked, &cache.unwrap()), (want, None), "from the cache");
}

#[test]
fn a_database_not_read_whole_says_so() {
    let d = Root::new("part");
    d.write("var/lib/pacman/local/zlib-1-1/files", "%FILES%\n");
    let whole = || named(&d.0, &["zlib", "gone"], &[], "").0.1;
    assert!(whole());
    fs::create_dir_all(d.0.join("var/lib/pacman/local/half-1-1")).unwrap();
    assert!(!whole(), "a package without its file list");
    fs::remove_dir_all(d.0.join("var/lib/pacman/local/half-1-1")).unwrap();
    // A directory where a file belongs cannot be read, by root either.
    fs::create_dir_all(d.0.join("var/lib/dpkg/status")).unwrap();
    assert!(!whole(), "a database that is there and cannot be read");
}

#[test]
fn a_flood_of_directories_does_not_stay() {
    let d = Root::new("flood");
    d.write("var/lib/pacman/local/a-1-1/files", "%FILES%\nusr/bin/a\nusr/lib/d7/x\n");
    let paths: Vec<String> = (0..100).map(|i| format!("usr/lib/d{i}/x")).collect();
    for p in &paths {
        d.write(p, "");
    }
    settle();
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    let (o, new) = d.owners(&paths, "");
    assert_eq!((&o[7][..], o.iter().filter(|o| *o != "-").count(), new), ("a 1-1", 1, None), "answered, not kept");
    // One at a time, as an agent asks: the list starts over instead of growing, and the last one asked for is in it.
    let mut text = String::new();
    for p in &paths {
        text = d.owners(&[p], &text).1.expect("a new directory: made again and kept");
        let dirs = open(&text).unwrap().dirs;
        assert!(dirs.len() <= DIRS && dirs.contains(&format!("/{}", &p[..p.len() - 2])), "{}", dirs.len());
    }
}

#[test]
fn what_changes_while_it_is_read_is_read_again() {
    use std::cell::Cell;
    // The stamps after each scan; what was found is the number of the scan.
    let run = |after: [&str; 3]| {
        let n = Cell::new(0);
        let (found, st, same) = steady("a", || after[n.get() - 1].into(), || n.replace(n.get() + 1) + 1);
        (found, st, same)
    };
    assert_eq!(run(["a", "", ""]), (1, "a".into(), true));
    assert_eq!(run(["b", "b", ""]), (2, "b".into(), true));
    assert_eq!(run(["b", "c", "c"]), (3, "c".into(), true));
    assert_eq!(run(["b", "c", "d"]), (3, "c".into(), false), "never still: not vouched for");
}

#[test]
fn a_path_entry_with_a_slash_at_its_end() {
    let dirs = ["/usr/lib/zz/", "/usr/bin/", "/", "/usr/lib/zz"].map(str::to_owned);
    assert_eq!(others(dirs.into_iter()), ["/usr/lib/zz", "/usr/lib/zz"]);
}

#[test]
fn only_directories_a_package_can_fill_are_indexed() {
    let dirs =
        ["/usr/bin", "/usr/bin/core_perl", "/opt/x", "/usr/local/games", "/home/u/p/node_modules/.bin", "/tmp/s1"];
    assert_eq!(others(dirs.map(str::to_owned).into_iter()), ["/usr/bin/core_perl", "/opt/x"]);
}

/// "name version" of all that is installed, in order, and the new cache.
fn all(root: &Path, text: &str) -> (Option<Vec<String>>, Option<String>) {
    let (all, new) = all::all_at(root, &[], open(text), &Now::at(root));
    let line = |mut v: Vec<all::Installed>| {
        v.sort();
        v.into_iter().map(|(n, v, _)| format!("{n} {v}")).collect()
    };
    (all.ok().map(line), new)
}

#[test]
fn all_that_is_installed_is_told_whole_or_not_at_all() {
    let d = Root::new("all");
    assert_eq!(all(&d.0, "").0, Some(vec![]), "no database is no package");
    // More than one block of the index, so that the first packages share theirs with paths and the rest do not.
    let names: Vec<String> = (0..3000).map(|i| format!("p{i:04}")).collect();
    let stanzas = names.iter().map(|n| stanza(n, "installed", "1:2-3", "")).collect::<String>();
    d.write("var/lib/dpkg/status", stanzas + &stanza("left", "config-files", "1", ""));
    for n in names.iter().step_by(3) {
        d.write(&format!("var/lib/dpkg/info/{n}.list"), format!("/usr/bin/{n}\n"));
    }
    d.write("var/lib/pacman/local/Zlib-1-1/files", "%FILES%\n");
    settle();
    let want: Vec<String> =
        [String::from("Zlib 1-1")].into_iter().chain(names.iter().map(|n| format!("{n} 1:2-3"))).collect();
    let (first, cache) = all(&d.0, "");
    assert_eq!(first.as_ref(), Some(&want));
    let cache = cache.expect("kept");
    assert_eq!(all(&d.0, &cache), (Some(want), None), "from the cache");
    // At work: files come before the database says so.
    let why = |text: &str| all::all_at(&d.0, &[], open(text), &Now::at(&d.0)).0.unwrap_err();
    d.write("var/lib/pacman/db.lck", "");
    assert_eq!(why(&cache), "a package manager is at work");
    fs::remove_file(d.0.join("var/lib/pacman/db.lck")).unwrap();
    d.write("var/lib/dpkg/updates/0001", "");
    assert_eq!(why(&cache), "a package manager is at work");
    fs::remove_file(d.0.join("var/lib/dpkg/updates/0001")).unwrap();
    // A database that does not open is not one without packages.
    d.write("var/lib/rpm/rpmdb.sqlite", "SQLite");
    assert_eq!(why(&cache), "a package database could not be read whole");
    fs::remove_file(d.0.join("var/lib/rpm/rpmdb.sqlite")).unwrap();
    assert!(all(&d.0, &cache).0.is_some());
    // Nor the second time: what was read without it is not kept.
    d.write("var/lib/rpm/rpmdb.sqlite", "SQLite");
    let (first, kept) = all(&d.0, "");
    assert_eq!((first, kept.is_none()), (None, true), "kept without rpm's");
    fs::remove_file(d.0.join("var/lib/rpm/rpmdb.sqlite")).unwrap();
    // One without its file list: something is not known, so nothing is named.
    fs::create_dir_all(d.0.join("var/lib/pacman/local/half-1-1")).unwrap();
    assert_eq!(all(&d.0, &cache).0, None);
}

#[test]
fn what_someone_asked_for_before_is_no_part_of_all() {
    let d = Root::new("asked");
    d.write("var/lib/pacman/local/a-1-1/files", "%FILES%\nusr/bin/x\nusr/lib/zz/y\n");
    fs::create_dir_all(d.0.join("usr/lib/zz")).unwrap();
    settle();
    let cache = d.owners(&["usr/lib/zz/y"], "").1.unwrap();
    let files =
        |text: &str, dirs: &[String]| all::all_at(&d.0, dirs, open(text), &Now::at(&d.0)).0.unwrap().remove(0).2;
    assert_eq!((files("", &[]), files(&cache, &[])), (vec!["/usr/bin/x".into()], vec!["/usr/bin/x".into()]));
    assert_eq!(files(&cache, &["/usr/lib/zz".into()]), ["/usr/bin/x", "/usr/lib/zz/y"]);
}

#[test]
fn a_lock_that_apk_or_rpm_holds_is_seen_in_the_kernels_list() {
    use std::os::unix::fs::MetadataExt as _;
    for lock in ["lib/apk/db/lock", "var/lib/rpm/.rpm.lock"] {
        let d = Root::new("held");
        d.write(lock, "");
        let ino = fs::metadata(d.0.join(lock)).unwrap().ino();
        let held = |how: &str, ino: u64| {
            let line =
                format!("1: POSIX  ADVISORY  READ 7 00:1f:9 0 EOF\n2: FLOCK  ADVISORY  {how} 42 00:2f:{ino} 0 EOF\n");
            all::held(&d.0, line.as_bytes())
        };
        assert!(held("WRITE", ino), "{lock}");
        // And in the list itself, while this process has it.
        let f = fs::File::options().write(true).open(d.0.join(lock)).unwrap();
        let why = || all::all_at(&d.0, &[], open(""), &Now::at(&d.0)).0.err();
        assert_eq!(why(), None, "{lock}");
        crate::sys::call::lock(&f, true).unwrap();
        assert_eq!(why(), Some("a package manager is at work"), "{lock}");
        assert!(!held("READ", ino) && !held("WRITE", ino + 1) && !all::held(&d.0, b""));
    }
}

/// One half of dpkg's database without the other gives an answer for some packages: never one for all.
#[test]
fn half_a_database_is_not_a_whole_one() {
    let d = Root::new("half");
    let whole = || db::scan(&d.0, &[]).whole;
    assert!(whole(), "none at all is no half");
    d.write("var/lib/dpkg/status", stanza("a", "installed", "1", ""));
    assert!(!whole(), "no list of files");
    d.write("var/lib/dpkg/info/a.list", "/usr/bin/a\n");
    assert!(whole());
    d.write("var/lib/dpkg/status", "");
    assert!(!whole(), "emptied");
    fs::remove_file(d.0.join("var/lib/dpkg/status")).unwrap();
    assert!(!whole(), "gone");
}

/// What is said when no package can be told for anything.
#[test]
fn blind_says_whether_there_is_nothing_or_nothing_it_can_read() {
    let d = Root::new("blind");
    let blind = || super::super::blind(&d.0).unwrap_or_default();
    assert_eq!(blind(), "no package database was found");
    d.write("var/db/xbps/pkgdb.plist", "");
    assert_eq!(blind(), "xbps packages are not read");
    fs::remove_dir_all(d.0.join("var/db")).unwrap();
    d.write("var/db/pkg/app-shells/bash-5.3/PF", "bash-5.3");
    assert_eq!(blind(), "Portage packages are not read");
    fs::remove_dir_all(d.0.join("var/db")).unwrap();
    d.write("nix/var/nix/db/x", "");
    assert_eq!(blind(), "Nix packages are not read");
    fs::remove_dir_all(d.0.join("nix")).unwrap();
    d.write("var/lib/x", "");
    if crate::sys::call::geteuid() != 0 {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = |m| fs::set_permissions(d.0.join("var/lib"), fs::Permissions::from_mode(m)).unwrap();
        mode(0);
        assert_eq!(blind(), super::super::PART, "nor is rpm there because nobody can look");
        mode(0o755);
    }
    d.write("var/lib/dpkg/status", "");
    assert_eq!(blind(), "");
}
