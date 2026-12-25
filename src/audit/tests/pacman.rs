//! pacman: what is read, what is not, and what is said of each kind of change.

use super::*;
use crate::audit::pacman::audit;
use std::fmt::Write as _;

const DB: &str = "var/lib/pacman/local/tool-1.0-1";

/// A root with one package: a program, a library, a file with a blank in its name, a link, a directory and configuration.
fn installed(name: &str) -> Root {
    let d = Root::new(name);
    d.write(&format!("{DB}/mtree"), "");
    tick();
    d.install("usr/bin/tool", "program");
    d.install("usr/lib/libtool.so", "library");
    d.install("usr/share/a b", "text");
    d.install("etc/tool.conf", "default");
    symlink("tool", d.at("usr/bin/alias")).unwrap();
    record(&d, &["usr/bin/tool", "usr/lib/libtool.so", "usr/share/a b", "etc/tool.conf"]);
    d
}

/// Writes what pacman does: `mtree` was there first and keeps its ctime, or here its content would come too late.
fn record(d: &Root, files: &[&str]) {
    let m = fs::metadata(d.at("usr/bin/tool")).unwrap();
    let mut t = format!(
        "#mtree\n/set type=file uid={} gid={} mode=644\n./.PKGINFO time=1.0 size=1 sha256digest=00\n",
        m.uid(),
        m.gid()
    );
    t += "./usr/bin time=1.0 mode=755 type=dir\n";
    for f in files {
        let b = fs::read(d.at(f)).unwrap();
        let (p, sum) = (f.replace(' ', "\\040"), hex(&of(Algo::Sha256, &b)));
        let _ = writeln!(t, "./{p} time=1600000000.0 mode={:o} size={} sha256digest={sum}", d.mode(f), b.len());
    }
    t += "./usr/bin/alias time=1.0 mode=777 type=link link=tool\n";
    d.write(&format!("{DB}/mtree"), gzip::stored(t.as_bytes()));
    // `mtree` is older than the files on a machine; here they are touched after it, which moves their ctime.
    tick();
    for f in files {
        d.age(f, SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000));
    }
    fs::remove_file(d.at("usr/bin/alias")).unwrap();
    symlink("tool", d.at("usr/bin/alias")).unwrap();
    tick();
    d.write(&format!("{DB}/files"), "%FILES%\nusr/bin/tool\n\n%BACKUP%\netc/tool.conf\t0123\n\n");
}

#[test]
fn what_nobody_changed_is_not_read() {
    let d = installed("pacman-same");
    // The link was just made, with both times at once: where it leads is asked, and so is configuration.
    assert_eq!(d.audit(audit, false), (vec![], [5, 2, 3]));
    assert_eq!(d.audit(audit, true), (vec![], [5, 5, 0]), "all of them when asked to");
}

#[test]
fn every_kind_of_change_is_told() {
    let d = installed("pacman-changed");
    d.forge("usr/bin/tool", "PROGRAM");
    d.write("usr/lib/libtool.so", "longer library");
    d.chmod("usr/share/a b", 0o4755);
    d.write("etc/tool.conf", "edited!");
    fs::remove_file(d.at("usr/bin/alias")).unwrap();
    symlink("/tmp/evil", d.at("usr/bin/alias")).unwrap();
    d.chmod("usr/bin", 0o757);
    let want = [
        "altered usr/bin mode 0757, was 0755",
        "altered usr/bin/alias a link to /tmp/evil, was to tool",
        "altered usr/bin/tool its content differs",
        "altered usr/lib/libtool.so 14 bytes, was 7",
        "altered usr/share/a b mode 4755, was 0644",
        "config etc/tool.conf its content differs",
    ];
    assert_eq!(d.audit(audit, false).0, want);
    assert_eq!(d.audit(audit, true).0, want);
    for p in ["usr/bin/tool", "usr/bin/alias", "usr/lib/libtool.so", "etc/tool.conf"] {
        fs::remove_file(d.at(p)).unwrap();
    }
    symlink("/tmp/evil", d.at("usr/bin/tool")).unwrap();
    d.write("usr/bin/alias", "");
    fs::create_dir(d.at("usr/lib/libtool.so")).unwrap();
    let want = [
        "altered usr/bin mode 0757, was 0755",
        "altered usr/bin/alias not a link, was one to tool",
        "altered usr/bin/tool a link to /tmp/evil, was a file",
        "altered usr/lib/libtool.so not a file any more",
        "altered usr/share/a b mode 4755, was 0644",
        "config etc/tool.conf it is gone",
    ];
    assert_eq!(d.audit(audit, false).0, want);
}

