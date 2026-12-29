//! Against the published examples, and the two ways to SHA-256 against each other.

use super::*;
use proptest::prelude::*;

fn hex(b: &[u8]) -> String {
    b.iter().fold(String::new(), |s, b| s + &format!("{b:02x}"))
}

#[test]
fn the_published_examples() {
    let long = "a".repeat(1_000_000);
    for (algo, text, want) in [
        (Algo::Md5, "", "d41d8cd98f00b204e9800998ecf8427e"),
        (Algo::Md5, "message digest", "f96b697d7cb7938d525a2f31aaf161d0"),
        (Algo::Md5, &long, "7707d6ae4e027c70eea2a935c2296f21"),
        (Algo::Sha1, "abc", "a9993e364706816aba3e25717850c26c9cd0d89d"),
        (Algo::Sha1, &long, "34aa973cd4c4daa4f61eeb2bdbad27316534016f"),
        (Algo::Sha256, "", "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
        (Algo::Sha256, "abc", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
        (Algo::Sha256, &long, "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"),
    ] {
        assert_eq!(hex(&of(algo, text.as_bytes())), want, "{algo:?}");
    }
}

#[test]
fn as_the_databases_write_them() {
    let s = of(Algo::Sha1, b"abc");
    assert!(Digest::Hex(Algo::Sha1, b"a9993e364706816aba3e25717850c26c9cd0d89d").is(&s));
    assert!(Digest::Base64(Algo::Sha1, b"qZk+NkcGgWq6PiVxeFDCbJzQ2J0=").is(&s));
    for wrong in ["", "a9993e364706816aba3e25717850c26c9cd0d89", "a9993e364706816aba3e25717850c26c9cd0d89x"] {
        assert!(!Digest::Hex(Algo::Sha1, wrong.as_bytes()).is(&s), "{wrong}");
    }
    assert!(!Digest::Base64(Algo::Sha1, b"qZk+NkcGgWq6PiVxeFDCbJzQ2J1=").is(&s));
}

/// The reason for the `unsafe` in `sha256.rs`, on each machine that runs this: `scripts/check.sh std` prints it. Told, not judged: an emulated one is
/// slower at it.
#[test]
#[ignore = "measures"]
fn how_fast_the_processor_is_at_it() {
    let b = vec![[7u8; 64]; 16 << 10];
    let least = |f: fn(&mut [u32; 8], &[[u8; 64]])| {
        let round = |_| {
            let began = std::time::Instant::now();
            f(&mut std::hint::black_box(sha256::START), std::hint::black_box(&b));
            began.elapsed()
        };
        (0..20).map(round).min().unwrap()
    };
    let (own, plain) = (sha256::fastest(), least(sha256::blocks));
    if std::ptr::fn_addr_eq(own, sha256::blocks as fn(&mut [u32; 8], &[[u8; 64]])) {
        return;
    }
    let own = least(own);
    // Not `eprintln`, which the tests keep to themselves.
    let _ = std::io::Write::write_fmt(
        &mut std::io::stderr(),
        format_args!("SHA-256 of 1 MB: {own:?} by the processor, {plain:?} without it\n"),
    );
}

proptest! {
    /// However the bytes come in, and by either way to SHA-256.
    #[test]
    fn in_pieces_or_at_once(b in prop::collection::vec(any::<u8>(), 0..400), cuts in prop::collection::vec(0..400usize, 0..6)) {
        for algo in [Algo::Md5, Algo::Sha1, Algo::Sha256] {
            let mut cuts: Vec<usize> = cuts.iter().map(|c| c % (b.len() + 1)).chain([0, b.len()]).collect();
            cuts.sort_unstable();
            let mut h = Hasher::new(algo);
            cuts.windows(2).for_each(|w| h.update(&b[w[0]..w[1]]));
            prop_assert_eq!(h.finish(), of(algo, &b));
        }
        let mut plain = Hasher::new(Algo::Sha256);
        plain.blocks = sha256::blocks;
        plain.update(&b);
        prop_assert_eq!(plain.finish(), of(Algo::Sha256, &b));
    }
}
