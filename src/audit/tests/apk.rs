//! apk: every file read, whatever its times, and what is configuration by where it is.

use super::*;
use crate::audit::apk::audit;

#[test]
fn directories_and_owners() {
    let d = Root::new("apk-dirs");
    for (p, mode) in [("tmp", 0o777), ("dev/shm", 0o1777), ("opt", 0o700), ("srv", 0o1777), ("usr/lib", 0o755)] {
        fs::create_dir_all(d.at(p)).unwrap();
        d.chmod(p, mode);
    }
    d.install("bin/x", "box");
    d.write("usr/libexec", "");
    d.chmod("bin/x", 0o644);
    let me = fs::metadata(&d.0).unwrap();
    let own =
        |t: &str| t.replace("M:0:0:", &format!("M:{}:{}:", me.uid(), me.gid())).replace("GID", &me.gid().to_string());
    let db = own(
        "P:base\nV:1\nF:tmp\nM:0:0:1777\nF:dev/shm\nF:opt\nM:0:0:755\nF:srv\nM:0:0:1777\nF:var/empty\nF:usr/lib\nM:12345:GID:755\n\
              F:usr/libexec\nM:0:0:755\nF:bin\nM:0:0:755\nR:x\na:12345:54321:644\nZ:DIGEST\n\n",
    );
    let sum = apk_digest("box");
    d.write("lib/apk/db/installed", db.replace("DIGEST", sum));
    // Only a door left open is told of a directory: not one that others may write to by design, nor one shut or missing.
    // Each of the two is asked about by itself.
    let m = fs::metadata(d.at("bin/x")).unwrap();
    let want = [
        format!("altered bin/x owner {}, was 12345, group {}, was 54321", m.uid(), m.gid()),
        "altered tmp mode 0777, was 1777".into(),
        format!("altered usr/lib owner {}, was 12345", m.uid()),
        "altered usr/libexec not a directory any more".into(),
    ];
    assert_eq!(d.audit(audit, false).0, want);
}

/// SHA-1 as apk writes it.
fn apk_digest(t: &str) -> &'static str {
    match t {
        "box" => "Q1x9im1yKh7JoW+uFlF3xBjU/WMXU=",
        "busybox" => "Q1LxBvJ/ofKKik4CrrENc7ePnJsko=",
        "hello" => "Q1qvTGHdzF6KLavt4PO0gs2a6pQ00=",
        _ => "Q9 of a kind that does not exist",
    }
}

#[test]
fn apk_reads_every_file() {
    let d = Root::new("apk");
    d.install("bin/busybox", "box");
    d.install("etc/motd", "hello");
    d.install("etc/init.d/x", "start");
    d.install("lib/gone", "");
    symlink("busybox", d.at("bin/sh")).unwrap();
    for p in ["bin/busybox", "etc/motd", "etc/init.d/x"] {
        d.chmod(p, 0o644);
    }
    let m = fs::metadata(d.at("bin")).unwrap();
    let (who, dir) = (format!("a:{}:{}:", m.uid(), m.gid()), format!("M:{}:{}:755", m.uid(), m.gid()));
    let z = |t| format!("Z:{}", apk_digest(t));
    let db = format!(
        "C:Q1x\nP:busybox\nV:1.37-r0\nF:bin\n{dir}\nR:busybox\n{who}644\n{}\nR:sh\n{who}777\n{}\nF:etc\n{dir}\nR:motd\n{who}644\n{}\n\
         F:etc/init.d\n{dir}\nR:x\n{who}644\n{}\n\nP:none\nV:1\n\n",
        z("box"),
        z("busybox"),
        z("hello"),
        z("start")
    );
    d.write("lib/apk/db/installed", &db);
    // One has a digest of a kind that does not exist.
    assert_eq!(d.audit(audit, false), (vec![], [4, 3, 0]));
    d.forge("bin/busybox", "BOX");
    d.write("etc/motd", "mine");
    d.chmod("etc/init.d/x", 0o755);
    fs::remove_file(d.at("bin/sh")).unwrap();
    symlink("/tmp/evil", d.at("bin/sh")).unwrap();
    d.chmod("bin", 0o777);
    let want = [
        "altered bin mode 0777, was 0755",
        "altered bin/busybox its content differs",
        "altered bin/sh a link to /tmp/evil, which is not what was there",
        "altered etc/init.d/x mode 0755, was 0644",
        "config etc/motd its content differs",
    ];
    assert_eq!(d.audit(audit, false).0, want);
    fs::remove_file(d.at("bin/sh")).unwrap();
    assert_eq!(d.audit(audit, false).0[4], "gone bin/sh");
}

