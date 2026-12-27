//! Tests of the packages told by their path, on trees laid out as each manager does.

use super::*;
use std::os::unix::fs::symlink;

/// A directory with `links` (path, target) and `files` (path, text), removed at the end.
struct Tree(PathBuf);

impl Tree {
    fn new(name: &str, files: &[(&str, &[u8])], links: &[(&str, &str)]) -> Self {
        let d =
            fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("lsinstalled-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let at = |p: &str| {
            let p = d.join(p);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            p
        };
        for (p, t) in files {
            fs::write(at(p), t).unwrap();
        }
        for (p, to) in links {
            symlink(to, at(p)).unwrap();
        }
        Tree(d)
    }

    fn owner(&self, p: &str) -> String {
        let at = |d: &str| self.0.join(d);
        let own = owner_in(at(p).to_str().unwrap(), || vec![at("flatpak")], &[at("snap")], &at("Cellar"));
        own.map_or("-".into(), |(n, v)| format!("{n} {v}"))
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const COMMIT: &str = "acc13d37bd4e1402f83474d24bb343590a822881278d2e3d212a4a8b4779fcc5";

#[test]
fn flatpak_apps_and_runtimes() {
    // As a real one: the text before it, and the type after the value.
    let deploy = b"flathub\0appdata-name\0\0\0\0Bruno\0\0s\r\0\0\0\0\0\0\0appdata-version\0v4.3.0\0\0s\x10\0\0";
    assert_eq!(deploy.windows(16).position(|w| w == b"appdata-version\0").unwrap() % 8, 0);
    let app = format!("flatpak/app/org.x.App/x86_64/stable/{COMMIT}");
    let run = format!("flatpak/runtime/org.x.Platform/x86_64/25.08/{COMMIT}");
    let t = Tree::new(
        "flatpak",
        &[
            (&format!("{app}/deploy"), deploy),
            (&format!("{app}/export/bin/org.x.App"), b""),
            (&format!("{run}/deploy"), b"flathub\0no version"),
            (&format!("flatpak/app/org.x.App/x86_64/beta/{COMMIT}/deploy"), b"appdata-version\0v3\0"),
        ],
        &[
            ("flatpak/app/org.x.App/current", "x86_64/stable"),
            ("flatpak/app/org.x.App/x86_64/stable/active", COMMIT),
            ("flatpak/app/org.x.App/x86_64/beta/active", COMMIT),
            ("flatpak/runtime/org.x.Platform/x86_64/25.08/active", COMMIT),
            ("flatpak/exports/bin/org.x.App", "../../app/org.x.App/current/active/export/bin/org.x.App"),
        ],
    );
    assert_eq!(t.owner("flatpak/exports/bin/org.x.App"), "org.x.App v4.3.0");
    let named = |n| named_in(n, &[t.0.join("flatpak")], &[], &t.0);
    let one = |what: &str, v: &str| Some((what.to_owned(), vec![v.to_owned()]));
    let app = ("Flatpak app: flatpak run org.x.App".to_owned(), vec!["v4.3.0".to_owned(), "v3".to_owned()]);
    assert_eq!(named("org.x.App"), Some(app), "the one `flatpak run` starts first");
    assert_eq!(named("org.x.Platform"), one("Flatpak runtime", ""));
    assert_eq!((named("org.x"), named(".."), named("")), (None, None, None));
}

#[test]
fn a_snap_is_not_the_package_of_the_snap_command() {
    let t = Tree::new(
        "snap",
        &[
            ("usr/bin/snap", b""),
            ("snap/firefox/4793/meta/snap.yaml", b"name: firefox\nversion: 146.0.1-1\n"),
            ("snap/lxd/9/meta/snap.yaml", b"name: lxd\nversion: '6.1'\n"),
            ("snap/bin/mine", b""),
        ],
        &[
            ("snap/firefox/current", "4793"),
            ("snap/lxd/current", "9"),
            ("snap/bin/firefox", "/usr/bin/snap"),
            ("snap/bin/lxd.lxc", "/usr/bin/snap"),
            ("snap/bin/lxc", "lxd.lxc"),
            ("snap/bin/gone", "/usr/bin/snap"),
        ],
    );
    let own = ["firefox", "lxd.lxc", "lxc", "gone", "mine"].map(|n| t.owner(&format!("snap/bin/{n}")));
    assert_eq!(own, ["firefox 146.0.1-1", "lxd 6.1", "lxd 6.1", "-", "-"]);
    assert_eq!(named_in("lxd", &[], &[t.0.join("snap")], &t.0), Some(("snap".into(), vec!["6.1".into()])));
}

#[test]
fn nix_store_names() {
    let hash = "ms53k7z85zlaa29firfhh81sxyr5haz3";
    let own = |n: &str| store(&format!("/nix/store/{hash}-{n}/bin/x")).map(|(n, v)| format!("{n} {v}"));
    let got = ["git-minimal-2.56.1", "coreutils-full-9.12", "curl-8.23.0-bin", "source", "a-b-", "lib-_2"];
    let want = ["git-minimal 2.56.1", "coreutils-full 9.12", "curl 8.23.0", "source ", "a-b- ", "lib _2"];
    assert_eq!(got.map(own), want.map(|w| Some(w.to_owned())));
    assert_eq!(store("/nix/store/short-1/bin/x"), None);
    assert_eq!(store("/usr/bin/x"), None);
    assert_eq!(store(&format!("/tmp/nix/store/{hash}-git-2/bin/x")), None, "not the store");
}

#[test]
fn homebrew_kegs() {
    let t = Tree::new(
        "brew",
        &[
            ("Cellar/ripgrep/15.1.0/INSTALL_RECEIPT.json", b"{}"),
            ("Cellar/ripgrep/15.1.0/bin/rg", b""),
            ("Cellar/ripgrep/14.0/INSTALL_RECEIPT.json", b"{}"),
            ("Cellar/ripgrep/9.0/INSTALL_RECEIPT.json", b"{}"),
            ("Cellar/x/1/bin/x", b""),
        ],
        &[("bin/rg", "../Cellar/ripgrep/15.1.0/bin/rg"), ("opt/ripgrep", "../Cellar/ripgrep/15.1.0")],
    );
    assert_eq!((t.owner("bin/rg"), t.owner("Cellar/x/1/bin/x")), ("ripgrep 15.1.0".into(), "-".into()));
    let named = named_in("ripgrep", &[], &[], &t.0.join("Cellar"));
    assert_eq!(named, Some(("Homebrew formula".into(), ["15.1.0", "14.0", "9.0"].map(str::to_owned).into())));
}
