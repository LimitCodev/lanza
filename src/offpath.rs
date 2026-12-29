//! Where a program is that `PATH` does not lead to. nvm, rustup, cargo and their like put themselves on `PATH` in the files a
//! person's shell reads when it starts; an agent's shell reads none, and what is installed looks missing. Looked for only
//! once a name is missing everywhere else.

use crate::lookup::some;
use crate::sys::prelude::*;
use crate::sys::{
    collections::HashSet,
    env, fs,
    os::unix::fs::{MetadataExt as _, PermissionsExt as _},
    sync::OnceLock,
};
use crate::{cmds, out, why};

/// Directories of programs, the likeliest first. `$NAME` at the start is that variable; `*` is any text in one name, and
/// what it stands for goes from the newest version to the oldest. Never in a directory of thousands: listing `/usr/lib` takes
/// three times as long as the rest of the answer.
const PLACES: &[&str] = &[
    "/usr/local/bin",
    "/usr/bin",
    "/bin",
    "/usr/local/sbin",
    "/usr/sbin",
    "/sbin",
    "$HOME/.local/bin",
    "$HOME/bin",
    "$CARGO_HOME/bin",
    "$HOME/.cargo/bin",
    "$RUSTUP_HOME/toolchains/*/bin",
    "$HOME/.rustup/toolchains/*/bin",
    "$NVM_DIR/versions/node/*/bin",
    "$HOME/.nvm/versions/node/*/bin",
    "$HOME/.local/share/fnm/node-versions/*/installation/bin",
    "$HOME/.volta/bin",
    "$HOME/.bun/bin",
    "$HOME/.deno/bin",
    "$HOME/.local/share/pnpm",
    "$HOME/.local/share/pnpm/bin",
    "$HOME/.npm-global/bin",
    "$HOME/.yarn/bin",
    "$PYENV_ROOT/versions/*/bin",
    "$HOME/.pyenv/versions/*/bin",
    "$HOME/.local/share/uv/python/*/bin",
    "$HOME/miniconda3/bin",
    "$HOME/miniforge3/bin",
    "$HOME/anaconda3/bin",
    "$GOBIN",
    "$GOPATH/bin",
    "$HOME/go/bin",
    "/go/bin",
    "$HOME/.rbenv/versions/*/bin",
    "$HOME/.rvm/rubies/*/bin",
    "$HOME/.sdkman/candidates/*/current/bin",
    "$HOME/.local/share/mise/installs/*/*/bin",
    "$HOME/.asdf/installs/*/*/bin",
    "$HOME/.dotnet",
    "$HOME/.dotnet/tools",
    "$HOME/.config/composer/vendor/bin",
    "$HOME/.ghcup/bin",
    "$HOME/.juliaup/bin",
    "$HOME/.opam/*/bin",
    "$HOME/.krew/bin",
    "$HOME/.opencode/bin",
    "$HOME/flutter/bin",
    "$HOME/Android/Sdk/platform-tools",
    "/usr/local/*/bin",
    "/usr/lib/jvm/*/bin",
    "/usr/lib/postgresql/*/bin",
    "/opt/*/bin",
    "/opt/*",
    "/usr/games",
    "/usr/local/games",
    "/snap/bin",
    "/var/lib/snapd/snap/bin",
    "/var/lib/flatpak/exports/bin",
    "$HOME/.local/share/flatpak/exports/bin",
    "/home/linuxbrew/.linuxbrew/bin",
    "/home/linuxbrew/.linuxbrew/sbin",
    "$HOME/.nix-profile/bin",
    "$HOME/.local/state/nix/profiles/profile/bin",
    "/etc/profiles/per-user/*/bin",
    "/nix/var/nix/profiles/default/bin",
    "/run/current-system/sw/bin",
    "/nix/var/nix/profiles/system/sw/bin",
];

/// With more names times directories than these, the directories are listed, once: that costs as much as asking the kernel
/// for these many files.
const MANY: usize = 10_000;

