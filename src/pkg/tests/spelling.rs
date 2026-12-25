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
    let ((p, _), new) = named_at(&d.0, &["a"], &["/usr/games".into()], &cache);
    assert_eq!(p[0].as_ref().unwrap().programs, ["/usr/bin/x", "/usr/games/y"], "PATH has a directory the cache lacks");
    assert!(new.is_some());
}

#[test]
fn versions_side_by_side_are_all_told() {
    let d = Root::new("side");
    d.write("lib/apk/db/installed", "P:kernel\nV:7.3.6\n\nP:kernel\nV:7.2.1\n\nP:kernel\nV:7.3.6\n\n");
    let ((p, whole), _) = named_at(&d.0, &["kernel"], &[], "");
    let p = p[0].as_ref().unwrap();
    assert_eq!((&p.version[..], &p.others[..], whole), ("7.2.1", &["7.3.6".to_owned()][..], true));
}

#[test]
fn a_database_not_read_whole_says_so() {
    let d = Root::new("part");
    d.write("var/lib/pacman/local/zlib-1-1/files", "%FILES%\n");
    let whole = || named_at(&d.0, &["zlib", "gone"], &[], "").0.1;
    assert!(whole());
    fs::create_dir_all(d.0.join("var/lib/pacman/local/half-1-1")).unwrap();
    assert!(!whole(), "a package without its file list");
    fs::remove_dir_all(d.0.join("var/lib/pacman/local/half-1-1")).unwrap();
    // A directory where a file belongs cannot be read, by root either.
    fs::create_dir_all(d.0.join("var/lib/dpkg/status")).unwrap();
    assert!(!whole(), "a database that is there and cannot be read");
}
