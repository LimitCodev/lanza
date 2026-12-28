//! Which disks are searched, and what a search of them finds.

use crate::audit::{
    mounts::read,
    raised::{search, store},
};
use crate::sys::{fs, os::unix::fs::PermissionsExt as _, path::PathBuf};

const TYPES: &str = "nodev\tsysfs\nnodev\ttmpfs\nnodev\toverlay\n\text4\n\tbtrfs\n\tvfat\n\tfuseblk\n";

/// The starts, and what is said not to be looked at, of a list of `device part point type`, mounted in that order.
fn of(list: &[&str]) -> (Vec<String>, Vec<String>) {
    let f: Vec<Vec<&str>> = list.iter().map(|l| l.split(' ').collect()).collect();
    let line = |(i, l): (usize, &Vec<&str>)| {
        // Mounted on the last one that leads there, as the kernel has it.
        let on = f[..i].iter().rposition(|m| std::path::Path::new(l[2]).starts_with(m[2])).unwrap_or(99);
        format!("{i} {on} {} {} {} rw,nosuid shared:1 master:2 - {} src rw\n", l[0], l[1], l[2], l[3])
    };
    let m = read(f.iter().enumerate().map(line).collect::<String>().as_bytes(), TYPES);
    (m.starts.iter().map(|p| p.display().to_string()).collect(), m.left)
}