/// Where `name`, one of `asked`, is and starts; or with `Err`, where it is, and why it does not start.
pub fn find(name: &str, asked: usize) -> Option<Result<String, String>> {
    static DIRS: OnceLock<Vec<String>> = OnceLock::new();
    static NAMES: OnceLock<(HashSet<String>, Vec<String>)> = OnceLock::new();
    let mut dirs = DIRS.get_or_init(|| expand(PLACES, |k| env::var(k).ok(), cmds::path_dirs()));
    if asked * dirs.len() > MANY {
        let (all, shut) = NAMES.get_or_init(|| names(dirs));
        dirs = if all.contains(name) { dirs } else { shut };
    }
    let (mut good, mut bad, mut libs) = (Vec::new(), None, why::Libs::default());
    for (p, runs) in cmds::copies(name, dirs) {
        let why = if runs { why::broken(&p, &mut libs) } else { Some(why::denied(&p)) };
        match why {
            None => good.push(p),
            // A text beside the programs, as in `/opt/*`, is none of them.
            Some(_) if !runs && fs::metadata(&p).is_ok_and(|m| m.permissions().mode() & 0o111 == 0) => {}
            Some(why) => bad = bad.or(Some(format!("{}: {}", out::name(&p), why.trim_start_matches("there, but ")))),
        }
    }
    if good.is_empty() {
        return bad.map(|b| Err(format!("there, but not on PATH, and does not run: {b}")));
    }
    Some(Ok(format!("there, but not on PATH: {}", some(&good, 3))))
}

/// The names of all files in `dirs`, and those of `dirs` that cannot be listed: their files can still be asked for.
fn names(dirs: &[String]) -> (HashSet<String>, Vec<String>) {
    let (mut all, mut shut) = (HashSet::new(), Vec::new());
    for d in dirs {
        match fs::read_dir(d).and_then(Iterator::collect::<Result<Vec<_>, _>>) {
            Ok(files) => all.extend(files.iter().map(|e| e.file_name().to_string_lossy().into_owned())),
            Err(_) => shut.push(d.clone()),
        }
    }
    (all, shut)
}

fn expand(places: &[&str], var: impl Fn(&str) -> Option<String>, but: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for p in places {
        let (start, rest) = match p.strip_prefix('$') {
            Some(p) => {
                let (name, rest) = p.split_once('/').unwrap_or((p, ""));
                (var(name).unwrap_or_default(), rest)
            }
            None => ("/".into(), &p[1..]),
        };
        // Not set, or from the directory of who asks: of no machine. `GOPATH` can have several.
        let starts = start.split(':').filter(|s| s.starts_with('/'));
        let mut found: Vec<String> = starts.map(|s| s.trim_end_matches('/').to_owned()).collect();
        for part in rest.split('/').filter(|p| !p.is_empty()) {
            found = match part.split_once('*') {
                None => found.iter().map(|d| format!("{d}/{part}")).collect(),
                Some((a, z)) => found.iter().flat_map(|d| named(d, a, z)).collect(),
            };
        }
        out.extend(found);
    }
    let mut seen = HashSet::new();
    out.retain(|d| !but.contains(d) && fs::metadata(d).is_ok_and(|m| m.is_dir() && seen.insert((m.dev(), m.ino()))));
    out
}

/// The directories in `dir` with a name that starts with `a` and ends with `z`, the newest version first.
fn named(dir: &str, a: &str, z: &str) -> Vec<String> {
    let mut names = Vec::new();
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(n) = e.file_name().into_string() else { continue };
        let fits = n.len() >= a.len() + z.len() && n.starts_with(a) && n.ends_with(z) && !n.starts_with('.');
        if fits && e.file_type().is_ok_and(|t| t.is_dir() || t.is_symlink()) {
            names.push(key(&n));
        }
    }
    // As text: the binary has that order already, and another would add 10 KB to it.
    names.sort();
    names.iter().rev().filter_map(|n| Some(format!("{dir}/{}", n.split_once(' ')?.1))).collect()
}

