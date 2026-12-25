//! States as text and compared. What a state is taken from is tested in `src/pkg/tests*`; the whole command, in `tests/cli.sh`.

use super::{
    changes::Kind,
    is_id,
    record::{Program, Record, State, What},
    rows,
    take::Taken,
};
use crate::report::Row;

fn state(records: &[(What, &str, &str)]) -> State {
    State::new(records.iter().map(|&(what, k, v)| Record { what, key: k.into(), value: v.into() }).collect())
}

const D: What = What::Directory;
const F: What = What::Program;
const P: What = What::Package;

/// "kind path-or-package version note" of each change.
fn since(before: &[(What, &str, &str)], now: &[(What, &str, &str)]) -> Vec<String> {
    let line = |r: Row<Kind>| {
        let (name, version) = r.package.unwrap_or((r.path, String::new()));
        format!("{:?} {name} {version} {}", r.kind, r.note).trim_end().to_owned()
    };
    rows(&state(before), &Taken::of(state(now))).into_iter().map(line).collect()
}

#[test]
fn the_text_is_the_state_and_nothing_else_is() {
    let s = state(&[(P, "b", "1"), (P, "a", "2"), (D, "/x", ""), (F, "/x/new\nline\t", "1.2.3.4"), (P, "a", "2")]);
    assert_eq!(s.records.len(), 4, "the same twice is once");
    assert_eq!(State::parse(&s.text()), Some(s.clone()));
    assert_eq!(state(&[]).records, State::parse(&state(&[]).text()).unwrap().records);
    let t = s.text();
    for cut in (0..t.len()).filter(|&n| t.is_char_boundary(n)) {
        assert!(State::parse(&t[..cut]).is_none_or(|c| c.id() != s.id()), "cut at {cut}");
    }
}

#[test]
fn the_name_does_not_depend_on_the_order_and_does_on_all_the_rest() {
    let s = state(&[(P, "a", "1"), (P, "b", "1"), (F, "/x/a", "1.1.1.1")]);
    assert_eq!(s.id(), state(&[(F, "/x/a", "1.1.1.1"), (P, "b", "1"), (P, "a", "1")]).id());
    assert!(is_id(&s.id()), "{}", s.id());
    let other = [
        state(&[(P, "a", "1"), (P, "b", "2"), (F, "/x/a", "1.1.1.1")]),
        state(&[(P, "a", "1"), (P, "b", "1"), (F, "/x/a", "1.1.2.1")]),
        state(&[(P, "a", "1"), (P, "b", "1")]),
        state(&[(P, "a", "1"), (P, "b", "1"), (P, "/x/a", "1.1.1.1")]),
        state(&[(P, "a", "1"), (P, "b", "1"), (F, "/x/a", "1.1.1.1"), (D, "/x", "")]),
    ];
    assert!(other.iter().all(|o| o.id() != s.id()));
    // Two fields never read as one with their border elsewhere, whatever bytes a database has.
    assert_ne!(state(&[(P, "a", "b\0p\0c\0d")]).id(), state(&[(P, "a", "b"), (P, "c", "d")]).id());
    // Kept states are found by it: another format needs another first line.
    assert_eq!(state(&[(P, "zlib", "1.3")]).id(), "7027e62fd30735ee");
}

#[test]
fn only_what_this_program_names_is_a_name() {
    assert!(is_id("0123456789abcdef"));
    for bad in [
        "",
        "0123456789abcde",
        "0123456789abcdef0",
        "0123456789ABCDEF",
        "../../../../etc/",
        "0123456789abcde/",
        "é123456789abcde",
    ] {
        assert!(!is_id(bad), "{bad}");
    }
}

#[test]
fn tells_what_came_went_and_changed() {
    let before = [(P, "gone", "1"), (P, "same", "1"), (P, "up", "1:2-1"), (F, "/no/a", "1.86400.1.1")];
    let now = [(P, "came", "3"), (P, "same", "1"), (P, "up", "1:2-2"), (F, "/no/b", "1.86400.1.1")];
    assert_eq!(
        since(&before, &now),
        [
            "Removed /no/a",
            "Added /no/b  last changed 1970-01-02T00:00:00Z",
            "Added came 3",
            "Removed gone 1",
            "Changed up 1:2-2 was 1:2-1"
        ]
    );
    assert_eq!(since(&now, &now), [""; 0]);
    assert_eq!(since(&[], &now).len(), 4);
    assert_eq!(since(&now, &[]).len(), 4);
}

#[test]
fn versions_side_by_side_come_and_go_by_themselves() {
    let kernels = |v: &[&'static str]| v.iter().map(|v| (P, "kernel", *v)).collect::<Vec<_>>();
    assert_eq!(since(&kernels(&["1", "2"]), &kernels(&["1", "2", "3"])), ["Added kernel 3"]);
    assert_eq!(since(&kernels(&["1", "2"]), &kernels(&["2"])), ["Removed kernel 1"]);
    assert_eq!(since(&kernels(&["1", "2"]), &kernels(&["2", "3"])), ["Changed kernel 3 was 1"]);
    assert_eq!(
        since(&kernels(&["1", "2"]), &kernels(&["3"])),
        ["Removed kernel 1", "Removed kernel 2", "Added kernel 3"]
    );
}

#[test]
fn a_directory_that_cannot_be_listed_hides_and_does_not_remove() {
    let open = [(D, "/no", ""), (F, "/no/a", "1.86400.1.1"), (F, "/no/deep/b", "1.86400.1.1")];
    let shut = [(D, "/no", "shut"), (F, "/no/deep/b", "1.86400.1.1")];
    assert_eq!(since(&open, &shut), ["Changed /no  this user cannot list it any more"]);
    assert_eq!(since(&shut, &open), ["Changed /no  this user can list it now"]);
}

#[test]
fn a_program_with_a_version_of_its_own_changes_with_it() {
    let snap = |v: &str| Program {
        stamp: "1.86400.1.1".into(),
        package: Some(("zz-fox".into(), v.into())),
        target: "/usr/bin/sn\nap".into(),
    };
    assert_eq!(Program::parse(&snap("1").text()), snap("1"));
    assert_eq!(Program::parse(&Program::default().text()), Program::default());
    assert_eq!(
        since(&[(F, "/no/zz-fox", &snap("1").text())], &[(F, "/no/zz-fox", &snap("2").text())]),
        ["Changed zz-fox 2 was 1; a link to /usr/bin/sn\nap; last changed 1970-01-02T00:00:00Z"]
    );
}
