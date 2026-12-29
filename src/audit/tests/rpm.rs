//! rpm: one package's header, built by hand.

use super::*;
use crate::{
    audit::rpm::{audit, package},
    pkg::rpm::Header,
};

/// Values of a tag: its type, how many, and their bytes.
type Tag = (u32, u32, u32, Vec<u8>);

fn words(tag: u32, w: &[&str]) -> Tag {
    (tag, 8, w.len() as u32, w.iter().flat_map(|w| [w.as_bytes(), b"\0"].concat()).collect())
}

fn numbers(tag: u32, n: &[u32]) -> Tag {
    (tag, 4, n.len() as u32, n.iter().flat_map(|n| n.to_be_bytes()).collect())
}

fn header(tags: &[Tag]) -> Vec<u8> {
    let (mut index, mut data) = (Vec::new(), Vec::new());
    for (tag, kind, n, b) in tags {
        index.extend([*tag, *kind, data.len() as u32, *n].iter().flat_map(|n| n.to_be_bytes()));
        data.extend(b);
    }
    [&(tags.len() as u32).to_be_bytes()[..], &(data.len() as u32).to_be_bytes(), &index, &data].concat()
}

/// Files of the package: name in `usr/bin`, content, flags, state, and what of it is to be compared.
type Of = (&'static str, &'static str, u32, u8, u32);
const FILES: [Of; 7] = [
    ("tool", "program", 0, 0, u32::MAX),
    ("conf", "default", 1 | 16, 0, u32::MAX),
    ("ghost", "", 64, 0, u32::MAX),
    ("left", "document", 2, 2, u32::MAX),
    ("maybe", "text", 8, 0, u32::MAX),
    ("moving", "state", 0, 0, 64),
    ("alias", "", 0, 0, u32::MAX),
];

fn root(name: &str) -> Root {
    let d = Root::new(name);
    for (n, t, ..) in FILES.iter().filter(|f| f.3 == 0 && f.2 != 64 && f.0 != "alias") {
        d.install(&format!("usr/bin/{n}"), t);
        d.chmod(&format!("usr/bin/{n}"), 0o644);
    }
    symlink("tool", d.at("usr/bin/alias")).unwrap();
    d
}

/// The header of a package installed `ago` seconds ago.
fn made(ago: u64) -> Vec<u8> {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
    let link = |f: &Of| f.0 == "alias";
    let sum = |f: &Of| if link(f) { String::new() } else { hex(&of(Algo::Sha256, f.1.as_bytes())) };
    let modes: Vec<u8> =
        FILES.iter().flat_map(|f| if link(f) { 0o120_777u16 } else { 0o100_644 }.to_be_bytes()).collect();
    let column = |c: fn(&Of) -> u32| FILES.iter().map(c).collect::<Vec<_>>();
    let sums: Vec<String> = FILES.iter().map(sum).collect();
    header(&[
        words(1000, &["tool"]),
        words(1001, &["2"]),
        words(1002, &["3.fc45"]),
        numbers(1008, &[(now - ago) as u32]),
        numbers(1028, &column(|f| if f.0 == "alias" { 4 } else { f.1.len() as u32 })),
        (1029, 1, 7, FILES.iter().map(|f| f.3).collect()),
        (1030, 3, 7, modes),
        words(1035, &sums.iter().map(String::as_str).collect::<Vec<_>>()),
        words(1036, &["", "", "", "", "", "", "tool"]),
        numbers(1037, &column(|f| f.2)),
        numbers(1045, &column(|f| f.4)),
        numbers(1116, &[0; 7]),
        words(1117, &FILES.map(|f| f.0)),
        words(1118, &["/usr/bin/"]),
        numbers(5011, &[8]),
    ])
}

fn look(d: &Root, ago: u64) -> (Vec<String>, [usize; 3]) {
    let b = made(ago);
    d.audit(|a| package(a, &Header::new(&b).unwrap()).unwrap(), false)
}

#[test]
fn what_nobody_changed_is_not_read() {
    let d = root("rpm-same");
    // Installed a second from now, that the end of this one may not pass before the files are there. The link was just
    // made, with both times at once, and configuration is always read.
    assert_eq!(look(&d, 0), (vec![], [5, 2, 3]));
    assert_eq!(look(&d, 100), (vec![], [5, 4, 0]), "changed after it: all read but the one that says it moves");
}

#[test]
fn changes_are_told_as_each_file_wants_them() {
    let d = root("rpm-changed");
    d.forge("usr/bin/tool", "PROGRAM");
    d.forge("usr/bin/conf", "DEFAULT");
    d.write("usr/bin/moving", "other state");
    fs::remove_file(d.at("usr/bin/maybe")).unwrap();
    fs::remove_file(d.at("usr/bin/alias")).unwrap();
    symlink("conf", d.at("usr/bin/alias")).unwrap();
    let want = [
        "altered usr/bin/alias a link to conf, was to tool",
        "altered usr/bin/tool its content differs",
        "config usr/bin/conf its content differs",
    ];
    assert_eq!(look(&d, 100).0, want);
    fs::remove_file(d.at("usr/bin/tool")).unwrap();
    d.chmod("usr/bin/moving", 0o666);
    assert_eq!(look(&d, 100).0[1], "altered usr/bin/moving mode 0666, was 0644");
    assert_eq!(look(&d, 100).0[2..], ["config usr/bin/conf its content differs", "gone usr/bin/tool"]);
}

