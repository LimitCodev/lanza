# Working on lsinstalled and lanza

Rules for any change, by a person or an AI agent. Two packages: `lsinstalled` (the root), the command and library that
say what is installed on a machine, and `lanza/`, a launcher for X11 and Wayland built on it. `lsinstalled` exists to be right first and
fast second, and never pulls in X11 or fonts; `lanza`, to be the fastest, leanest launcher there is. A change that makes
either slower, bigger or less correct without a measured reason does not go in.

## Before a commit

`scripts/check.sh` must end with `all checks passed`: rustfmt, clippy with `-D warnings` (pedantic, see the allows
and their reasons in `Cargo.toml`), every test, the release build, shellcheck, the app list against GLib, cargo-deny
and the e2e tests on Xvfb and Sway. Where the host lacks Xvfb, Sway or shellcheck it uses the container in `lab/`. A step reported
as skipped has not passed.

## Code

- Every source file under 300 lines, starting with a `//!` comment that says what it is for.
- `unsafe` is denied crate-wide. The exceptions (`Canvas::bytes`, `face::map`, the `no_mangle` C `main` of each binary, the
  processor's SHA-256 in `src/audit/digest/sha256.rs`, and the layer in place of std and libc in `src/sys/`) carry a `SAFETY` comment; a new one needs the same and a measured reason.
- The modules of `lsinstalled` say `crate::sys`, never `std`: the command is built without std on `x86_64` and `aarch64`
  ([docs/no-libc.md](docs/no-libc.md)). What `sys` lacks is added there, with a test that compares it with std.
- No new dependency for what a few lines do. `cargo deny check` allows MIT and Apache-2.0 only, one version of each
  crate, crates.io only.
- Comments, identifiers and docs in English. The launcher's own text goes through
  `lanza/src/msg.rs`, in English and Spanish; `lsinstalled` speaks English only.
- Builds and tests run under `nice -n 19 ionice -c3`: they share the machine they measure.

## Speed

- Measure before and after. "Faster" without numbers is a guess. Use `bench/startup.sh`, `bench/keys.sh`,
  `bench/vs-terminal.sh` and `LANZA_TRACE=1`, compare against the binary before the change in alternating rounds,
  and put the numbers in the commit message and in `docs/measurements.md`.
- Nothing runs at rest: no timers, no polling, no thread or process left behind after a pick.
- A cache must never show something stale: stamp everything it was built from, write it atomically, and test each kind
  of invalidation. See `docs/caches.md`.

## Correctness

- The golden frames in `lanza/tests/golden/` must stay byte-identical. A change meant to look different updates them with
  `LANZA_GOLDEN=update cargo test --release -p lanza --test golden`, after looking at the new PNG.
- A test that never failed proves nothing: break the code on purpose once and watch the test fail. See `docs/testing.md`.
- `lsinstalled` is read by agents. Its columns, kinds and exit codes are documented in `docs/lsinstalled.md`; renaming,
  removing or reordering one is a breaking change. A new mode is an option, never a bare word: any word is a name.
- `lsinstalled` never runs a program it describes and never opens the network.

## Git

Commits in the author's name, and in nobody else's: no `Co-Authored-By`, "Generated with" or other credit to an AI tool, in commits,
pull requests, comments or docs. All of it in English, as the code is. Nobody merges, force-pushes or creates the remote without the maintainer's say.

## Using it from an agent

To learn whether programs, apps or packages are installed on this machine, run `lsinstalled NAME...`: one line per name,
with its path, package and version. `missing` and `noexec` in the `kind` column mean it cannot be used. Details in
`docs/lsinstalled.md`.
