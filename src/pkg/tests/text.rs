//! The index as text and as a file: every line found, none that is not there, and one cut short refused.

use super::super::*;

/// An index of the programs `/usr/bin/p0` to `n`, each of a package of its name with `pad` in its version.
fn made(n: usize, pad: usize) -> String {
    let own = |i: usize| (format!("/usr/bin/p{i}"), (format!("P{i}"), format!("1.{}", "x".repeat(i % 7 * pad))));
    let bare = (0..n).map(|i| (format!("lib{i}"), "2".to_owned())).collect();
    index::render("st", &["/opt/x".into()], &Db { owners: (0..n).map(own).collect(), bare, whole: true, busy: false })
}

#[test]
fn finds_every_line_and_nothing_else() {
    let file = std::env::temp_dir().join(format!("lsinstalled-index-{}", std::process::id()));
    // From one block to many, with lines shorter and far longer than a block.
    for (n, pad) in [(0, 0), (1, 0), (2, 900), (40, 0), (300, 0), (300, 90), (60, 3000)] {
        let text = made(n, pad);
        fs::write(&file, &text).unwrap();
        for src in [Source::Text(&text), Source::File(fs::File::open(&file).unwrap(), text.len() as u64)] {
            let mut i = Index::open(src).unwrap();
            assert_eq!((&i.stamps[..], &i.dirs[..]), ("st", &["/opt/x".to_owned()][..]));
            for k in 0..n + 3 {
                let version = format!("1.{}", "x".repeat(k % 7 * pad));
                let want = (k < n).then(|| (format!("P{k}"), version.clone()));
                let path = format!("/usr/bin/p{k}");
                assert_eq!(i.owners(&HashSet::from([&path[..]])).unwrap().remove(&path), want, "{path} of {n}");
                let want = (k < n).then(|| (format!("P{k}"), version, vec![path]));
                assert_eq!(i.named(&format!("p{k}")).unwrap().pop(), want, "p{k} of {n}, by another case");
                let want = (k < n).then(|| (format!("lib{k}"), "2".to_owned(), vec![]));
                assert_eq!(i.named(&format!("lib{k}")).unwrap().pop(), want);
            }
            let all: Vec<String> = (0..n + 3).map(|k| format!("/usr/bin/p{k}")).collect();
            assert_eq!(i.owners(&all.iter().map(String::as_str).collect()).unwrap().len(), n, "all in one pass");
        }
    }
    fs::remove_file(&file).unwrap();
}

#[test]
fn one_name_in_many_blocks_and_names_with_odd_bytes() {
    let long = "9".repeat(700);
    let mut bare: Vec<_> = (0..40).map(|i| ("Kernel".to_owned(), format!("{i}{long}"))).collect();
    bare.extend((0..9).map(|i| (format!("kernel-{i}"), long.clone())));
    let odd = ["/usr/bin/a", "/usr/bin/a\tb", "/usr/bin/a b", "/usr/bin/a\u{1}", "/usr/bin/é"];
    let mut owners: Owners = odd.map(|p| (p.to_owned(), (p.to_owned(), "1".to_owned()))).into();
    // Enough to fill blocks before `a`: a tab sorts before SEP, and a longer name after a shorter one.
    owners.extend((0..200).map(|i| (format!("/usr/bin/a\t{i}"), ("tab".to_owned(), long.clone()))));
    let head = "s".repeat(20_000);
    let text = index::render(&head, &[], &Db { owners, bare, whole: true, busy: false });
    let mut i = Index::open(Source::Text(&text)).unwrap();
    assert_eq!(
        (i.named("kernel").unwrap().len(), i.named("kernel-8").unwrap().len(), i.named("kern").unwrap().len()),
        (40, 1, 0)
    );
    for p in odd {
        assert_eq!(i.owners(&HashSet::from([p])).unwrap()[p].0, p);
    }
}

