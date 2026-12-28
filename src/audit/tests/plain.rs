//! Portage and xbps, whose records are text: digests and links, neither permissions nor owners.

use super::*;
use crate::audit::{portage, xbps};

#[test]
fn portage_tells_what_changed_and_reads_only_what_may_have() {
    let d = Root::new("portage");
    for (p, t) in
        [("usr/bin/tool", "program"), ("usr/bin/a b", "spaces"), ("etc/conf", "default"), ("etc/init.d/x", "start")]
    {
        d.install(p, t);
    }
    symlink("tool", d.at("usr/bin/alias")).unwrap();
    symlink("tool", d.at("usr/bin/moved")).unwrap();
    let sum = |t: &str| hex(&of(Algo::Md5, t.as_bytes()));
    tick();
    d.write(
        "var/db/pkg/app-misc/tool-1.0-r2/CONTENTS",
        format!(
            "dir /usr/bin\nobj /usr/bin/tool {} 1600000000\nobj /usr/bin/a b {} 1600000000\nobj /etc/conf {} 1600000000\nobj /etc/init.d/x {} 1600000000\n\
             sym /usr/bin/alias -> tool 1600000000\nsym /usr/bin/moved -> other 1600000000\nobj /usr/bin/lost {} 1600000000\n",
            sum("program"),
            sum("spaces"),
            sum("default"),
            sum("start"),
            sum("")
        ),
    );
    let same = ["altered usr/bin/moved a link to tool, was to other", "gone usr/bin/lost"];
    let (lines, [files, _, vouched]) = d.audit(portage::audit, false);
    assert_eq!(
        (lines, files, vouched),
        (same.map(str::to_owned).to_vec(), 7, 3),
        "what nobody changed is not read, but for configuration"
    );
    d.forge("usr/bin/tool", "PROGRAM");
    d.forge("etc/conf", "DEFAULT");
    d.forge("etc/init.d/x", "START");
    let want = [
        "altered etc/init.d/x",
        "altered usr/bin/moved a link to tool, was to other",
        "altered usr/bin/tool",
        "config etc/conf",
        "gone usr/bin/lost",
    ];
    for deep in [false, true] {
        let lines = d.audit(portage::audit, deep).0;
        let kinds: Vec<String> = lines.iter().map(|l| l.split(" its content").next().unwrap().to_owned()).collect();
        assert_eq!(kinds, want, "deep: {deep}");
    }
}

#[test]
fn xbps_compares_links_by_where_they_lead() {
    let d = Root::new("xbps");
    d.install("usr/bin/dash", "program");
    d.install("etc/conf", "edited!");
    d.install("var/moving", "anything");
    d.write("usr/share/x/one", "");
    for (to, p) in [
        ("dash", "usr/bin/sh"),
        ("../../bin/dash", "usr/share/x/two"),
        ("/usr/bin/dash", "usr/bin/three"),
        ("zsh", "usr/bin/bad"),
    ] {
        symlink(to, d.at(p)).unwrap();
    }
    let entry = |p: &str, more: &str| {
        format!("\t\t<dict>\n\t\t\t<key>file</key>\n\t\t\t<string>{p}</string>\n{more}\t\t</dict>\n")
    };
    let sum = |t: &str| {
        let sum = hex(&of(Algo::Sha256, t.as_bytes()));
        format!(
            "\t\t\t<key>sha256</key>\n\t\t\t<string>{sum}</string>\n\t\t\t<key>size</key>\n\t\t\t<integer>{}</integer>\n",
            t.len()
        )
    };
    let to = "\t\t\t<key>target</key>\n\t\t\t<string>/usr/bin/dash</string>\n";
    let moving = format!("\t\t\t<key>mutable</key>\n\t\t\t<true/>\n{}", sum("something"));
    let part = |k: &str, e: &[String]| format!("\t<key>{k}</key>\n\t<array>\n{}\t</array>\n", e.concat());
    let list = |program: &str| {
        let links = ["/usr/bin/sh", "/usr/share/x/two", "/usr/bin/three", "/usr/bin/bad"].map(|p| entry(p, to));
        let body = part("conf_files", &[entry("/etc/conf", &sum("default"))])
            + &part("dirs", &[entry("/usr/bin", "")])
            + &part("files", &[entry("/usr/bin/dash", &sum(program)), entry("/var/moving", &moving)])
            + &part("links", &links);
        format!("<dict>\n{body}</dict>\n</plist>\n")
    };
    let put = |list: &str, of_list: &str| {
        let sum = hex(&of(Algo::Sha256, of_list.as_bytes()));
        let db = format!(
            "<dict>\n\t<key>dash</key>\n\t<dict>\n\t\t<key>metafile-sha256</key>\n\t\t<string>{sum}</string>\n\t\t\
             <key>pkgver</key>\n\t\t<string>dash-0.5_4</string>\n\t</dict>\n</dict>\n</plist>\n"
        );
        d.write("var/db/xbps/pkgdb-0.38.plist", db);
        d.write("var/db/xbps/.dash-files.plist", list);
    };
    let first = |l: &String| l.split(" its content").next().unwrap().to_owned();
    let bad = "altered usr/bin/bad a link to zsh, was to /usr/bin/dash";
    put(&list("program"), &list("program"));
    let (lines, [files, ..]) = d.audit(xbps::audit, false);
    assert_eq!(
        (lines.iter().map(first).collect::<Vec<_>>(), files),
        (vec![bad.to_owned(), "config etc/conf".into()], 7)
    );
    put(&list("PROGRAM"), &list("PROGRAM"));
    let lines = d.audit(xbps::audit, false).0;
    assert_eq!(lines.iter().map(first).collect::<Vec<_>>(), [bad, "altered usr/bin/dash", "config etc/conf"]);
    // One changed to go with a changed program, or missing.
    put(&list("program"), &list("PROGRAM"));
    assert!(!whole(&d, xbps::audit).0);
    fs::remove_file(d.at("var/db/xbps/.dash-files.plist")).unwrap();
    assert!(!whole(&d, xbps::audit).0);
    // By its text alone it leads to the right one; where `x` is a link, it leads to another.
    put(&list("program"), &list("program"));
    fs::remove_file(d.at("usr/bin/sh")).unwrap();
    symlink("x/../dash", d.at("usr/bin/sh")).unwrap();
    assert!(d.audit(xbps::audit, false).0.iter().any(|l| l.starts_with("altered usr/bin/sh a link to x/../dash")));
    // What this machine was told to leave out.
    fs::remove_file(d.at("usr/bin/dash")).unwrap();
    let gone = || d.audit(xbps::audit, false).0.contains(&"gone usr/bin/dash".to_owned());
    assert!(gone());
    d.write("usr/share/xbps.d/a.conf", "# no\nnoextract=/usr/bin/d*\n");
    assert!(!gone());
    d.write("etc/xbps.d/b.conf", "noextract=!/usr/bin/dash\n");
    assert!(!gone(), "the last that fits decides");
    d.write("etc/xbps.d/a.conf", "");
    assert!(gone(), "in the place of the other of that name");
}