/// `n` after what sorts it: rustup's `stable`, then versions, then the rest, whose numbers may be a date. The numbers each as
/// wide as the widest: 10 comes after 9, as it does not as text.
pub fn key(n: &str) -> String {
    let version = n.strip_prefix('v').unwrap_or(n).starts_with(|c: char| c.is_ascii_digit());
    let rank = if n.starts_with("stable") {
        "2"
    } else if version {
        "1"
    } else {
        "0"
    };
    let wide = n.split(|c: char| !c.is_ascii_digit()).filter(|d| !d.is_empty()).map(|d| format!("/{d:0>20}"));
    wide.fold(rank.to_owned(), |k, d| k + &d) + " " + n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_from_variables_and_versions() {
        let d = std::env::temp_dir().join(format!("lsinstalled-offpath-{}", std::process::id()));
        for v in ["node-9/bin", "node-22.3/bin", "node-22.10/bin", "node-x/lib", "other/bin", ".off/lib", "flat"] {
            fs::create_dir_all(d.join(v)).unwrap();
        }
        let root = d.to_str().unwrap().to_owned();
        let var = |k: &str| match k {
            "ROOT" => Some(format!("{root}/")),
            "HERE" => Some(".".into()),
            "TWO" => Some(format!("{root}/flat:{root}/node-9/bin")),
            "EMPTY" => Some(String::new()),
            _ => None,
        };
        let got = |p: &[&str]| -> Vec<String> {
            expand(p, var, &[format!("{root}/other/bin")]).iter().map(|p| p.replacen(&root, "", 1)).collect()
        };
        assert_eq!(got(&["$ROOT/node-*/bin"]), ["/node-22.10/bin", "/node-22.3/bin", "/node-9/bin"]);
        assert_eq!(got(&["$ROOT/flat", "$ROOT/gone", "$ROOT/*/lib"]), ["/flat", "/node-x/lib"]);
        assert_eq!(got(&["$ROOT/other/bin"]), [""; 0], "on PATH already");
        assert_eq!(got(&["$TWO"]), ["/flat", "/node-9/bin"], "GOPATH can have several");
        crate::sys::fs::remove_file(d.join("same")).ok();
        std::os::unix::fs::symlink("flat", d.join("same")).unwrap();
        assert_eq!(got(&["$ROOT/flat", "$ROOT/same"]), ["/flat"], "one directory by two names");
        fs::write(d.join("file"), "").unwrap();
        assert_eq!(got(&["$ROOT/f*"]), ["/flat"], "a file is no directory of a version");
        assert_eq!(got(&["$ROOT"]), [""], "a variable that is the directory");
        assert_eq!(got(&["$HERE/bin", "$EMPTY/bin", "$UNSET/bin", "$EMPTY", "$HERE"]), [""; 0]);
        assert_eq!(got(&["/", "/no-such/*/bin"]), [""; 0]);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn versions_before_dates_and_the_newest_first() {
        let sorted = |names: &[&str]| {
            let mut v: Vec<String> = names.iter().map(|n| key(n)).collect();
            v.sort();
            v.iter().rev().map(|k| k.split_once(' ').unwrap().1.to_owned()).collect::<Vec<_>>()
        };
        let rust = ["1.95.0-x86_64", "nightly-2021-03-01-x86_64", "stable-x86_64", "1.100.0-x86_64", "nightly-x86_64"];
        assert_eq!(
            sorted(&rust),
            ["stable-x86_64", "1.100.0-x86_64", "1.95.0-x86_64", "nightly-2021-03-01-x86_64", "nightly-x86_64"]
        );
        assert_eq!(
            sorted(&["graalpy-24.1.1", "3.9.18", "3.12", "3.12.1"]),
            ["3.12.1", "3.12", "3.9.18", "graalpy-24.1.1"]
        );
        assert_eq!(sorted(&["v22", "v22.10.1", "v9"]), ["v22.10.1", "v22", "v9"]);
    }

    #[test]
    fn every_place_is_absolute() {
        assert!(PLACES.iter().all(|p| p.starts_with(['/', '$']) && !p.ends_with('/') && !p.contains("//")));
    }
}
