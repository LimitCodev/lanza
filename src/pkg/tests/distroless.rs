//! Images without a package manager: a file for each package, and its digests in another.

use super::*;

const EACH: &str = "var/lib/dpkg/status.d";

#[test]
fn packages_of_an_image_without_a_package_manager() {
    let d = Root::new("distroless");
    d.write("usr/sbin/tool", "");
    d.write(&format!("{EACH}/tool"), "Package: tool\nVersion: 1:2-1\nMulti-Arch: same\nArchitecture: amd64\n");
    let digest = "0".repeat(32);
    d.write(&format!("{EACH}/tool.md5sums"), format!("{digest}  usr/sbin/tool\nshort\n{digest}  usr/share/doc/x\n"));
    d.write(&format!("{EACH}/data"), "Package: data\nVersion: 3\n");
    d.write(&format!("{EACH}/data.md5sums"), "");
    let db = db::scan(&d.0, &[]);
    assert_eq!(db.owners.get("/usr/sbin/tool"), Some(&("tool".into(), "1:2-1".into())));
    assert_eq!((db.owners.len(), db.bare), (1, vec![("data".into(), "3".into())]));
    assert!(db.whole && super::super::blind(&d.0).is_none());
    fs::remove_file(d.0.join(EACH).join("data.md5sums")).unwrap();
    assert!(!db::scan(&d.0, &[]).whole, "without its files a program of its would be nobody's");
}
