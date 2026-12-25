//! The formats this machine's kernel hands to other programs (`binfmt_misc`): qemu for another machine's code, Wine for
//! `.exe` files.

use crate::sys::prelude::*;
use crate::sys::{fs, path::Path};

/// Whether the kernel may start `p`, a file with these first bytes, through one of them: an entry takes it, or, as in a
/// container, the entries cannot be seen.
pub fn takes(p: &str, head: &[u8]) -> bool {
    let dir = "/proc/sys/fs/binfmt_misc";
    let (Ok(entries), Ok(status)) = (fs::read_dir(dir), fs::read_to_string(format!("{dir}/status"))) else {
        return true;
    };
    status.trim() == "enabled"
        && entries.flatten().any(|e| fs::read_to_string(e.path()).is_ok_and(|t| entry(&t, p, head)))
}

/// Whether the entry described by `t`, as the kernel prints it, takes the file: by the extension of its name, or by the
/// bytes at an offset, of which a mask says which bits count.
fn entry(t: &str, p: &str, head: &[u8]) -> bool {
    let field = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(' '));
    if t.lines().next() != Some("enabled") {
        return false;
    }
    if let Some(x) = field("extension") {
        return Path::new(p).extension().is_some_and(|e| x.strip_prefix('.') == e.to_str());
    }
    let hex = |s: &str| -> Vec<u8> {
        s.as_bytes()
            .chunks(2)
            .map(|b| str::from_utf8(b).ok().and_then(|b| u8::from_str_radix(b, 16).ok()).unwrap_or(0))
            .collect()
    };
    let Some(magic) = field("magic").map(hex) else { return false };
    let mask = field("mask").map_or_else(|| vec![0xff; magic.len()], hex);
    let at = field("offset").and_then(|o| o.parse().ok()).unwrap_or(0);
    let there = head.get(at..).and_then(|h| h.get(..magic.len()));
    there.is_some_and(|h| h.iter().zip(&magic).zip(&mask).all(|((h, m), k)| (h ^ m) & k == 0))
}

#[cfg(test)]
mod tests {
    use super::entry;

    #[test]
    fn entries_as_the_kernel_prints_them() {
        let wine = "enabled\ninterpreter /usr/bin/wine\nflags: \noffset 0\nmagic 4d5a\n";
        assert!(entry(wine, "/x", b"MZ\x90\0") && !entry(wine, "/x", b"\x7fELF") && !entry(wine, "/x", b"M"));
        assert!(!entry(&wine.replace("enabled", "disabled"), "/x", b"MZ\x90\0"));
        let qemu = "enabled\ninterpreter /q\nflags: F\noffset 0\nmagic 7f454c4602010100\nmask ffffffffffffff00\n";
        assert!(entry(qemu, "/x", b"\x7fELF\x02\x01\x01\x09"), "the mask leaves the last byte out");
        assert!(!entry(qemu, "/x", b"\x7fELF\x01\x01\x01\x00"));
        assert!(entry(&wine.replace("offset 0", "offset 2"), "/x", b"..MZ"));
        let jar = "enabled\ninterpreter /usr/bin/jexec\nflags: \nextension .jar\n";
        assert!(entry(jar, "/a/b.jar", b"PK") && !entry(jar, "/a/jar", b"PK"));
    }
}
