//! rpm's database in its two other forms, made by hand as rpm and Berkeley DB lay them out, whole and damaged.

use super::*;
use crate::pkg::rpm;

const NDB: &str = "usr/lib/sysimage/rpm/Packages.db";
const BDB: &str = "var/lib/rpm/Packages";

/// The header of a package that has `/usr/bin/NAME`, with `more` bytes of something else in it.
fn header(name: &str, more: usize) -> Vec<u8> {
    with(name, name, 0, more)
}

/// The header of a package `name` whose one file is `/usr/bin/FILE`, marked with `flags`.
fn with(name: &str, file: &str, flags: u32, more: usize) -> Vec<u8> {
    let text = |t: &str| [t.as_bytes(), b"\0"].concat();
    let tags = [
        (1000, 6, text(name)),
        (1001, 6, text("1.2")),
        (1002, 6, text("3")),
        (1005, 6, text(&"x".repeat(more))),
        (1037, 4, flags.to_be_bytes().to_vec()),
        (1117, 8, text(file)),
        (1118, 8, text("/usr/bin/")),
        (1116, 4, vec![0; 4]),
    ];
    let (mut index, mut data) = (Vec::new(), Vec::new());
    for (tag, kind, b) in &tags {
        while kind == &4 && data.len() % 4 != 0 {
            data.push(0);
        }
        index.extend([*tag, *kind, data.len() as u32, 1].iter().flat_map(|n: &u32| n.to_be_bytes()));
        data.extend(b);
    }
    [&(tags.len() as u32).to_be_bytes()[..], &(data.len() as u32).to_be_bytes(), &index, &data].concat()
}

/// One in a page, one of three pages and one of a hundred.
fn packages() -> Vec<(String, Vec<u8>)> {
    [("small", 10), ("middle", 1200), ("big", 50_000), ("last", 0)].map(|(n, more)| (n.into(), header(n, more))).into()
}

fn little(n: &[u32]) -> Vec<u8> {
    n.iter().flat_map(|n| n.to_le_bytes()).collect()
}

fn ndb(all: &[(String, Vec<u8>)]) -> Vec<u8> {
    let slot = u32::from_le_bytes(*b"Slot");
    let mut b = [b"RpmP".to_vec(), little(&[0, 7, 1, 9, 0, 0, 0])].concat();
    let mut blobs = Vec::new();
    // A slot that was given back is among them.
    b.extend(little(&[slot, 0, 0, 0]));
    for (i, (_, h)) in all.iter().enumerate() {
        let (n, at) = (i as u32 + 1, (4096 + blobs.len()) as u32 / 16);
        let blob = [b"BlbS".to_vec(), little(&[n, 1, h.len() as u32]), h.clone()].concat();
        // Up to a block, with a sum and an end that are not read.
        let blocks = (blob.len() + 12).div_ceil(16);
        blobs.extend(blob);
        blobs.resize((at as usize - 256 + blocks) * 16, 0);
        b.extend(little(&[slot, n, at, blocks as u32]));
    }
    while b.len() < 4096 {
        b.extend(little(&[slot, 0, 0, 0]));
    }
    [b, blobs].concat()
}

const PAGE: usize = 512;

/// Two buckets, the second in two pages, and what is long in pages that come after.
fn bdb(all: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut b = vec![0; 5 * PAGE];
    let put = |b: &mut Vec<u8>, at: usize, n: &[u32]| b[at..at + 4 * n.len()].copy_from_slice(&little(n));
    put(&mut b, 12, &[0x0006_1561, 9, PAGE as u32]);
    b[25] = 8;
    // The highest bucket. The first begins after this page, and so does the second: it is one further by its number.
    put(&mut b, 72, &[1, 1, 0]);
    put(&mut b, 96, &[1, 1]);
    b[PAGE + 25] = 13;
    for page in [1, 2, 4] {
        put(&mut b, page * PAGE + 8, &[page as u32]);
    }
    // 2, and what it goes on in: 4. 3 is of nobody.
    b[2 * PAGE + 25] = 2;
    put(&mut b, 2 * PAGE + 16, &[4]);
    b[4 * PAGE + 25] = 13;
    let mut end = [PAGE; 5];
    let mut item = |b: &mut Vec<u8>, page: usize, it: &[u8]| {
        end[page] -= it.len();
        let (at, n) = (page * PAGE, usize::from(b[page * PAGE + 20]));
        b[at + end[page]..][..it.len()].copy_from_slice(it);
        b[at + 26 + 2 * n..][..2].copy_from_slice(&(end[page] as u16).to_le_bytes());
        b[at + 20] += 1;
        b[at + 22..at + 24].copy_from_slice(&(end[page] as u16).to_le_bytes());
    };
    // The last number given to a package.
    item(&mut b, 1, &[1, 0, 0, 0, 0]);
    item(&mut b, 1, &[1, 9, 0, 0, 0]);
    for (i, (_, h)) in all.iter().enumerate() {
        let page = [1, 2, 4, 4][i % 4];
        item(&mut b, page, &[1, i as u8 + 1, 0, 0, 0]);
        if h.len() < 300 {
            item(&mut b, page, &[&[1], &h[..]].concat());
            continue;
        }
        let first = b.len() / PAGE;
        item(&mut b, page, &[&[3, 0, 0, 0][..], &little(&[first as u32, h.len() as u32])].concat());
        let parts = h.chunks(PAGE - 26);
        let last = first + parts.len() - 1;
        for (k, part) in parts.enumerate() {
            let at = b.len();
            b.resize(at + PAGE, 0);
            b[at + 8..at + 12].copy_from_slice(&little(&[(first + k) as u32]));
            b[at + 16..at + 20].copy_from_slice(&little(&[if first + k == last { 0 } else { (first + k) as u32 + 1 }]));
            b[at + 22..at + 24].copy_from_slice(&(part.len() as u16).to_le_bytes());
            b[at + 25] = 7;
            b[at + 26..][..part.len()].copy_from_slice(part);
        }
    }
    b
}

