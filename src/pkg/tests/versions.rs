//! Versions of a package installed side by side.

use super::*;

#[test]
fn of_versions_without_programs_the_newest_goes_first() {
    let d = Root::new("newest");
    let one = |v: &str| format!("P:kernel\nV:{v}\n\n");
    d.write("lib/apk/db/installed", ["6.17.9-1", "6.17.10-1", "6.9.1-2"].map(one).concat());
    let ((p, _), _) = named(&d.0, &["kernel"], &[], "");
    let p = p[0].as_ref().unwrap();
    assert_eq!((&p.version[..], p.others.join(" ")), ("6.17.10-1", "6.17.9-1 6.9.1-2".into()));
}