#[test]
fn to_the_last_byte_of_a_large_file() {
    let d = installed("pacman-large");
    let text = "x".repeat(600_000);
    d.write("usr/lib/libtool.so", &text);
    record(&d, &["usr/lib/libtool.so"]);
    assert_eq!(d.audit(audit, true).0, Vec::<String>::new());
    d.forge("usr/lib/libtool.so", &(text[1..].to_owned() + "y"));
    assert_eq!(d.audit(audit, false).0, ["altered usr/lib/libtool.so its content differs"]);
}

#[test]
fn packages_from_before_sha_256() {
    let d = installed("pacman-md5");
    let t = |sum: &[u8]| format!("./usr/bin/tool type=file md5digest={}\n", hex(&of(Algo::Md5, sum)));
    d.write(&format!("{DB}/mtree"), gzip::stored(t(b"program").as_bytes()));
    assert_eq!(d.audit(audit, true), (vec![], [1, 1, 0]));
    d.write(&format!("{DB}/mtree"), gzip::stored(t(b"another").as_bytes()));
    assert_eq!(d.audit(audit, true).0, ["altered usr/bin/tool its content differs"]);
}

#[test]
fn a_copy_of_a_machine_is_read_whole() {
    let d = installed("pacman-copy");
    // What a copy does: every file made now, its mtime set back, the record's too.
    d.age(&format!("{DB}/files"), SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000));
    assert_eq!(d.audit(audit, false), (vec![], [5, 5, 0]));
    d.forge("usr/bin/tool", "PROGRAM");
    d.age(&format!("{DB}/files"), SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000));
    assert_eq!(d.audit(audit, false).0, ["altered usr/bin/tool its content differs"]);
}

#[test]
fn a_record_touched_to_hide_a_change_hides_nothing() {
    let d = installed("pacman-touched");
    d.forge("usr/bin/tool", "PROGRAM");
    // Both ends of the installation moved around the change: the other files are now older than it.
    let t = fs::read(d.at(&format!("{DB}/mtree"))).unwrap();
    d.write(&format!("{DB}/mtree"), t);
    d.forge("usr/bin/tool", "Program");
    tick();
    d.age(&format!("{DB}/files"), SystemTime::now());
    assert_eq!(d.audit(audit, false), (vec!["altered usr/bin/tool its content differs".into()], [5, 5, 0]));
}

#[test]
fn a_file_written_with_no_care_is_read_although_the_times_fit() {
    let d = installed("pacman-both");
    d.write("usr/bin/tool", "PROGRAM");
    tick();
    d.age(&format!("{DB}/files"), SystemTime::now());
    assert_eq!(d.audit(audit, false).0, ["altered usr/bin/tool its content differs"]);
}

#[test]
fn configuration_older_than_the_installation_is_read_alone() {
    let d = installed("pacman-kept");
    let t = fs::read(d.at(&format!("{DB}/mtree"))).unwrap();
    d.write(&format!("{DB}/mtree"), t);
    tick();
    for f in ["usr/bin/tool", "usr/lib/libtool.so", "usr/share/a b"] {
        d.age(f, SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000));
    }
    d.age(&format!("{DB}/files"), SystemTime::now());
    assert_eq!(d.audit(audit, false), (vec![], [5, 2, 3]), "the link and the configuration");
}

