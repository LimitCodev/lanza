//! Tests of where programs come from, on trees laid out as each manager was seen to do in December 2026.

use super::*;
use std::os::unix::fs::symlink;

struct Tree(std::path::PathBuf);

impl Tree {
    fn new(name: &str, files: &[(&str, &str)], links: &[(&str, &str)]) -> Self {
        let tmp = std::fs::canonicalize(std::env::temp_dir()).unwrap();
        let d = tmp.join(format!("lsinstalled-origin-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let at = |p: &str| {
            let p = d.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            p
        };
        for (p, t) in files {
            std::fs::write(at(p), t.replace("ROOT", d.to_str().unwrap())).unwrap();
        }
        for (p, to) in links {
            symlink(to, at(p)).unwrap();
        }
        Tree(d)
    }

    fn of<const N: usize>(&self, paths: [&str; N]) -> [String; N] {
        let paths = paths.map(|p| self.0.join(p).to_str().unwrap().to_owned());
        let got = of(&paths.each_ref().map(|p| &p[..]));
        assert_eq!(got.len(), N);
        let mut got = got.into_iter();
        [(); N].map(|()| got.next().unwrap().unwrap_or("-".into()))
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn npm_and_those_that_install_from_it() {
    let t = Tree::new(
        "npm",
        &[
            ("lib/node_modules/typescript/package.json", r#"{"name":"typescript","version":"7.1.2","x":{"name":"y"}}"#),
            ("lib/node_modules/typescript/bin/tsc", ""),
            ("lib/node_modules/@biomejs/biome/package.json", r#"{"version":"2.0.0","name":"@biomejs/biome"}"#),
            ("lib/node_modules/@biomejs/biome/bin/biome", ""),
            ("lib/node_modules/outer/package.json", r#"{"name":"outer","version":"1"}"#),
            ("lib/node_modules/outer/node_modules/inner/package.json", r#"{"name":"inner","version":"2"}"#),
            ("lib/node_modules/outer/node_modules/inner/cli.js", ""),
            ("lib/node_modules/bare/cli.js", ""),
            ("lib/node_modules/odd/package.json", r#"{"name":"a; b","version":"1"}"#),
            ("lib/node_modules/odd/cli.js", ""),
            ("lib/node_modules/loose", ""),
            ("pnpm/new", "#!/bin/sh\nexec node\n# cmd-shim-target=ROOT/lib/node_modules/typescript/bin/tsc\n"),
            (
                "pnpm/old",
                "#!/bin/sh\nif [ -x \"$basedir/node\" ]; then\n  exec \"$basedir/node\"  \"$basedir/../lib/node_modules/typescript/bin/tsc\" \"$@\"\nfi\n",
            ),
            ("pnpm/other", "#!/bin/sh\nexec \"$basedir/node\"\n"),
        ],
        &[
            ("bin/tsc", "../lib/node_modules/typescript/bin/tsc"),
            ("bin/biome", "../lib/node_modules/@biomejs/biome/bin/biome"),
            ("bin/inner", "../lib/node_modules/outer/node_modules/inner/cli.js"),
        ],
    );
    let ts = "npm package typescript 7.1.2";
    assert_eq!(t.of(["bin/tsc", "bin/biome"]), [ts, "npm package @biomejs/biome 2.0.0"]);
    assert_eq!(t.of(["bin/inner"]), ["npm package inner 2"], "the innermost");
    assert_eq!(t.of(["pnpm/new", "pnpm/old", "pnpm/other"]), [ts, ts, "-"]);
    assert_eq!(t.of(["lib/node_modules/bare/cli.js", "lib/node_modules/loose", "gone"]), ["-"; 3]);
    let odd = t.of(["lib/node_modules/odd/cli.js"]);
    assert_eq!(odd, [format!("npm package {} 1", out::name("a; b"))], "cannot pass for another part of the note");
    assert_ne!(out::name("a; b"), "a; b");
}

#[test]
fn environments_of_pipx_and_uv() {
    let site = "uv/tools/my-tool/lib/python3.12/site-packages";
    let t = Tree::new(
        "venv",
        &[
            (
                "pipx/venvs/black@24/pipx_metadata.json",
                r#"{"main_package":{"package":"black","package_version":"24.1"}}"#,
            ),
            ("pipx/venvs/black@24/bin/black", ""),
            ("uv/tools/my-tool/uv-receipt.toml", "[tool]"),
            ("uv/tools/my-tool/bin/mine", ""),
            (&format!("{site}/my_tool_extra-9.dist-info/METADATA"), ""),
            (&format!("{site}/my_tool-0.17.8.dist-info/METADATA"), ""),
            ("uv/tools/empty/uv-receipt.toml", ""),
            ("uv/tools/empty/bin/x", ""),
            ("venv/pyvenv.cfg", ""),
            ("venv/bin/x", ""),
        ],
        &[("bin/black", "../pipx/venvs/black@24/bin/black"), ("bin/mine", "../uv/tools/my-tool/bin/mine")],
    );
    let got = t.of(["bin/black", "bin/mine", "uv/tools/empty/bin/x", "venv/bin/x"]);
    assert_eq!(got, ["pipx package black 24.1", "uv tool my-tool 0.17.8", "uv tool empty", "-"]);
}

#[test]
fn mise_tools_and_shims() {
    let t = Tree::new(
        "mise",
        &[
            ("mise/installs/node/22.24.0/bin/node", ""),
            ("mise/installs/loose/x", ""),
            ("bin/mise", ""),
            ("bin/tool", ""),
        ],
        &[
            ("mise/installs/node/22", "./22.24.0"),
            ("mise/shims/node", "../../bin/mise"),
            ("mise/shims/tool", "../../bin/tool"),
            ("bin/m", "mise"),
        ],
    );
    let shim = "shim of mise: the version depends on the directory it is run in";
    assert_eq!(t.of(["mise/installs/node/22/bin/node", "mise/shims/node"]), ["mise tool node 22.24.0", shim]);
    assert_eq!(t.of(["mise/shims/tool", "bin/m", "mise/installs/loose/x"]), ["-"; 3]);
}

#[test]
fn conda_environments_each_with_its_own_packages() {
    let python = r#"{"files": ["bin/python3", "bin/python3.14"], "name": "python"}"#;
    let t = Tree::new(
        "conda",
        &[
            ("conda/conda-meta/history", "\"bin/pip\""),
            ("conda/conda-meta/python-3.14.10-h_100_cp314.json", python),
            ("conda/conda-meta/python-dateutil-2.9.0-py_0.json", r#"{"files": ["bin/date"]}"#),
            ("conda/bin/python3.14", ""),
            ("conda/bin/date", ""),
            ("conda/bin/pip", ""),
            ("conda/envs/e/conda-meta/python-3.9-h_0.json", r#"{"files": ["bin/python3.14"]}"#),
            ("conda/envs/e/bin/python3.14", ""),
        ],
        &[("conda/bin/python3", "python3.14")],
    );
    let got = t.of(["conda/bin/python3", "conda/envs/e/bin/python3.14", "conda/bin/pip", "conda/bin/date"]);
    let want = ["conda package python 3.14.10", "conda package python 3.9", "-", "conda package python-dateutil 2.9.0"];
    assert_eq!(got, want);
}

#[test]
fn programs_of_cargo() {
    let list = "[v1]\n\"fd-find 10.4.0 (registry+https://github.com/rust-lang/crates.io-index)\" = [\"fd\"]\n\
                \"tools 0.1.0 (path+file:///home/me/tools)\" = [\n    \"one\",\n    \"two\",\n]\n\"broken";
    let files = [("c/.crates.toml", list), ("c/bin/fd", ""), ("c/bin/two", ""), ("c/bin/cargo", ""), ("d/bin/fd", "")];
    let t = Tree::new("cargo", &files, &[]);
    let got = t.of(["c/bin/fd", "c/bin/two", "c/bin/cargo", "d/bin/fd"]);
    assert_eq!(got, ["cargo package fd-find 10.4.0", "cargo package tools 0.1.0", "-", "-"]);
}

#[test]
fn programs_of_python_packages() {
    let meta = |n: &str, v: &str| format!("Metadata-Version: 2.4\nName: {n}\nVersion: {v}\n\nName: text\n");
    let (new, old, other) = (meta("pre-commit", "4.1"), meta("pre-commit", "3.0"), meta("httpx", "0.28.1"));
    let site = |v: &str, d: &str, f: &str| format!("p/lib/python{v}/site-packages/{d}.dist-info/{f}");
    let files = [
        (site("3.14", "pre_commit-4.1", "METADATA"), &new[..]),
        (
            site("3.14", "pre_commit-4.1", "RECORD"),
            "x.py,,\n../../../bin/pre-commit,sha256=a,5\n../../../bin/both,sha256=a,5\n",
        ),
        (site("3.9", "pre_commit-3.0", "METADATA"), &old),
        (site("3.9", "pre_commit-3.0", "RECORD"), "../../../bin/both,sha256=b,5\n../../../bin/pre-commit,sha256=b,7\n"),
        (site("3.14", "httpx-0.28.1", "METADATA"), &other),
        (
            site("3.14", "httpx-0.28.1", "RECORD"),
            "../../../bin/httpx,sha256=a,5\r\n../../../bin/edited,sha256=a,5\n../../../bin/unsized,,\n",
        ),
        (site("3.14", "none-1", "RECORD"), "../../../bin/bare,sha256=a,5\n"),
        ("p/bin/pre-commit".into(), "12345"),
        ("p/bin/both".into(), "12345"),
        ("p/bin/httpx".into(), "12345"),
        ("p/bin/edited".into(), "123456"),
        ("p/bin/unsized".into(), ""),
        ("p/bin/bare".into(), "12345"),
        ("q/bin/httpx".into(), "12345"),
    ];
    let t = Tree::new(
        "python",
        &files.each_ref().map(|(p, t)| (&p[..], *t)),
        &[("p/lib64", "lib"), ("q/bin/h", "../../p/bin/httpx")],
    );
    let got = t.of(["p/bin/pre-commit", "p/bin/httpx", "q/bin/h"]);
    assert_eq!(got, ["Python package pre-commit 4.1", "Python package httpx 0.28.1", "Python package httpx 0.28.1"]);
    let in_others = [
        ("mise/installs/python/3.12/lib/python3.12/site-packages/x-1.dist-info/RECORD", "../../../bin/x,sha256=a,1\n"),
        ("mise/installs/python/3.12/lib/python3.12/site-packages/x-1.dist-info/METADATA", "Name: x\nVersion: 1\n"),
        ("mise/installs/python/3.12/bin/x", "1"),
        ("mise/installs/python/3.12/bin/python", "1"),
        ("c/lib/python3.12/site-packages/tqdm-4.60.dist-info/RECORD", "../../../bin/tqdm,sha256=a,1\n"),
        ("c/lib/python3.12/site-packages/tqdm-4.60.dist-info/METADATA", "Name: tqdm\nVersion: 4.60\n"),
        ("c/lib/python3.12/site-packages/tqdm-4.60.dist-info/INSTALLER", "pip\n"),
        ("c/lib/python3.12/site-packages/wheel-1.dist-info/RECORD", "../../../bin/wheel,sha256=a,1\n"),
        ("c/lib/python3.12/site-packages/wheel-1.dist-info/METADATA", "Name: wheel\nVersion: 1\n"),
        ("c/lib/python3.12/site-packages/wheel-1.dist-info/INSTALLER", "conda\n"),
        ("c/conda-meta/tqdm-4.70-py_0.json", r#"{"files": ["bin/tqdm"]}"#),
        ("c/conda-meta/wheel-1-py_0.json", r#"{"files": ["bin/wheel"]}"#),
        ("c/bin/tqdm", "1"),
        ("c/bin/wheel", "1"),
    ];
    let o = Tree::new("python-in", &in_others, &[]);
    let mise = "mise/installs/python/3.12/bin";
    assert_eq!(
        o.of([&format!("{mise}/x")[..], &format!("{mise}/python")]),
        ["Python package x 1", "mise tool python 3.12"]
    );
    assert_eq!(o.of(["c/bin/tqdm", "c/bin/wheel"]), ["Python package tqdm 4.60", "conda package wheel 1"]);
    assert_eq!(t.of(["p/bin/both", "p/bin/edited", "p/bin/unsized", "p/bin/bare", "q/bin/httpx"]), ["-"; 5]);
}
