//! Gzip, against the program itself.

use crate::audit::inflate::gunzip;
use proptest::prelude::*;
use std::{
    fmt::Write as _,
    io::Write as _,
    process::{Command, Stdio},
};

fn gzip(level: &str, b: &[u8]) -> Vec<u8> {
    let mut c = Command::new("gzip").args([level, "-c"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut to = c.stdin.take().unwrap();
    let b = b.to_vec();
    let write = std::thread::spawn(move || to.write_all(&b).unwrap());
    let o = c.wait_with_output().unwrap();
    write.join().unwrap();
    o.stdout
}

/// A gzip file that holds `b` as it is, for the tests of what reads them.
pub fn stored(b: &[u8]) -> Vec<u8> {
    let mut o = b"\x1f\x8b\x08\0\0\0\0\0\0\0".to_vec();
    let mut parts = b.chunks(65535).peekable();
    while let Some(p) = parts.next() {
        let n = p.len() as u16;
        o.push(u8::from(parts.peek().is_none()));
        o.extend([n.to_le_bytes(), (!n).to_le_bytes()].concat());
        o.extend(p);
    }
    o.extend([0; 4]);
    o.extend((b.len() as u32).to_le_bytes());
    o
}

/// Lines like those of an `mtree`, with parts that repeat and parts that do not.
fn lines(n: usize) -> Vec<u8> {
    let mut x = 1u64;
    let mut o = String::new();
    for i in 0..n {
        x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let _ = writeln!(
            o,
            "./usr/lib/dir{}/file{i} time=1794338037.0 size={} sha256digest={x:016x}{:016x}",
            i / 40,
            x >> 50,
            !x
        );
    }
    o.into()
}

#[test]
fn as_gzip_has_it() {
    let noise: Vec<u8> = lines(3000)
        .iter()
        .scan(7u32, |s, b| {
            *s = s.wrapping_mul(1_664_525).wrapping_add(u32::from(*b) + 1_013_904_223);
            Some((*s >> 24) as u8)
        })
        .collect();
    for b in [vec![], b"a".to_vec(), vec![b'x'; 300_000], lines(10), lines(9000), noise] {
        for level in ["-1", "-6", "-9"] {
            let z = gzip(level, &b);
            assert!(gunzip(&z).is_some_and(|o| o == b), "{} bytes, {level}", b.len());
        }
        assert!(b.is_empty() || gunzip(&stored(&b)).is_some_and(|o| o == b));
    }
    // With a name in its header, as `gzip FILE` leaves it.
    let mut z = gzip("-6", b"hello");
    z[3] = 8;
    z.splice(10..10, *b"name\0");
    assert_eq!(gunzip(&z).as_deref(), Some(&b"hello"[..]));
}

#[test]
fn more_after_its_end_is_not_passed_over() {
    let z = stored(b"one\n");
    assert!(gunzip(&[&z[..], &stored(b"two\n")].concat()).is_none());
    assert!(gunzip(&[&z[..], b"\0"].concat()).is_none());
}

#[test]
fn lengths_that_do_not_agree_are_damage() {
    let z = stored(b"one\n");
    // The length of a stored block and its complement, after 10 bytes of header and one of the block; and the one at the end.
    for at in [11, 13, z.len() - 4] {
        let mut z = z.clone();
        z[at] ^= 1;
        assert!(gunzip(&z).is_none(), "{at}");
    }
}

#[test]
fn cut_short_it_is_nothing() {
    let z = gzip("-6", &lines(50));
    for n in 0..z.len() {
        assert!(gunzip(&z[..n]).is_none(), "{n} of {}", z.len());
    }
}

proptest! {
    /// Damaged anywhere, it ends, and does not panic.
    #[test]
    fn damaged_it_never_panics(at in 0..3000usize, with in any::<u8>(), n in 1..60usize) {
        let mut z = gzip("-9", &lines(n));
        let at = at % z.len();
        z[at] ^= with;
        gunzip(&z);
    }

    #[test]
    fn noise_never_panics(b in prop::collection::vec(any::<u8>(), 0..300)) {
        gunzip(&[b"\x1f\x8b\x08\0\0\0\0\0\0\0", &b[..]].concat());
    }
}
