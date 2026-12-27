//! rpm's database, on one written by SQLite itself (`tests/data/rpmdb.py`).

use super::*;
use crate::pkg::rpm::{self as db, Header};

const DB: &[u8] = include_bytes!("../../../tests/data/rpmdb.sqlite");
const LOG: &[u8] = include_bytes!("../../../tests/data/rpmdb.sqlite-wal");
const PLACE: &str = "usr/lib/sysimage/rpm/rpmdb.sqlite";

#[test]
fn reads_rpm_with_and_without_changes_in_the_log() {
    let d = Root::new("rpm");
    d.write(PLACE, DB);
    settle();
    let names = ["bash", "vim", "tzdata", "big", "p59", "half0"];
    let (found, cache) = d.named(&names, "");
    let want = |vim: &str| {
        let vim = format!("vim {vim} /usr/bin/vim");
        let big = "big 1-1 /usr/bin/big";
        ["bash 5.3-2.fc45 /usr/bin/bash,/usr/bin/sh", &vim, "tzdata 2026e-1.fc45 ", big, "p59 1-59 /usr/bin/p59", ""]
            .map(str::to_owned)
    };
    assert_eq!(found, want("2:9.2-1.fc45"));
    assert_eq!(d.owners(&["usr/bin/sh", "usr/bin/p7"], "").0, ["bash 5.3-2.fc45", "p7 1-7"]);
    assert_eq!(unread(&d.0), None);
    // The log: vim's update is in it whole, and the change after that never ended.
    d.write(&format!("{PLACE}-wal"), LOG);
    settle();
    let (found, again) = d.named(&names, &cache.expect("nothing at work: kept"));
    assert_eq!((found, again), (want("2:9.3-1.fc45").to_vec(), None), "read again, and not kept while rpm works");
}

/// The names of the packages in `d`, read in one go and one by one, and whether the second says that is all.
fn both_ways(d: &Root) -> (Vec<String>, Vec<String>, bool) {
    let file = db::open(&d.0).unwrap();
    let (mut one, mut other) = (Vec::new(), Vec::new());
    let _ = db::packages(&file, |name, ver, _| one.push(format!("{name} {ver}")));
    let (rows, mut whole) = db::rows(&file);
    for (at, len) in rows {
        let db::Rpm::Sqlite(sqlite) = &file else { panic!("another form") };
        assert_eq!(sqlite.cell(at).map_or(len, |r| r.len() as u64), len);
        let name = |h: &Header| db::name(h).map(|(n, v)| other.push(format!("{n} {v}")));
        whole &= db::header(&file, at, name).is_some();
    }
    (one, other, whole)
}

#[test]
fn packages_one_by_one_are_those_read_in_one_go() {
    let d = Root::new("rpm-rows");
    d.write(PLACE, DB);
    d.write(&format!("{PLACE}-wal"), LOG);
    let (one, other, whole) = both_ways(&d);
    assert!(one == other && one.len() > 60 && whole);
    // One leaf lost: said, and what comes before it is there.
    let mut b = DB.to_vec();
    let mut some = 0;
    for at in (512..b.len()).step_by(512).filter(|&at| DB[at] == 13) {
        b[at] = 0;
        d.write(PLACE, &b);
        let (one, other, whole) = both_ways(&d);
        assert!(one == other && (one.len() > 60 || !whole));
        some += usize::from(!whole && !one.is_empty());
        b[at] = 13;
    }
    assert!(some > 0, "no damage left some packages readable: this tested nothing");
}

#[test]
fn a_change_written_in_part_to_the_log_is_not_read() {
    let d = Root::new("rpm-torn");
    d.write(PLACE, DB);
    // The last byte of the first page of vim's update: only the checksum tells.
    let mut log = LOG.to_vec();
    log[32 + 24 + 511] ^= 1;
    d.write(&format!("{PLACE}-wal"), log);
    assert_eq!(d.named(&["vim"], "").0, ["vim 2:9.2-1.fc45 /usr/bin/vim"]);
}

#[test]
fn a_damaged_rpm_database_never_panics_or_hangs_and_is_not_kept() {
    let d = Root::new("rpm-bad");
    let mut b = DB.to_vec();
    for at in (0..b.len()).step_by(7).chain(0..600) {
        let was = std::mem::replace(&mut b[at], 0xff);
        d.write(PLACE, &b);
        d.named(&["bash"], "");
        b[at] = was;
    }
    // One leaf lost at a time: whoever misses a package must not keep the rest as if it were all.
    let names: Vec<String> = (0..60).map(|i| format!("p{i}")).chain(["bash".into(), "vim".into()]).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut partial = 0;
    for at in (512..b.len()).step_by(512).filter(|&at| DB[at] == 13) {
        b[at] = 0;
        d.write(PLACE, &b);
        settle();
        let (found, cache) = d.named(&names, "");
        let whole = named(&d.0, &names, &[], "").0.1;
        let missing = found.iter().filter(|f| f.is_empty()).count();
        assert!(missing == 0 || cache.is_none(), "{missing} missing and kept");
        assert!(missing == 0 || !whole, "{missing} missing without a word");
        partial += usize::from(0 < missing && missing < names.len());
        b[at] = 13;
    }
    assert!(partial > 0, "no damage left some packages readable: this tested nothing");
}

#[test]
fn a_tree_that_leads_back_to_itself_ends() {
    let d = Root::new("rpm-loop");
    let mut b = DB.to_vec();
    // Every inner page of the file: all its children become the page itself.
    for n in 1..b.len() / 512 {
        let p = &mut b[n * 512..][..512];
        if p[0] != 5 {
            continue;
        }
        let me = u32::try_from(n + 1).unwrap().to_be_bytes();
        for i in 0..usize::from(p[4]) {
            let c = usize::from(u16::from_be_bytes([p[12 + 2 * i], p[13 + 2 * i]]));
            p[c..c + 4].copy_from_slice(&me);
        }
        p[8..12].copy_from_slice(&me);
    }
    assert_ne!(b, DB);
    d.write(PLACE, &b);
    settle();
    let t = std::time::Instant::now();
    assert_eq!(d.named(&["bash"], ""), (vec![String::new()], None));
    assert!(t.elapsed().as_secs() < 5);
}

#[test]
fn one_record_told_many_times_is_not_read_many_times() {
    let d = Root::new("rpm-again");
    let mut b = DB.to_vec();
    // The cell of `big`, which goes on in other pages: its length, over 2048, takes two bytes, 16 or more in the first.
    let cell = |p: &[u8], i: usize| usize::from(u16::from_be_bytes([p[8 + 2 * i], p[9 + 2 * i]]));
    let leaves = (1..b.len() / 512).map(|n| n * 512).filter(|&at| DB[at] == 13);
    let find = |at: usize| (0..usize::from(DB[at + 4])).map(|i| cell(&DB[at..], i)).find(|&c| DB[at + c] > 0x90);
    let (at, c) = leaves.clone().find_map(|at| Some((at, find(at)?))).unwrap();
    b[at + 4] = 60;
    for i in 0..60 {
        b[at + 8 + 2 * i..][..2].copy_from_slice(&(c as u16).to_be_bytes());
    }
    d.write(PLACE, &b);
    let ((found, whole), _) = named(&d.0, &["big", "nope"], &[], "");
    assert!(found[0].is_some() && !whole, "read, and then refused");
}
