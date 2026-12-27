//! Files of packages that are not under `/usr`.

use super::*;

#[test]
fn files_of_packages_outside_usr() {
    let r = Root::new("shallow");
    r.write("var/lib/pacman/local/sudo-1-1/desc", "%NAME%\nsudo\n\n%VERSION%\n1-1\n");
    r.write("var/lib/pacman/local/sudo-1-1/files", "%FILES%\netc/sudoers\nboot/ucode.img\nvar/lib/krb/kdc.conf\n");
    for f in ["etc/sudoers", "boot/ucode.img", "var/lib/krb/kdc.conf", "var/home/me/x"] {
        r.write(f, "");
    }
    let (own, _) = r.owners(&["etc/sudoers", "boot/ucode.img", "var/lib/krb/kdc.conf", "var/home/me/x"], "");
    assert_eq!(own, ["sudo 1-1", "sudo 1-1", "sudo 1-1", "-"]);
}