#[test]
fn each_disk_is_searched_once() {
    let starts = |list: &[&str]| of(list).0;
    let root = "8:1 / / ext4";
    assert_eq!(starts(&[root, "0:5 / /proc proc", "8:2 / /boot vfat", "0:6 / /sys sysfs"]), ["/"]);
    assert_eq!(starts(&[root, "8:1 /srv/a /mnt ext4"]), ["/"], "a part of what is searched already");
    assert_eq!(starts(&["8:1 /a / ext4", "8:1 /ab /mnt ext4"]), ["/", "/mnt"], "/ab is not in /a");
    assert_eq!(starts(&["0:9 /@ / btrfs", "0:9 /@home /home btrfs"]), ["/", "/home"]);
    assert_eq!(starts(&[root, "8:3 /p /x ext4", "8:3 / /y ext4", "8:3 / /z ext4"]), ["/", "/y"]);
    assert_eq!(starts(&["0:9 / / overlay", "0:8 / /t tmpfs"]), ["/", "/t"]);
    assert_eq!(starts(&["0:9 / / nfs4"]), ["/"], "the system itself, wherever it is");
    assert_eq!(starts(&[root, r"8:4 / /a\040b\134 ext4"]), ["/", r"/a b\"]);
}

#[test]
fn a_part_that_the_search_of_the_whole_does_not_come_to_is_searched_by_itself() {
    let starts = |list: &[&str]| of(list).0;
    let root = "8:1 / / ext4";
    assert_eq!(starts(&[root, "8:1 /opt /opt ext4"]), ["/", "/opt"], "mounted on itself: the search of / stops there");
    let (part, over) = ("8:1 /srv/a /mnt ext4", "0:8 / /srv tmpfs");
    assert_eq!(starts(&[root, part, over]), ["/", "/srv", "/mnt"], "covered in one place");
    assert_eq!(starts(&[root, part, "0:8 / /srv/a/b tmpfs"]), ["/", "/srv/a/b", "/mnt"], "covered in part");
    assert_eq!(starts(&[root, part, "0:8 / /srv/b tmpfs"]), ["/", "/srv/b"], "beside it");
}

#[test]
fn what_is_under_another_mount_is_not_there() {
    let starts = |list: &[&str]| of(list).0;
    let root = "8:1 / / ext4";
    assert_eq!(starts(&[root, "8:3 / /x ext4", "0:7 / /x proc"]), ["/"]);
    let below = ["8:1 / / ext4", "8:3 / /x/y ext4", "8:3 / /z ext4", "0:7 / /x tmpfs"];
    assert_eq!(starts(&below), ["/", "/z", "/x"], "the hidden one does not stand for the other");
    assert_eq!(starts(&["0:1 / / tmpfs", "8:3 / /x ext4", root]), ["/"], "a system over another");
}

#[test]
fn what_is_not_searched_is_said() {
    let list = ["8:1 / / ext4", "0:4 / /n nfs4", "0:5 / /s fuse.sshfs", "8:9 / /w fuseblk", "0:3 / /c fusectl"];
    let far = of(&[&list[..], &["0:6 / /u unheard", "0:7 / /f fuse"]].concat());
    let said = ["/n (nfs4)", "/s (fuse.sshfs)", "/w (fuseblk)", "/u (unheard)", "/f (fuse)"];
    assert_eq!(far, (vec!["/".into()], said.map(String::from).to_vec()));
}

#[test]
fn only_what_is_inside_a_container_is_counted_with_the_others() {
    let home = "/home/u/.local/share/containers/storage/overlay";
    assert_eq!(store(&format!("{home}/0a/diff/usr/bin/su")), Some(home));
    assert_eq!(store("/var/lib/docker/overlay2/1/merged/x"), Some("/var/lib/docker/overlay2"));
    assert_eq!(store("/home/.snapshots/7/snapshot/u/x"), Some("/home/.snapshots"));
    for p in ["/overlay/x", "/overlay/0a/x", "/overlay/0a/diff", "/overlay/0a/differ/x", "/x"] {
        assert_eq!(store(&format!("/home/u/.local/share/containers/storage{p}")), None, "{p}");
    }
    assert_eq!(store("/tmp/var/lib/docker/overlay2/1/diff/x"), None);
}

#[test]
fn a_search_finds_them_and_stops_where_another_disk_begins() {
    let d = std::env::temp_dir().join(format!("raised-{}", std::process::id()));
    let file = |p: &str, mode| {
        let p = d.join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, "x").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
    };
    for (p, mode) in [("a/b/user", 0o4755), ("group", 0o2755), ("lock", 0o2644), ("not", 0o4644), ("plain", 0o755)] {
        file(p, mode);
    }
    // More than are looked at before the work is shared.
    for i in 0..1200 {
        file(&format!("many/{i}/in/{}", i % 7), if i % 400 == 0 { 0o4711 } else { 0o711 });
    }
    file("other/user", 0o4755);
    std::os::unix::fs::symlink("a/b/user", d.join("link")).unwrap();
    let points = [d.join("other").to_str().unwrap().as_bytes().to_vec()];
    let mut found = search(vec![PathBuf::from(&d)], &points);
    found.programs.sort();
    let names: Vec<_> = found.programs.iter().map(|p| p.strip_prefix(&d).unwrap().to_str().unwrap()).collect();
    assert_eq!(names, ["a/b/user", "group", "many/0/in/0", "many/400/in/1", "many/800/in/2"]);
    assert_eq!((found.seen, found.shut), (2404, 0));
    let single = search(vec![d.join("group"), d.join("plain"), d.join("nope")], &points);
    assert_eq!(
        (single.programs, single.seen, single.shut),
        (vec![d.join("group")], 0, 0),
        "files mounted by themselves"
    );
    let long = search(vec![PathBuf::from("/").join("x".repeat(300))], &points);
    assert_eq!((long.seen, long.shut), (0, 1), "a name that the kernel does not take is not one that is gone");
    fs::set_permissions(d.join("a"), fs::Permissions::from_mode(0o000)).unwrap();
    // Root lists what is closed to all.
    let shut = search(vec![PathBuf::from(&d)], &points).shut;
    assert_eq!(shut, usize::from(fs::read_dir(d.join("a")).is_err()));
    fs::set_permissions(d.join("a"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::remove_dir_all(&d).unwrap();
}

/// What it takes on this machine: `cargo test --release --lib everywhere -- --ignored --nocapture`.
#[test]
#[ignore = "measures"]
fn everywhere_on_this_machine() {
    let m = crate::audit::mounts::mounts().unwrap();
    println!("starts {:?}\nleft {:?}", m.starts, m.left);
    let t = std::time::Instant::now();
    let f = search(m.starts, &m.points);
    println!("{:?}: {} directories, {} shut, {} programs", t.elapsed(), f.seen, f.shut, f.programs.len());
    f.programs.iter().for_each(|p| println!("{}", p.display()));
}