#[test]
fn an_index_cut_short_is_not_used() {
    let text = made(3, 0);
    assert!(Index::open(Source::Text(&text)).is_some());
    assert!(Index::open(Source::Text(&format!("{text}/"))).is_none(), "longer than it says");
    for end in 0..text.len() {
        assert!(Index::open(Source::Text(&text[..end])).is_none(), "cut at {end}");
    }
    let old = text.replacen("pkgs ", "pkgs 0", 1);
    assert!(Index::open(Source::Text(&old)).is_none(), "another format");
}

/// It would say of a program that no package owns it, and of a package that it is not installed.
#[test]
fn an_index_that_cannot_be_read_any_more_is_made_again() {
    let (file, text) = (std::env::temp_dir().join(format!("lsinstalled-lost-{}", std::process::id())), made(300, 0));
    fs::write(&file, &text).unwrap();
    let mut i = Index::open(Source::File(fs::File::open(&file).unwrap(), text.len() as u64)).unwrap();
    let first = HashSet::from(["/usr/bin/p0"]);
    assert_eq!(i.owners(&first).unwrap().len(), 1);
    fs::File::options().write(true).open(&file).unwrap().set_len(5000).unwrap();
    let paths: Vec<String> = (0..300).map(|k| format!("/usr/bin/p{k}")).collect();
    assert_eq!(i.owners(&HashSet::from(["/usr/bin/p99"])), None);
    assert_eq!(i.owners(&paths.iter().map(String::as_str).collect()), None);
    assert_eq!(i.named("p99"), None);
    assert_eq!(i.owners(&first).unwrap().len(), 1, "what was half read is not taken for the block before it");
    // The size is right and a page is empty, as after a power cut: every answer is right or none.
    for at in (4096..text.len()).step_by(4096) {
        let mut b = text.clone().into_bytes();
        let end = b.len().min(at + 4096);
        b[at..end].fill(0);
        fs::write(&file, &b).unwrap();
        let mut i = Index::open(Source::File(fs::File::open(&file).unwrap(), b.len() as u64)).unwrap();
        let mut lost = 0;
        for (k, p) in paths.iter().enumerate() {
            let found =
                [i.owners(&HashSet::from([&p[..]])).map(|o| o.len()), i.named(&format!("p{k}")).map(|n| n.len())];
            assert!(found.iter().all(|n| n.is_none_or(|n| n == 1)), "{p} with zeros from {at}: {found:?}");
            lost += found.iter().filter(|n| n.is_none()).count();
        }
        assert!(lost > 0 || i.named("lib0").is_none() || i.named("lib99").is_none(), "nothing noticed at {at}");
    }
    fs::remove_file(&file).unwrap();
}

/// As a failing disk leaves it: every byte in turn, and every answer is the right one or none.
#[test]
fn an_index_with_another_byte_in_it_never_answers_otherwise() {
    let text = made(60, 0);
    let ask = |b: &[u8]| {
        let Some(mut i) = str::from_utf8(b).ok().and_then(|t| Index::open(Source::Text(t))) else { return [None; 4] };
        let own = i
            .owners(&HashSet::from(["/usr/bin/p7"]))
            .map(|o| o.get("/usr/bin/p7").is_some_and(|o| *o == ("P7".to_owned(), "1.".to_owned())));
        let named = i.named("p7").map(|n| n.len() == 1 && n[0].2 == ["/usr/bin/p7"]);
        let head = (i.stamps == "st" && i.dirs == ["/opt/x"]).then_some(true).or(Some(false));
        [own, named, i.packages().map(|p| p.len() == 120), head]
    };
    assert_eq!(ask(text.as_bytes()), [Some(true); 4]);
    let mut b = text.into_bytes();
    let mut none = 0;
    for at in 0..b.len() {
        for bit in [1, 16] {
            b[at] ^= bit;
            let said = ask(&b);
            assert!(!said.contains(&Some(false)), "byte {at}, bit {bit}: {said:?}");
            none += usize::from(said.contains(&None));
            b[at] ^= bit;
        }
    }
    assert_eq!(none, 2 * b.len(), "every change is noticed by whoever reads all of it");
}