#[test]
fn what_was_prepared_before_the_installation_is_read() {
    let d = root("rpm-before");
    // Files older than the package: moved into place with their directory, which leaves their times.
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
    let b = made(0);
    let later = |b: &[u8]| {
        let (from, to) = ((now as u32).to_be_bytes(), (now as u32 + 60).to_be_bytes());
        let at = b.windows(4).position(|w| w == from).unwrap();
        [&b[..at], &to, &b[at + 4..]].concat()
    };
    let b = later(&b);
    assert_eq!(d.audit(|a| package(a, &Header::new(&b).unwrap()).unwrap(), false), (vec![], [5, 4, 0]));
}

/// A package with one file, of which `verify` is to be compared.
fn one(name: &[u8], sum: &str, algo: u32, verify: u32) -> Vec<u8> {
    header(&[
        words(1000, &["p"]),
        words(1001, &["1"]),
        words(1002, &["1"]),
        numbers(1008, &[1]),
        numbers(1028, &[4]),
        (1029, 1, 1, vec![0]),
        (1030, 3, 1, 0o100_644u16.to_be_bytes().into()),
        words(1035, &[sum]),
        words(1036, &[""]),
        numbers(1037, &[0]),
        words(1039, &["root"]),
        words(1040, &["wheel"]),
        numbers(1045, &[verify]),
        numbers(1116, &[0]),
        (1117, 8, 1, [name, b"\0"].concat()),
        words(1118, &["/usr/bin/"]),
        words(5010, &["cap_net_raw=ep"]),
        numbers(5011, &[algo]),
    ])
}

#[test]
fn owners_digests_not_known_and_names_that_are_not_text() {
    let d = Root::new("rpm-one");
    let name = <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(b"usr/bin/n\xff");
    fs::create_dir_all(d.at("usr/bin")).unwrap();
    fs::write(d.0.join(name), "text").unwrap();
    fs::set_permissions(d.0.join(name), fs::Permissions::from_mode(0o644)).unwrap();
    let told = |b: Vec<u8>| {
        let mut a = Audit::new(&d.0, false);
        package(&mut a, &Header::new(&b).unwrap()).unwrap();
        let notes: Vec<String> = a.rows.iter().map(|r| r.note.split("; last").next().unwrap().into()).collect();
        (notes.join("|"), a.undigested.len())
    };
    // Only `root` is the same number on every machine.
    let uid = fs::metadata(&d.0).unwrap().uid();
    let owner = if uid == 0 { String::new() } else { format!("owner {uid}, was 0") };
    let good = hex(&of(Algo::Sha256, b"text"));
    assert_eq!(told(one(b"n\xff", &good, 8, u32::MAX)), (owner.clone(), 0));
    // SHA-512 is not known here: it is said, and the size compared.
    let long = "a".repeat(128);
    assert_eq!(told(one(b"n\xff", &long, 10, u32::MAX)), (owner.clone(), 1));
    fs::write(d.0.join(name), "longer").unwrap();
    assert!(told(one(b"n\xff", &long, 10, u32::MAX)).0.starts_with("6 bytes, was 4"));
    // Each check that its package does not want, not made.
    fs::set_permissions(d.0.join(name), fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(told(one(b"n\xff", &good, 8, 0)), (String::new(), 0));
    assert_eq!(told(one(b"n\xff", &good, 8, 64)), ("mode 0600, was 0644".into(), 0));
    assert_eq!(told(one(b"n\xff", &good, 8, 2)), ("6 bytes, was 4".into(), 0));
    assert_eq!(told(one(b"n\xff", &good, 8, 1)), ("its content differs".into(), 0));
    // It lacks what was recorded, which is not told. What it has besides takes root to try: `tests/powers.sh` does.
    assert_eq!(told(one(b"n\xff", &good, 8, 256)), (String::new(), 0));
}

const DB: &[u8] = include_bytes!("../../../tests/data/rpmaudit.sqlite");

#[test]
fn a_database_is_looked_at_whole_or_said_not_to_be() {
    let d = Root::new("rpm-database");
    let look = || {
        let mut a = Audit::new(&d.0, false);
        audit(&mut a);
        let mut names: Vec<String> = a.rows.iter().map(|r| r.package.clone().unwrap().0).collect();
        names.sort();
        (a.whole, a.packages, a.files, names)
    };
    assert_eq!(look(), (true, 0, 0, vec![]), "a machine without rpm");
    d.write("var/lib/rpm/rpmdb.sqlite", DB);
    // Packages of 1 to 12 files, none of them there.
    let all: Vec<String> = (0..12).flat_map(|i| vec![format!("p{i:02}"); i + 1]).collect();
    assert_eq!(look(), (true, 12, 78, all));
    let (mut b, mut partial) = (DB.to_vec(), 0);
    // A page lost: one that leads to others, or that a header goes on in. The rest is still told.
    for at in (512..DB.len()).step_by(512) {
        let was = b[at..at + 8].to_vec();
        b[at..at + 8].fill(0);
        d.write("var/lib/rpm/rpmdb.sqlite", &b);
        let (whole, packages, ..) = look();
        assert!(!whole || packages == 12, "{packages} at {at} without a word");
        partial += usize::from(!whole && packages > 0);
        b[at..at + 8].copy_from_slice(&was);
    }
    assert!(partial > 0, "no damage left some packages readable: this tested nothing");
}
