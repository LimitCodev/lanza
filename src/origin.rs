//! Where a program comes from that no system package has: npm (also through pnpm, yarn and bun), pipx, uv, conda or mise.
//! Told by where its file is and what its manager wrote beside it, so nothing is run or cached. For a reader, in the note:
//! anyone can write such files in a directory of their own, and what they say is not what a system's package database says.

use crate::sys::prelude::*;
use crate::sys::{
    fs,
    io::{self, ErrorKind},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use crate::{
    agents::json,
    cache::try_bytes,
    cmds::{nowhere, told},
    out,
};

/// The most read of a file that names a package. conda lists in it each file of the package.
const MAX: u64 = 1 << 24;
/// The most read of a program to see whether it is a script of pnpm's; the real ones hold 1 to 6 KB.
const SCRIPT: u64 = 1 << 15;

/// In the place of an answer when a file that could have it is closed to this user.
pub const SHUT: &str = "what brought it is in files that this user cannot read";
/// Whether one was met since the last time it was asked.
static MET: AtomicBool = AtomicBool::new(false);

fn seen<T>(r: io::Result<T>) -> Option<T> {
    if r.as_ref().is_err_and(|e| e.kind() == ErrorKind::PermissionDenied) {
        MET.store(true, Ordering::Relaxed);
    }
    told(r)
}

fn shut() -> Option<String> {
    MET.swap(false, Ordering::Relaxed).then(|| SHUT.into())
}

/// For each of `paths`, programs of no system package, what brought it.
pub fn of(paths: &[&str]) -> Vec<Option<String>> {
    let real: Vec<String> = paths.iter().map(|p| resolved(p).unwrap_or_default()).collect();
    let one = |(p, r): (&&str, &String)| {
        MET.store(false, Ordering::Relaxed);
        let found = shim(p, r).or_else(|| npm(r)).or_else(|| npm(&started(r)?)).or_else(|| venv(r)).or_else(|| mise(r));
        match (found, shut()) {
            (Some(f), Some(s)) => Some(f + "; " + &s),
            (f, s) => f.or(s),
        }
    };
    let mut out: Vec<Option<String>> = paths.iter().zip(&real).map(one).collect();
    conda(&real, &mut out);
    out
}

fn resolved(p: &str) -> Option<String> {
    seen(fs::canonicalize(p))?.to_str().map(str::to_owned)
}

fn text(p: &str, max: u64) -> Option<String> {
    String::from_utf8(seen(try_bytes(Path::new(p), max))?).ok()
}

fn said(what: &str, name: &str, version: &str) -> String {
    let gap = if version.is_empty() { "" } else { " " };
    format!("{what} {}{gap}{}", out::name(name), out::name(version))
}

/// The texts under each of `names` in the JSON file `p`.
fn values<const N: usize>(p: &str, names: [&[&str]; N]) -> Option<[String; N]> {
    let all = json::json(&text(p, MAX)?)?;
    let of = |at: &[&str]| all.iter().find(|v| v.quoted && v.at == at).map(|v| v.text.clone()).unwrap_or_default();
    Some(names.map(of))
}

/// Every shim is a link to mise itself, which looks for the version when it starts.
fn shim(p: &str, real: &str) -> Option<String> {
    let dir = p.rsplit_once('/')?.0;
    (dir.ends_with("/shims") && real.ends_with("/mise"))
        .then(|| "shim of mise: the version depends on the directory it is run in".into())
}

/// `<anywhere>/node_modules/typescript/bin/tsc`, or `node_modules/@biomejs/biome/bin/biome`. Of several, the innermost.
fn npm(real: &str) -> Option<String> {
    let (_, rest) = real.rsplit_once("/node_modules/")?;
    let names = if rest.starts_with('@') { 2 } else { 1 };
    let file = rest.match_indices('/').nth(names - 1)?.0;
    let dir = &real[..real.len() - rest.len() + file];
    let [name, version] = values(&format!("{dir}/package.json"), [&["name"], &["version"]])?;
    (!name.is_empty()).then(|| said("npm package", &name, &version))
}

/// The file that a script of pnpm's starts: pnpm makes these where npm makes links. The newer ones end with its path.
fn started(real: &str) -> Option<String> {
    let t = text(real, SCRIPT).filter(|t| t.starts_with("#!/bin/sh"))?;
    if let Some((_, p)) = t.rsplit_once("\n# cmd-shim-target=") {
        return resolved(p.lines().next()?);
    }
    let mut quoted = t.split("\"$basedir/").skip(1).filter_map(|q| Some(q.split_once('"')?.0));
    let p = quoted.find(|q| q.contains("node_modules/"))?;
    resolved(&format!("{}/{p}", real.rsplit_once('/')?.0))
}

/// `<venv>/bin/black`: pipx and uv give each tool an environment, and leave in it a file of their own.
fn venv(real: &str) -> Option<String> {
    let (dir, _) = real.rsplit_once("/bin/")?;
    let told = [&["main_package", "package"][..], &["main_package", "package_version"]];
    if let Some([name, version]) = values(&format!("{dir}/pipx_metadata.json"), told) {
        return (!name.is_empty()).then(|| said("pipx package", &name, &version));
    }
    seen(fs::metadata(format!("{dir}/uv-receipt.toml"))).filter(fs::Metadata::is_file)?;
    let name = dir.rsplit('/').next()?;
    // `lib/python3.12/site-packages/ruff-0.17.8.dist-info`, with `_` for each `-` of the name.
    let start = format!("{}-", name.replace('-', "_"));
    let packages = list(&format!("{dir}/lib")).into_iter().filter(|n| n.starts_with("python"));
    let mut files = packages.flat_map(|p| list(&format!("{dir}/lib/{p}/site-packages")));
    let version = files.find_map(|f| Some(f.strip_prefix(&start)?.strip_suffix(".dist-info")?.to_owned()));
    Some(said("uv tool", name, &version.unwrap_or_default()))
}

/// `~/.local/share/mise/installs/node/22.24.0/bin/node`; `22` and `latest` are links to that.
fn mise(real: &str) -> Option<String> {
    let mut parts = real.split_once("/mise/installs/")?.1.split('/');
    let (tool, version) = (parts.next()?, parts.next()?);
    parts.next()?;
    Some(said("mise tool", tool, version))
}

/// `<environment>/bin/x`, listed in `<environment>/conda-meta/<name>-<version>-<build>.json` with the other files of its
/// package. Which one can only be told by reading them: once for each environment, for all of the programs asked.
fn conda(real: &[String], out: &mut [Option<String>]) {
    MET.store(false, Ordering::Relaxed);
    let mut open: Vec<(&str, String, usize)> = Vec::new();
    for (i, r) in real.iter().enumerate().filter(|(i, _)| out[*i].is_none()) {
        open.extend(r.rsplit_once("/bin/").map(|(dir, file)| (dir, format!("\"bin/{file}\""), i)));
    }
    while let Some(&(dir, ..)) = open.first() {
        for f in list(&format!("{dir}/conda-meta")) {
            let Some((name, version)) = f.strip_suffix(".json").and_then(of_conda) else { continue };
            if !open.iter().any(|o| o.0 == dir) {
                break;
            }
            let Some(t) = text(&format!("{dir}/conda-meta/{f}"), MAX) else { continue };
            open.retain(|(d, file, i)| {
                let has = *d == dir && t.contains(&file[..]);
                if has {
                    out[*i] = Some(said("conda package", name, version));
                }
                !has
            });
        }
        let unread = shut();
        for o in open.iter().filter(|o| o.0 == dir) {
            out[o.2].clone_from(&unread);
        }
        open.retain(|o| o.0 != dir);
    }
}

/// The name and the version in `python-dateutil-2.9.0-pyhd8ed1ab_0`: only the name can have a `-`.
fn of_conda(file: &str) -> Option<(&str, &str)> {
    file.rsplit_once('-')?.0.rsplit_once('-')
}

/// In order: a copy of the directory may give them in another, and the first that fits is the answer.
fn list(dir: &str) -> Vec<String> {
    let names = seen(fs::read_dir(dir)).into_iter().flatten().filter_map(told);
    let mut names: Vec<String> = names.filter_map(|e| e.file_name().into_string().ok()).collect();
    names.sort_unstable();
    names
}

#[cfg(test)]
mod tests;
