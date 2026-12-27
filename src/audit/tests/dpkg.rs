//! dpkg: digests in one file, the list in another, configuration in a third, and files moved aside or left out.

use super::*;
use crate::audit::dpkg::{audit, distroless};

const INFO: &str = "var/lib/dpkg/info";

fn installed(name: &str) -> Root {
    let d = Root::new(name);
    let (tool, conf) = (hex(&of(Algo::Md5, b"program")), hex(&of(Algo::Md5, b"default")));
    let status = format!(
        "Package: tool\nStatus: install ok installed\nArchitecture: amd64\nMulti-Arch: same\nVersion: 1:2.0-1\nConffiles:\n \
         /etc/tool.conf {conf}\n /etc/old {conf} obsolete\n /etc/new newconffile\nDescription: x\n\n\
         Package: removed\nStatus: deinstall ok config-files\nVersion: 1\n"
    );
    d.write("var/lib/dpkg/status", status);
    d.install("usr/bin/tool", "program");
    d.install("usr/share/doc/tool", "program");
    d.install("etc/tool.conf", "default");
    d.install("etc/old", "default");
    d.install("etc/new", "x");
    symlink("tool", d.at("usr/bin/alias")).unwrap();
    d.write(&format!("{INFO}/tool:amd64.md5sums"), format!("{tool}  usr/bin/tool\n{tool}  usr/share/doc/tool\n"));
    d.write(&format!("{INFO}/removed.list"), "/usr/bin/never\n");
    tick();
    let list = "/.\n/usr\n/usr/bin\n/usr/bin/tool\n/usr/bin/alias\n/usr/share/doc/tool\n/etc/tool.conf\n/etc/old\n/etc/new\n/var/x\n";
    d.write(&format!("{INFO}/tool:amd64.list"), list);
    d
}

#[test]
fn what_nobody_changed_is_not_read() {
    let d = installed("dpkg-same");
    // The link was just made, with both times at once, and nothing says where it led. Configuration is always read.
    assert_eq!(d.audit(audit, false), (vec![], [6, 2, 3]));
    assert_eq!(d.audit(audit, true), (vec![], [6, 4, 0]));
}

#[test]
fn changes_are_told_and_configuration_apart() {
    let d = installed("dpkg-changed");
    d.forge("usr/bin/tool", "PROGRAM");
    d.forge("etc/tool.conf", "DEFAULT");
    fs::remove_file(d.at("usr/bin/alias")).unwrap();
    fs::remove_file(d.at("etc/old")).unwrap();
    fs::remove_file(d.at("usr/share/doc/tool")).unwrap();
    let mut want = vec![
        "altered usr/bin/tool its content differs",
        "config etc/old it is gone",
        "config etc/tool.conf its content differs",
        "gone usr/bin/alias",
        "gone usr/share/doc/tool",
    ];
    assert_eq!(d.audit(audit, false).0, want);
    d.write(
        "etc/dpkg/dpkg.cfg.d/slim",
        "# x\npath-exclude=/usr/share/doc/*\npath-include=/usr/share/doc/*/copyright\n",
    );
    want.pop();
    assert_eq!(d.audit(audit, false).0, want);
}

#[test]
fn a_directory_gone_with_its_files_is_told_by_them() {
    let d = installed("dpkg-directory");
    fs::remove_dir_all(d.at("usr/bin")).unwrap();
    assert_eq!(d.audit(audit, false).0, ["gone usr/bin/alias", "gone usr/bin/tool"]);
}

#[test]
fn the_last_file_of_the_settings_decides() {
    let d = installed("dpkg-settings");
    fs::remove_file(d.at("usr/share/doc/tool")).unwrap();
    // Enough of them that a directory does not list them in order by chance.
    for i in 0..20 {
        d.write(&format!("etc/dpkg/dpkg.cfg.d/{i:02}"), "path-exclude /usr/share/doc/*\n");
    }
    d.write("etc/dpkg/dpkg.cfg.d/99", "path-include /usr/share/doc/tool\n");
    assert_eq!(d.audit(audit, false).0, ["gone usr/share/doc/tool"]);
    d.write("etc/dpkg/dpkg.cfg.d/991", "path-exclude=\"/usr/share/doc/*\"\n");
    assert_eq!(d.audit(audit, false).0, Vec::<String>::new());
}

#[test]
fn dpkg_at_work_is_said() {
    let d = installed("dpkg-busy");
    let busy = || {
        let mut a = Audit::new(&d.0, false);
        audit(&mut a);
        a.busy
    };
    fs::create_dir(d.at("var/lib/dpkg/updates")).unwrap();
    assert!(!busy());
    d.write("var/lib/dpkg/updates/0001", "Package: tool\n");
    assert!(busy());
}

