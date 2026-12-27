//! The databases of Portage and xbps, which are text.

use super::*;
use crate::pkg::db::{portage, xbps};

#[test]
fn portage_tells_a_version_from_a_name_that_has_numbers() {
    for (dir, want) in [
        ("bash-5.3_p20-r1", Some(("bash", "5.3_p20-r1"))),
        ("gtk+-3.24.50", Some(("gtk+", "3.24.50"))),
        ("font-adobe-100dpi-1.0.4", Some(("font-adobe-100dpi", "1.0.4"))),
        ("lib-r2-1.2", Some(("lib-r2", "1.2"))),
        ("sed-4.9-r12", Some(("sed", "4.9-r12"))),
        ("name", None),
        ("-1", None),
    ] {
        assert_eq!(portage::name(dir), want);
    }
}

#[test]
fn reads_portage_and_sees_every_change() {
    let d = Root::new("portage");
    let list = "dir /usr\ndir /usr/bin\nobj /usr/bin/bash 0b558625ca3f941533ec9f652837753c 1795367651\n\
                obj /usr/bin/odd name 0b558625ca3f941533ec9f652837753c 1795367651\nsym /usr/bin/rbash -> bash 1797788136\n";
    d.write("var/db/pkg/app-shells/bash-5.3_p20-r1/CONTENTS", list);
    d.write("var/db/pkg/virtual/ssh-0/CONTENTS", "");
    d.write("var/db/pkg/app-shells/.bash-5.3_p20-r1.portage_lockfile", "");
    settle();
    let names = ["bash", "virtual/ssh", "dash", "ssh"];
    let (found, cache) = d.named(&names, "");
    assert_eq!(found, ["bash 5.3_p20-r1 /usr/bin/bash,/usr/bin/odd name,/usr/bin/rbash", "virtual/ssh 0 ", "", ""]);
    let cache = cache.expect("kept");
    assert_eq!((d.named(&names, &cache).1, unread(&d.0)), (None, None), "good for the next");
    // Only the directory of the category changes, as with programs that are not Portage.
    d.write("var/db/pkg/app-shells/dash-0.5/CONTENTS", "");
    settle();
    let (found, cache) = d.named(&names, &cache);
    assert!(found[2] == "dash 0.5 " && cache.is_some(), "{found:?}");
    // One being installed, or cut short: good for this answer only.
    d.write("var/db/pkg/app-shells/-MERGING-zsh-5.9/CONTENTS", "");
    settle();
    assert_eq!(d.named(&names, "").1, None, "Portage is at work");
    fs::remove_dir_all(d.0.join("var/db/pkg/app-shells/-MERGING-zsh-5.9")).unwrap();
    for bad in [&list[..list.len() - 9], &list[5..]] {
        d.write("var/db/pkg/app-shells/bash-5.3_p20-r1/CONTENTS", bad);
        settle();
        let ((_, whole), cache) = named(&d.0, &names, &[], "");
        assert!(!whole && cache.is_none(), "{bad}");
    }
}

/// As proplib writes it.
fn plist(body: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\">\n<dict>\n{body}</dict>\n</plist>\n")
}

#[test]
fn reads_xbps() {
    let d = Root::new("xbps");
    let package = |n: &str, v: &str, more: &str| {
        format!(
            "\t<key>{n}</key>\n\t<dict>\n\t\t<key>alternatives</key>\n\t\t<dict>\n\t\t\t<key>pkgver</key>\n\t\t\t<array>\n\t\t\t\t\
             <string>no-1_1</string>\n\t\t\t</array>\n\t\t</dict>\n{more}\t\t<key>pkgver</key>\n\t\t<string>{n}-{v}</string>\n\t\t\
             <key>state</key>\n\t\t<string>installed</string>\n\t</dict>\n"
        )
    };
    let file = |p: &str| format!("\t\t<dict>\n\t\t\t<key>file</key>\n\t\t\t<string>{p}</string>\n\t\t</dict>\n");
    let db = plist(
        &(package("dash", "0.5.12_4", "\t\t<key>metafile-sha256</key>\n\t\t<string>0f</string>\n")
            + &package("base-files", "0.145_1", "")),
    );
    d.write("var/db/xbps/pkgdb-0.38.plist", &db);
    let part = |k: &str, files: String| format!("\t<key>{k}</key>\n\t<array>\n{files}\t</array>\n");
    let dirs = part("dirs", file("/usr/bin"));
    let list = plist(&(dirs + &part("files", file("/usr/bin/dash") + &file("/usr/bin/a&amp;b"))));
    d.write("var/db/xbps/.dash-files.plist", &list);
    settle();
    let names = ["dash", "base-files", "no"];
    let (found, cache) = d.named(&names, "");
    assert_eq!(found, ["dash 0.5.12_4 /usr/bin/a&b,/usr/bin/dash", "base-files 0.145_1 ", ""]);
    assert!(cache.is_some() && unread(&d.0).is_none());
    let e = xbps::entries(&list);
    assert_eq!(
        e.iter().map(|e| (e.part, &*e.path)).collect::<Vec<_>>()[..2],
        [("dirs", "/usr/bin"), ("files", "/usr/bin/dash")]
    );
    for (p, t) in [("pkgdb-0.38.plist", &db), (".dash-files.plist", &list)] {
        d.write(&format!("var/db/xbps/{p}"), &t[..t.len() - 12]);
        settle();
        let ((_, whole), cache) = named(&d.0, &names, &[], "");
        assert!(!whole && cache.is_none(), "{p} cut short");
        d.write(&format!("var/db/xbps/{p}"), t);
    }
    // A list that should be there and is not: its programs would be nobody's.
    fs::remove_file(d.0.join("var/db/xbps/.dash-files.plist")).unwrap();
    assert!(!named(&d.0, &names, &[], "").0.1);
}
