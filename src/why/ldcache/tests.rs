//! A list as ldconfig writes it, whole and in short, and as a disk or a stranger may leave it.

use super::*;

/// A list as ldconfig writes it, of names and paths that are in its order already.
fn list(libraries: &[(&str, &str, u32)]) -> Vec<u8> {
    let mut b = NEW.to_vec();
    b.extend((libraries.len() as u32).to_le_bytes());
    b.resize(HEAD, 0);
    let (mut texts, start) = (Vec::new(), HEAD + EACH * libraries.len());
    for (name, path, processors) in libraries {
        let at = |t: &Vec<u8>| (start + t.len()) as u32;
        let name_at = at(&texts);
        texts.extend(name.bytes().chain([0]));
        let path_at = at(&texts);
        texts.extend(path.bytes().chain([0]));
        for n in [0x303, name_at, path_at, 0, 0, *processors] {
            b.extend(n.to_le_bytes());
        }
    }
    b.extend(texts);
    b
}

#[test]
fn found_as_the_loader_does() {
    let own = [
        ("libz.so.10", "/ten", 0),
        ("libz.so.9", "/v3", 2),
        ("libz.so.9", "/nine", 0),
        ("libz.so", "/z", 0),
        ("libb.so", "/b", 0),
        ("lib-1.so", "/one", 0),
    ];
    let new = list(&own);
    // Behind the older form, of three libraries here, and as many bytes as bring it to a multiple of eight.
    let mut old = [OLD, &3u32.to_le_bytes(), &[7; 36], &[0; 4]].concat();
    old.extend(&new);
    for b in [&new, &old] {
        let c = Cache::new(b.clone()).unwrap();
        let find = |n| c.find(n).into_iter().map(|(p, v)| if v { p + "?" } else { p }).collect::<Vec<_>>();
        for (name, path, _) in own.iter().filter(|l| l.0 != "libz.so.9") {
            assert_eq!(find(name), [*path]);
        }
        assert_eq!(find("libz.so.9"), ["/v3?", "/nine"]);
        assert!(["", "libz", "libz.so.8", "libz.so.11", "zzz", "a", "libb.so.1"].iter().all(|n| find(n).is_empty()));
    }
    // Whatever is missing or wrong in it, it only finds less.
    for len in 0..old.len() {
        if let Some(c) = Cache::new(old[..len].to_vec()) {
            c.find("libz.so.9");
        }
    }
    for (at, x) in (0..new.len()).flat_map(|at| [0, 1, 0x7f, 0xff].map(|x| (at, x))) {
        let mut b = new.clone();
        b[at] = x;
        if let Some(c) = Cache::new(b) {
            c.find("libb.so");
        }
    }
}

#[test]
fn names_in_the_order_of_the_list() {
    use Ordering::{Equal, Greater, Less};
    let is = |a: &str, b: &str| compare(a.as_bytes(), b.as_bytes());
    assert_eq!((is("a.9", "a.10"), is("a.10", "a.9"), is("a.1", "a.01")), (Less, Greater, Equal));
    assert_eq!((is("a1", "ab"), is("a", "a1"), is("ab", "a1")), (Greater, Less, Less));
    assert_eq!((is("a", "a"), is("a", "ab"), is("a", "a\0b")), (Equal, Less, Equal));
    assert_eq!(is("a99999999999", "a1"), if 99_999_999_999u64 as i32 > 1 { Greater } else { Less });
}

#[test]
fn the_short_one_finds_the_same() {
    let own = [
        ("libz.so.10", "/usr/lib/libz.so.10", 0),
        ("libz.so.9", "/opt/lib/libz.so.9", 0),
        ("libz.so.9", "/usr/lib/libz.so.9", 0),
        ("libz.so.8", "/usr/lib/v3/libz.so.8", 2),
        ("libz.so.8", "/usr/lib/libz.so.8", 0),
        ("libz.so.7", "/usr/lib/libz.so.7", 1),
        ("libz.so.6", "/usr/lib/other", 0),
        ("libz.so", "/usr/lib/libz.so", 0),
    ];
    let whole = Cache::new(list(&own)).unwrap();
    let short = whole.short().unwrap();
    for (name, ..) in own {
        assert_eq!(whole.find(name), short.find(name), "{name}");
    }
    assert_eq!(short.find("libzz.so"), [("/usr/lib/libzz.so".into(), false)], "may be there without being in the list");
    assert!(matches!(&short, Cache::Short(d, others) if d == "/usr/lib" && others.len() == 6));
    let text = short.text("1.2.3.4").unwrap();
    assert_eq!(Cache::kept(&text, "1.2.3.4").as_ref(), Some(&short));
    for stamp in ["1.2.3.5", "1.2.3", "-", "1.2.3.40"] {
        assert_eq!(Cache::kept(&text, stamp), None, "{stamp}: another list");
    }
    for len in 0..text.len() {
        assert_eq!(Cache::kept(&text[..len], "1.2.3.4"), None, "cut short at {len}");
    }
    let odd = Cache::new(list(&[("libz.so\n", "/opt/z", 0), ("liba.so", "/usr/lib/liba.so", 0)])).unwrap();
    assert_eq!(odd.short().unwrap().text("1.2.3.4"), None, "a name that breaks a line");
    assert!(Cache::new(list(&[])).unwrap().short().is_none());
}