#[test]
fn a_door_left_open_in_configuration_is_not_an_edit() {
    let d = Root::new("apk-shadow");
    d.install("etc/shadow", "box");
    let m = fs::metadata(d.at("etc/shadow")).unwrap();
    let db = |u: u32, g: u32| {
        format!(
            "P:base\nV:1\nF:etc\nM:{}:{}:755\nR:shadow\na:{u}:{g}:640\nZ:{}\n\n",
            m.uid(),
            m.gid(),
            apk_digest("box")
        )
    };
    let told = |mode, u, g, t: &str| {
        d.write("etc/shadow", t);
        d.chmod("etc/shadow", mode);
        d.write("lib/apk/db/installed", db(u, g));
        d.audit(audit, false).0.iter().filter(|l| l.contains("shadow")).map(|l| l[..7].to_owned()).collect::<String>()
    };
    let (u, g) = (m.uid(), m.gid());
    assert_eq!(told(0o640, u, g, "box"), "");
    assert_eq!(told(0o640, u, g, "mine"), "config ");
    assert_eq!(told(0o600, u, g, "mine"), "config ", "shut further");
    assert_eq!(told(0o640, u, g + 1, "box"), "config ", "Alpine's own image does this");
    assert_eq!(told(0o666, u, g, "box"), "altered");
    assert_eq!(told(0o666, u, g, "mine"), "altered");
    assert_eq!(told(0o640, u + 1, g, "box"), "altered");
    fs::remove_file(d.at("etc/shadow")).unwrap();
    symlink("/tmp/evil", d.at("etc/shadow")).unwrap();
    d.write("lib/apk/db/installed", db(u, g));
    assert_eq!(d.audit(audit, false).0, ["altered etc/shadow a link to /tmp/evil, which is not what was there"]);
}

#[test]
fn digests_of_apk_3_and_names_that_are_not_text() {
    let d = Root::new("apk-3");
    let name = PathBuf::from(<std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(b"opt/n\xff"));
    fs::create_dir_all(d.at("opt")).unwrap();
    fs::write(d.0.join(&name), "text").unwrap();
    d.chmod("opt", 0o755);
    fs::set_permissions(d.0.join(&name), fs::Permissions::from_mode(0o644)).unwrap();
    let m = fs::metadata(d.at("opt")).unwrap();
    let (u, g) = (m.uid(), m.gid());
    // The first 20 bytes of the SHA-256 of "text".
    let t = format!("P:n\nV:1\nf:S\nF:opt\nM:{u}:{g}:755\nR:n?\na:{u}:{g}:644\nZ:Q1mC2ePrmW9VnmM/TRlN7zdh2Qn1o=\n\n");
    let mut db = t.into_bytes();
    let at = db.iter().position(|c| *c == b'?').unwrap();
    db[at] = 0xff;
    d.write("lib/apk/db/installed", db);
    assert_eq!(d.audit(audit, false), (vec![], [1, 1, 0]));
    fs::write(d.0.join(&name), "TEXT").unwrap();
    assert_eq!(d.audit(audit, false).0.len(), 1);
}

#[test]
fn a_lost_database_is_not_a_clean_answer() {
    let d = Root::new("apk-lost");
    assert!(whole(&d, audit).0, "a machine without apk");
    // A package ends with an empty line: what comes after the last was not written to its end.
    d.write("lib/apk/db/installed", "P:a\nV:1\nF:bin\nR:a\n\nP:b\nV:1\nF:bin\nR:b");
    assert_eq!(d.audit(audit, false).0, ["gone bin/a"]);
    d.write("lib/apk/db/installed", "P:a\nV:1\nF:bin\nR:a\n\nP:b\nV:1\nF:bin\nR:b\n");
    assert_eq!(d.audit(audit, false).0, ["gone bin/a", "gone bin/b"]);
    d.write("lib/apk/db/installed", "");
    assert!(!whole(&d, audit).0);
}
