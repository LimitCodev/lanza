//! Paths taken inside a directory: where its links lead, and what is said of what is there. `enter` is for the whole process, which
//! here has other tests: `tests/root.sh` has it.

use super::{
    super::{call, fs::File, io::Error, path::Path, root},
    Tmp, own,
};
use std::{
    fs,
    os::unix::fs::{PermissionsExt as _, symlink},
};

#[test]
fn no_link_leads_out() {
    let t = Tmp::new("beneath");
    let r = t.0.join("r");
    fs::create_dir_all(r.join("usr/bin")).unwrap();
    fs::write(t.0.join("outside"), "out").unwrap();
    fs::write(r.join("usr/bin/tool"), "in").unwrap();
    let out = t.0.join("outside");
    for (to, at) in [
        ("usr/bin", "bin"),
        ("/usr/bin/tool", "whole"),
        ("../../../../../../usr/bin/tool", "up"),
        ("../../outside", "near"),
        (out.to_str().unwrap(), "far"),
        ("round", "round"),
    ] {
        symlink(to, r.join(at)).unwrap();
    }
    let top = call::open(own(&r), super::super::arch::DIRECTORY, 0).unwrap();
    let text = |p: &str| {
        let f = File(root::beneath(top, Path::new(p), 0)?);
        let mut b = [0; 8];
        let n = call::read(f.0, &mut b)?;
        Ok::<_, Error>(String::from_utf8_lossy(&b[..n]).into_owned())
    };
    for p in ["/usr/bin/tool", "usr/bin/tool", "/bin/tool", "/whole", "/up", "/../../usr/bin/tool", "/bin/../bin/tool"]
    {
        assert_eq!(text(p).unwrap(), "in", "{p}");
    }
    for p in ["/near", "/far", "/outside", "/../outside", "/etc/passwd"] {
        assert_eq!(text(p), Err(Error::Os(2)), "{p}");
    }
    assert_eq!(text("/round"), Err(Error::Os(40)));
    assert_eq!(text("/\0"), Err(super::super::io::ErrorKind::InvalidInput.into()));

    // The link itself, and what is none: the same errors as by a path.
    let link = |p: &str| {
        let mut b = [0; 64];
        let n = call::readlink_at(root::place(top, Path::new(p), false)?.0, &mut b)?;
        Ok(String::from_utf8_lossy(&b[..n]).into_owned())
    };
    assert_eq!(link("/bin").unwrap(), "usr/bin");
    assert_eq!(
        (link("/usr"), link("/usr/bin/tool"), link("/no")),
        (Err(Error::Os(22)), Err(Error::Os(22)), Err(Error::Os(2)))
    );

    // Whoever there may run it: by its mode, not by who asks here.
    let mode = |m| fs::set_permissions(r.join("usr/bin/tool"), fs::Permissions::from_mode(m)).unwrap();
    let runs = |p: &str| root::may_run(top, Path::new(p));
    mode(0o644);
    assert_eq!(runs("/whole"), Err(Error::Os(13)));
    mode(0o010);
    assert_eq!((runs("/whole"), runs("/bin"), runs("/no")), (Ok(()), Ok(()), Err(Error::Os(2))));
    call::close(top);
}
