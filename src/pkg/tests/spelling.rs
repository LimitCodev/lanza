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
