//! Tests of the package databases and their cache, on a made-up root with both pacman and dpkg.

use super::*;
use std::os::unix::fs::symlink;

#[test]
fn reads_pacman_and_dpkg_and_resolves_merged_usr() {
    let root = std::env::temp_dir().join(format!("lsinstalled-pkg-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let w = |p: &str, t: &str| {
        let p = root.join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    };
    fs::create_dir_all(root.join("usr/bin")).unwrap();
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
    let (o, bare) = scan(&root, &["/usr/lib/perl".into()]);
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
    assert_eq!(lookup(&render(&st, &[], &o, &bare), &st, &all).as_ref(), Some(&o));
    let one = HashSet::from(["/usr/bin/ls"]);
    assert_eq!(lookup(&render(&st, &[], &o, &bare), &st, &one).map(|t| t.len()), Some(1), "keeps only what was asked");
    w("var/lib/pacman/local/new-1-1/files", "%FILES%\nusr/bin/new\n");
    assert_ne!(stamps(&root), st, "installing a package changes the stamp");
    assert_eq!(lookup(&render(&st, &[], &o, &bare), &stamps(&root), &all), None);

    // An app binary outside every indexed directory is indexed once asked for, and stays.
    w("var/lib/pacman/local/firefox-146.0-1/files", "%FILES%\nusr/lib/firefox/firefox\n");
    fs::create_dir_all(root.join("usr/lib/firefox")).unwrap();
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
        let (p, new) = named_at(&root, names, &[], text);
        let line = |p: Package| format!("{} {} {}", p.name, p.version, p.programs.join(","));
        (p.into_iter().map(|p| p.map(line).unwrap_or_default()).collect::<Vec<_>>(), new.is_some())
    };
    let want = ["ripgrep-all 14.1.0-2 /usr/bin/rga", "zlib1g 1.3 ", "", ""].map(str::to_owned).to_vec();
    assert_eq!(ask(&["Ripgrep-All", "zlib1g", "gone", "P"], &c2), (want.clone(), false), "from the cache, any case");
    assert_eq!(ask(&["ripgrep-all", "zlib1g", "gone", "P"], &c2[..c2.len() - 3]), (want, true), "cut short: rebuilt");
    let stale = c2.replacen(&stamps(&root), "old", 1);
    let ff = vec!["firefox 146.0-1 /usr/lib/firefox/firefox".to_owned()];
    assert_eq!(ask(&["firefox"], &stale), (ff, true), "rebuilt, keeping the app directory");
    fs::remove_dir_all(&root).unwrap();
}
