# Working on lanza

Rules for any change, by a person or an AI agent. lanza exists to be the fastest, leanest launcher there is; a change
that makes it slower, bigger or less correct without a measured reason does not go in.

## Before a commit

`scripts/check.sh` must end with `all checks passed`: rustfmt, clippy with `-D warnings` (pedantic, see the allows
and their reasons in `Cargo.toml`), every test, the release build, shellcheck, the app list against GLib, cargo-deny
and the e2e tests on Xvfb. Where the host lacks Xvfb or shellcheck it uses the container in `lab/`. A step reported
as skipped has not passed.

## Code

- Every source file under 300 lines, starting with a `//!` comment that says what it is for.
- `unsafe` is denied crate-wide. The three exceptions (`Canvas::bytes`, `font::map`, the `no_mangle` C `main`) carry
  a `SAFETY` comment; a new one needs the same and a measured reason.
- No new dependency for what a few lines do. `cargo deny check` allows MIT and Apache-2.0 only, one version of each
  crate, crates.io only.
- Comments, identifiers and docs in English. Text the user reads goes through `src/msg.rs`, in English and Spanish.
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
  `LANZA_GOLDEN=update cargo test --release --test golden`, after looking at the new PNG.
- A test that never failed proves nothing: break the code on purpose once and watch the test fail.
- `lanza query` is read by agents. Its columns and fields are documented in `docs/query.md`; renaming, removing or
  reordering one is a breaking change.

## Git

Commits in the author's name. Nobody merges, force-pushes or creates the remote without the maintainer's say.

## Using lanza from an agent

To learn whether something is installed on this machine, and how to run it, call `lanza query <name>`: one tab-separated line per match, exact names
first, with the path, package and version. Check the `exact` column before concluding. Details in `docs/query.md`.