#[test]
fn what_was_not_to_be_installed_is_not_missed() {
    let d = installed("pacman-noextract");
    fs::remove_file(d.at("usr/share/a b")).unwrap();
    fs::remove_file(d.at("usr/lib/libtool.so")).unwrap();
    assert_eq!(d.audit(audit, false).0, ["gone usr/lib/libtool.so", "gone usr/share/a b"]);
    d.write("etc/pacman.conf", "[options]\n#NoExtract = usr/lib/*\nNoExtract  = usr/share/* !usr/share/x\n");
    assert_eq!(d.audit(audit, false), (vec!["gone usr/lib/libtool.so".into()], [4, 2, 1]));
    d.write("etc/pacman.conf", "[options]\nInclude = /etc/pacman.d/no.conf\n");
    d.write("etc/pacman.d/no.conf", "NoExtract = usr/share/*\nNoUpgrade = usr/bin/tool\n");
    d.forge("usr/bin/tool", "PROGRAM");
    assert_eq!(d.audit(audit, false).0, ["config usr/bin/tool its content differs", "gone usr/lib/libtool.so"]);
}

#[test]
fn what_this_user_cannot_read_is_said() {
    let d = installed("pacman-unread");
    if crate::sys::call::geteuid() == 0 {
        return; // Root reads all.
    }
    tick();
    d.chmod("usr/bin/tool", 0o000);
    let t = "altered usr/bin/tool mode 0000, was 0644";
    assert_eq!(d.audit(audit, false).0, [t]);
    d.chmod("usr/bin/tool", 0o644);
    d.chmod("usr/share", 0o000);
    assert_eq!(d.audit(audit, false).0, ["unread usr/share/a b this user cannot look there"]);
    d.chmod("usr/share", 0o755);
}

#[test]
fn a_record_that_cannot_be_read_is_not_a_clean_answer() {
    let d = installed("pacman-damaged");
    d.write(&format!("{DB}/mtree"), "not gzip");
    let mut a = Audit::new(&d.0, false);
    audit(&mut a);
    assert!(!a.whole && a.rows.is_empty());
    d.write("var/lib/pacman/db.lck", "");
    audit(&mut a);
    assert!(a.busy);
}

#[test]
fn configuration_that_cannot_be_read_is_no_reason_for_doubt() {
    let d = installed("pacman-secret");
    if crate::sys::call::geteuid() == 0 {
        return;
    }
    let t = "./etc/tool.conf type=file mode=200 size=7 sha256digest=00\n./usr/bin/tool type=file mode=200 size=7 sha256digest=00\n";
    d.write(&format!("{DB}/mtree"), gzip::stored(t.as_bytes()));
    d.chmod("etc/tool.conf", 0o200);
    d.chmod("usr/bin/tool", 0o200);
    let want = ["config etc/tool.conf this user cannot read it", "unread usr/bin/tool this user cannot read it"];
    assert_eq!(d.audit(audit, true).0, want);
}

#[test]
fn a_directory_with_a_link_in_its_place_is_looked_at_where_it_is() {
    let d = installed("pacman-moved");
    let m = fs::metadata(&d.0).unwrap();
    let t = format!("./usr/share type=dir uid={} gid={} mode=755\n", m.uid(), m.gid());
    d.write(&format!("{DB}/mtree"), gzip::stored(t.as_bytes()));
    fs::rename(d.at("usr/share"), d.at("disk")).unwrap();
    symlink(d.at("disk"), d.at("usr/share")).unwrap();
    d.chmod("disk", 0o755);
    assert_eq!(d.audit(audit, false).0, Vec::<String>::new(), "administrators do it to have room");
    d.chmod("disk", 0o777);
    let want = format!("altered usr/share a link to {}, mode 0777, was 0755", d.at("disk").display());
    assert_eq!(d.audit(audit, false).0, [want]);
}

#[test]
fn a_link_that_is_configuration_and_leads_elsewhere_is_not_an_edit() {
    let d = installed("pacman-conf-link");
    d.write(&format!("{DB}/mtree"), gzip::stored(b"./etc/tool.conf type=link link=tool.d/default\n"));
    fs::remove_file(d.at("etc/tool.conf")).unwrap();
    symlink("tool.d/default", d.at("etc/tool.conf")).unwrap();
    assert_eq!(d.audit(audit, false).0, Vec::<String>::new());
    fs::remove_file(d.at("etc/tool.conf")).unwrap();
    symlink("/tmp/evil", d.at("etc/tool.conf")).unwrap();
    assert_eq!(d.audit(audit, false).0, ["altered etc/tool.conf a link to /tmp/evil, was to tool.d/default"]);
}