#[test]
fn a_file_moved_aside_is_looked_for_where_it_is() {
    let d = installed("dpkg-diverted");
    fs::rename(d.at("usr/bin/tool"), d.at("usr/bin/tool.real")).unwrap();
    d.install("usr/bin/tool", "of another package");
    assert_eq!(d.audit(audit, false).0, ["altered usr/bin/tool its content differs"]);
    d.write("var/lib/dpkg/diversions", "/usr/bin/tool\n/usr/bin/tool.real\nother\n");
    assert_eq!(d.audit(audit, false).0, Vec::<String>::new());
    // The package that moved the others' file aside has its own in that place.
    d.write("var/lib/dpkg/diversions", "/usr/bin/tool\n/usr/bin/tool.real\ntool\n");
    assert_eq!(d.audit(audit, false).0, ["altered usr/bin/tool its content differs"]);
    d.write("var/lib/dpkg/diversions", "/usr/bin/tool\n/usr/bin/tool.real\nother\n");
    d.forge("usr/bin/tool.real", "PROGRAM");
    assert_eq!(d.audit(audit, false).0, ["altered usr/bin/tool.real its content differs"]);
}

#[test]
fn a_record_that_was_lost_is_not_a_clean_answer() {
    let d = installed("dpkg-lost");
    let list = format!("{INFO}/tool:amd64.list");
    let (sums, status) = (format!("{INFO}/tool:amd64.md5sums"), "var/lib/dpkg/status");
    assert_eq!(whole(&d, audit), (true, vec![]));
    let was = |p: &str| fs::read(d.at(p)).unwrap();
    let kept = [was(&list), was(&sums), was(status)];
    for p in [&list[..], status] {
        d.write(p, "");
        assert!(!whole(&d, audit).0, "{p} of no length");
        fs::remove_file(d.at(p)).unwrap();
        assert!(!whole(&d, audit).0, "{p} not there");
        d.write(&list, &kept[0]);
        d.write(status, &kept[2]);
    }
    fs::remove_file(d.at(&sums)).unwrap();
    assert_eq!(whole(&d, audit), (true, vec![]), "some packages have none, and nothing changed");
    d.forge("usr/bin/tool", "PROGRAM");
    assert_eq!(whole(&d, audit), (true, vec!["tool".into()]));
    fs::create_dir(d.at(&sums)).unwrap();
    assert!(!whole(&d, audit).0);
    assert!(whole(&Root::new("dpkg-none"), audit).0, "a machine without dpkg");
}

#[test]
fn configuration_by_the_name_it_was_brought_with() {
    let d = Root::new("dpkg-conf");
    let sum = hex(&of(Algo::Md5, b"default"));
    let status = format!(
        "Package: t\nStatus: install ok installed\nVersion: 1\nConffiles:\n /etc/t.conf {sum}\n /etc/a b {sum} obsolete\n"
    );
    d.write("var/lib/dpkg/status", status);
    d.write("var/lib/dpkg/diversions", "/etc/t.conf\n/etc/t.conf.real\nother\n");
    d.write(&format!("{INFO}/t.list"), "/.\n/etc\n/etc/t.conf\n/etc/a b\n");
    d.write("etc/t.conf.real", "edited!");
    d.write("etc/a b", "edited!");
    let want = ["config etc/a b its content differs", "config etc/t.conf.real its content differs"];
    assert_eq!(d.audit(audit, false).0, want);
}

#[test]
fn what_was_there_well_before_its_list_is_read() {
    let d = installed("dpkg-before");
    sleep(Duration::from_millis(3200));
    let list = format!("{INFO}/tool:amd64.list");
    d.write(&list, fs::read(d.at(&list)).unwrap());
    assert_eq!(d.audit(audit, false), (vec![], [6, 4, 0]));
}

#[test]
fn an_image_without_a_package_manager() {
    let d = Root::new("dpkg-each");
    let sum = hex(&of(Algo::Md5, b"program"));
    d.write("var/lib/dpkg/status.d/tool", "Package: tool\nVersion: 2\n");
    d.write("var/lib/dpkg/status.d/tool.md5sums", format!("{sum}  usr/bin/tool\n{sum}  usr/bin/other\n"));
    d.install("usr/bin/tool", "program");
    d.install("usr/bin/other", "program");
    assert_eq!(d.audit(|a| assert!(distroless(a)), false), (vec![], [2, 2, 0]));
    d.forge("usr/bin/tool", "PROGRAM");
    fs::remove_file(d.at("usr/bin/other")).unwrap();
    assert_eq!(
        d.audit(|a| assert!(distroless(a)), false).0,
        ["altered usr/bin/tool its content differs", "gone usr/bin/other"]
    );
}