/// Where each form is, and one of it.
fn forms() -> [(&'static str, Vec<u8>); 2] {
    [(NDB, ndb(&packages())), (BDB, bdb(&packages()))]
}

/// As `alternatives` makes them: each Java names the link and none brings it.
#[test]
fn a_link_that_several_packages_only_name_is_of_what_it_leads_to() {
    let d = Root::new("rpm-ghost");
    let all = [
        ("java-21", "java21", 0),
        ("java-21", "java", 64),
        ("java-17", "java", 64),
        ("made", "generated", 64),
        ("tool", "tool", 64),
        ("sh", "sh", 0),
        ("other", "sh", 64),
    ];
    d.write(NDB, ndb(&all.map(|(n, f, flags)| (n.into(), with(n, f, flags, 0)))));
    for f in ["usr/bin/java21", "usr/bin/generated", "usr/bin/sh"] {
        d.write(f, "");
    }
    d.write("opt/mine", "");
    symlink(d.0.join("opt/mine"), d.0.join("usr/bin/tool")).unwrap();
    settle();
    let asked = ["usr/bin/java21", "usr/bin/generated", "usr/bin/tool", "usr/bin/sh"];
    let want = ["java-21 1.2-3", "made 1.2-3", "tool 1.2-3", "sh 1.2-3"];
    let (first, cache) = d.owners(&asked, "");
    assert_eq!(first, want);
    let cache = cache.unwrap();
    assert_eq!(d.owners(&asked, &cache).0, want, "from the cache");
    // Made after the index was: `alternatives` changes no database.
    symlink(d.0.join("usr/bin/java21"), d.0.join("usr/bin/java")).unwrap();
    assert_eq!(d.owners(&["usr/bin/java"], &cache).0, ["java-21 1.2-3"]);
}

#[test]
fn both_forms_give_every_package_and_whose_a_program_is() {
    for (place, b) in forms() {
        let d = Root::new("rpm-forms");
        d.write(place, b);
        settle();
        let (found, cache) = d.named(&["small", "middle", "big", "last", "none"], "");
        let want = ["small", "middle", "big", "last"].map(|n| format!("{n} 1.2-3 /usr/bin/{n}"));
        assert_eq!((&found[..4], &found[4][..]), (&want[..], ""), "{place}");
        assert!(cache.is_some() && unread(&d.0).is_none(), "{place}");
    }
}

#[test]
fn an_empty_database_does_not_hide_the_one_with_packages() {
    let d = Root::new("rpm-two");
    d.write(NDB, ndb(&[]));
    assert_eq!(rpm::rows(&rpm::open(&d.0).unwrap()), (Vec::new(), true));
    d.write(BDB, bdb(&packages()));
    settle();
    assert_eq!(d.named(&["big"], "").0, ["big 1.2-3 /usr/bin/big"]);
}

#[test]
fn one_that_cannot_be_read_is_said_though_an_empty_one_can() {
    let d = Root::new("rpm-shut");
    d.write(NDB, ndb(&[]));
    let mut b = bdb(&packages());
    b[12] = 0;
    d.write(BDB, b);
    assert_eq!((rpm::open(&d.0).is_none(), unread(&d.0)), (true, Some("rpm")));
    // A pipe that nobody writes to is not waited for.
    for p in [NDB, BDB] {
        fs::remove_file(d.0.join(p)).unwrap();
        assert!(std::process::Command::new("mkfifo").arg(d.0.join(p)).status().unwrap().success());
    }
    assert_eq!(unread(&d.0), Some("rpm"));
}

/// Each byte that says where something is, spoiled in turns: never a panic, nor without end, nor a package missed in silence.
/// But for a chain of pages cut short, which looks like any other.
#[test]
fn a_damaged_one_misses_no_package_in_silence() {
    for (place, good) in forms() {
        let d = Root::new("rpm-forms-bad");
        let (mut b, mut missed) = (good.clone(), 0);
        let heads = (0..good.len() / PAGE).flat_map(|p| (0..60).map(move |i| p * PAGE + i));
        // All of the first two headers of the one, and the start of every page of the other.
        let near = (4096..5900).filter(|_| place == NDB);
        for at in heads.chain(near).chain(PAGE - 60..PAGE).filter(|at| place == BDB || *at < 128) {
            for bad in [0, 0xff, good[at] ^ 1] {
                b[at] = bad;
                d.write(place, &b);
                let Some(db) = rpm::open(&d.0) else { continue };
                let mut names = Vec::new();
                let whole = rpm::packages(&db, |n, _, _| names.push(n.to_owned())).is_some();
                missed += usize::from(names.len() < 4);
                let cut = place == BDB && at == 2 * PAGE + 16;
                assert!(names.len() >= 4 || !whole || cut, "{place}: byte {at} as {bad}: only {names:?}");
            }
            b[at] = good[at];
        }
        assert!(missed > 5, "{place}: {missed}: no damage lost a package, and this tested nothing");
    }
}

#[test]
fn says_which_package_manager_is_not_read() {
    let d = Root::new("unread");
    assert_eq!(unread(&d.0), None);
    fs::create_dir_all(d.0.join("var/lib/rpm")).unwrap();
    assert_eq!(unread(&d.0), None, "an empty directory is no database");
    d.write("var/lib/rpm/rpmdb.sqlite", "");
    assert_eq!(unread(&d.0), Some("rpm"));
}
