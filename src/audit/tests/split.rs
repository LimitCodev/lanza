//! The audit in parts: added up they are what one alone finds, in the same order, and none can be lost without a word.

use super::*;
use crate::audit::Row;

fn row(kind: Kind, path: &str, package: Option<(&str, &str)>, note: &str) -> Row {
    Row { kind, path: path.into(), package: package.map(|(n, v)| (n.into(), v.into())), note: note.into() }
}

/// Everything an audit says, to compare.
fn all(a: &Audit) -> String {
    let rows: Vec<_> = a.rows.iter().map(|r| (r.kind, &r.path, &r.package, &r.note)).collect();
    let counts = [a.packages, a.files, a.compared, a.vouched, a.unknown, a.unknown_files, a.dpkg];
    format!("{rows:?} {counts:?} {:?} {} {}", a.undigested, a.whole, a.busy)
}

/// Different numbers in each count, and texts with all that a path or a note may hold.
fn found(root: &std::path::Path) -> Audit<'_> {
    let mut a = Audit::new(root, false);
    (a.packages, a.files, a.compared, a.vouched) = (3, 1 << 40, 70_000, 5);
    (a.unknown, a.unknown_files, a.dpkg, a.busy) = (6, 7, 8, true);
    a.undigested = vec!["one".into(), String::new(), "é".into()];
    a.rows = Kind::ALL.iter().map(|k| row(k.0, "/a\nb\t\0c", Some(("p\0q", "")), "is \u{fffd}")).collect();
    a.rows.push(row(Kind::Unowned, "", None, ""));
    a
}

#[test]
fn what_is_found_comes_back_whole_or_is_said_not_to_be() {
    let d = Root::new("split-pack");
    let sent = found(&d.0).pack();
    let mut a = Audit::new(&d.0, false);
    assert_eq!(a.add(&sent), 3);
    assert_eq!(all(&a), all(&found(&d.0)));
    assert!(a.whole && a.busy);
    // On top of what there was.
    assert_eq!(a.add(&sent), 3);
    assert_eq!((a.packages, a.files, a.dpkg, a.rows.len(), a.undigested.len()), (6, 2 << 40, 16, 14, 6));
    let mut lost = found(&d.0);
    lost.whole = false;
    a.add(&lost.pack());
    a.add(&sent);
    assert!(!a.whole, "one that was not whole is enough");
    for cut in 0..sent.len() {
        let mut a = Audit::new(&d.0, false);
        a.add(&sent[..cut]);
        assert!(!a.whole, "{cut} bytes of {}", sent.len());
    }
}

#[test]
fn many_say_what_one_would_in_the_order_they_were_given() {
    let d = Root::new("split-order");
    let items: Vec<usize> = (0..700).collect();
    let mut a = Audit::new(&d.0, true);
    a.beside = Some(|a| a.rows.push(row(Kind::Noexec, "beside", None, "")));
    // The last are the heaviest, and so the first to be looked at.
    let weigh = |i: &usize| *i as u64;
    let each = a.split(&items, weigh, |a, i| {
        assert_eq!((a.packages, a.rows.len(), a.root), (0, 0, &*d.0), "with an audit of its own");
        a.packages += i % 3;
        a.undigested.push(i.to_string());
        a.rows.push(row(Kind::Gone, &i.to_string(), None, ""));
    });
    assert_eq!(each, items.iter().map(|i| i % 3).collect::<Vec<_>>());
    assert_eq!(a.packages, each.iter().sum::<usize>());
    let want: Vec<String> = items.iter().map(usize::to_string).collect();
    assert_eq!(a.undigested, want);
    let paths: Vec<&str> = a.rows.iter().map(|r| &r.path[..]).collect();
    assert_eq!(paths[0], "beside");
    assert!(paths[1..].iter().eq(want.iter()));
    // Each knows which users the kernel does not tell, and whether all is to be read.
    a.nobody = Some(7);
    a.split(&items[..9], weigh, |a, _| a.whole = a.nobody == Some(7) && a.like().nobody == a.nobody);
    assert!(a.whole);
    // Only once, and not where there is nothing it could be beside.
    a.rows.clear();
    a.split(&items[..2], weigh, |_, _| ());
    assert_eq!(a.rows.len(), 0);
    a.beside = Some(|_| ());
    assert_eq!(a.split(&[] as &[usize], weigh, |_, _| ()), Vec::<usize>::new());
    assert!(a.beside.is_some(), "still to be done");
}
