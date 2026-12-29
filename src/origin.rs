//! Where a program comes from that no system package has: npm (also through pnpm, yarn and bun), pipx, uv, conda, mise,
//! cargo or, of a Python package, pip and its like.
//! Told by where its file is and what its manager wrote beside it, so nothing is run or cached. For a reader, in the note:
//! anyone can write such files in a directory of their own, and what they say is not what a system's package database says.

use crate::sys::prelude::*;
use crate::sys::{fs, path::Path};
use crate::{agents::json, cache::try_bytes, out};

/// The most read of a file that names a package. conda lists in it each file of the package.
const MAX: u64 = 1 << 24;
/// The most read of a program to see whether it is a script of pnpm's; the real ones hold 1 to 6 KB.
const SCRIPT: u64 = 1 << 15;

/// For each of `paths`, programs of no system package, what brought it.
pub fn of(paths: &[&str]) -> Vec<Option<String>> {
    let real: Vec<String> = paths.iter().map(|p| resolved(p).unwrap_or_default()).collect();
    let one = |(p, r): (&&str, &String)| {
        shim(p, r).or_else(|| npm(r)).or_else(|| npm(&started(r)?)).or_else(|| venv(r)).or_else(|| cargo(r))
    };
    let mut out: Vec<Option<String>> = paths.iter().zip(&real).map(one).collect();
    // Before those whose Python it may be: what pip puts in it is of neither.
    python(&real, &mut out);
    conda(&real, &mut out);
    for (o, r) in out.iter_mut().zip(&real).filter(|(o, _)| o.is_none()) {
        *o = mise(r);
    }
    out
}

fn resolved(p: &str) -> Option<String> {
    fs::canonicalize(p).ok()?.to_str().map(str::to_owned)
}

fn text(p: &str, max: u64) -> Option<String> {
    String::from_utf8(try_bytes(Path::new(p), max).ok()?).ok()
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
    fs::metadata(format!("{dir}/uv-receipt.toml")).ok().filter(fs::Metadata::is_file)?;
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

/// `~/.cargo/bin/rg`, of a line of `~/.cargo/.crates.toml`: `"ripgrep 15.1.0 (registry+https://...)" = ["rg"]`.
fn cargo(real: &str) -> Option<String> {
    let (dir, file) = real.rsplit_once("/bin/")?;
    let t = text(&format!("{dir}/.crates.toml"), MAX)?;
    let file = format!("\"{file}\"");
    // Of several programs, each has a line of its own after the one with the package.
    let mut of = "";
    t.lines().find(|l| {
        let files = l.strip_prefix('"').and_then(|l| l.split_once("\" = [")).map_or(*l, |(package, files)| {
            of = package;
            files
        });
        files.split([',', ']']).any(|f| f.trim() == file)
    })?;
    let mut words = of.split(' ');
    Some(said("cargo package", words.next()?, words.next()?))
}

/// `<prefix>/bin/httpx`, which the `RECORD` of a package in `<prefix>/lib/python3.14/site-packages` lists with its size. Of a program that
/// was written again since, or that two versions of Python have in different versions, nothing is said.
fn python(real: &[String], out: &mut [Option<String>]) {
    let mut open: Vec<(&str, &str, usize)> = Vec::new();
    for (i, r) in real.iter().enumerate().filter(|(i, _)| out[*i].is_none()) {
        open.extend(r.rsplit_once("/bin/").map(|(dir, file)| (dir, file, i)));
    }
    let mut dirs: Vec<&str> = open.iter().map(|o| o.0).collect();
    dirs.sort_unstable();
    dirs.dedup();
    for dir in dirs {
        // One is a link to the other in a venv.
        let mut libs: Vec<String> = ["lib", "lib64"].iter().filter_map(|l| resolved(&format!("{dir}/{l}"))).collect();
        libs.dedup();
        let pythons = libs.into_iter().flat_map(|l| list(&l).into_iter().map(move |p| format!("{l}/{p}")));
        let sites = pythons.filter(|p| p.rsplit('/').next().is_some_and(|p| p.starts_with("python")));
        let mut found: Vec<(usize, String)> = Vec::new();
        for site in sites.flat_map(|p| ["site-packages", "dist-packages"].map(|s| format!("{p}/{s}"))) {
            for d in list(&site).into_iter().filter(|d| d.ends_with(".dist-info")) {
                let Some(t) = text(&format!("{site}/{d}/RECORD"), MAX) else { continue };
                // `../../../bin/httpx,sha256=...,232`: few lines of the thousands that there can be.
                let mut own: Vec<usize> = Vec::new();
                for l in t.lines().filter_map(|l| l.strip_prefix("../../../bin/")) {
                    let mut fields = l.split(',');
                    let (name, size) = (fields.next(), fields.nth(1).and_then(|n| n.trim().parse().ok()));
                    let same = |i: usize| size.is_some() && fs::metadata(&real[i]).ok().map(|m| m.len()) == size;
                    // Each once: a list may have one line a million times.
                    let new = |i: usize| !own.contains(&i) && same(i);
                    let more: Vec<usize> =
                        open.iter().filter(|o| o.0 == dir && Some(o.1) == name && new(o.2)).map(|o| o.2).collect();
                    own.extend(more);
                }
                // conda leaves a `RECORD` too, and has the version in its own list.
                let conda = || text(&format!("{site}/{d}/INSTALLER"), 64).is_some_and(|t| t.trim() == "conda");
                if !own.is_empty()
                    && !conda()
                    && let Some(s) = described(&format!("{site}/{d}/METADATA"))
                {
                    found.extend(own.into_iter().map(|i| (i, s.clone())));
                }
            }
        }
        for &(.., i) in open.iter().filter(|o| o.0 == dir) {
            let mut of = found.iter().filter(|f| f.0 == i).map(|f| &f.1);
            out[i] = of.next().filter(|first| of.all(|o| o == *first)).cloned();
        }
    }
}

/// The name and version that a Python package gives itself, in lines as those of a mail.
fn described(p: &str) -> Option<String> {
    let t = text(p, MAX)?;
    let field = |k: &str| t.lines().take_while(|l| !l.is_empty()).find_map(|l| l.strip_prefix(k)).map(str::trim);
    Some(said("Python package", field("Name:")?, field("Version:")?))
}

/// `<environment>/bin/x`, listed in `<environment>/conda-meta/<name>-<version>-<build>.json` with the other files of its
/// package. Which one can only be told by reading them: once for each environment, for all of the programs asked.
fn conda(real: &[String], out: &mut [Option<String>]) {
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
        open.retain(|o| o.0 != dir);
    }
}

/// The name and the version in `python-dateutil-2.9.0-pyhd8ed1ab_0`: only the name can have a `-`.
fn of_conda(file: &str) -> Option<(&str, &str)> {
    file.rsplit_once('-')?.0.rsplit_once('-')
}

fn list(dir: &str) -> Vec<String> {
    let names = fs::read_dir(dir).into_iter().flatten().flatten();
    names.filter_map(|e| e.file_name().into_string().ok()).collect()
}

#[cfg(test)]
mod tests;
