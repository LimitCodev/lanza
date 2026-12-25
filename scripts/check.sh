#!/bin/bash
# Everything that must pass before a commit: format, lints, tests, the release build, `lanza query`'s command line,
# the bench tools, the app list against GLib, cargo-deny and the X end-to-end tests. Shellcheck and Xvfb run in the
# lab container (lab/run.sh) when the host lacks them and podman is there. Tools that are missing anyway are reported
# as skipped, not passed.
set -euo pipefail
cd "$(dirname "$0")/.."
step() { printf '\n== %s\n' "$1"; }
skip() { echo "skipped: $1"; }
nice="nice -n 19 ionice -c3"
# Runs "$@" on the host if it has the tool $1, else in the lab, else reports it skipped.
host_or_lab() {
    if command -v "$1" > /dev/null; then "$@"; elif command -v podman > /dev/null; then lab/run.sh "$@"; else skip "$1"; fi
}
export PATH="$PATH:$HOME/.cargo/bin"

step "rustfmt"; cargo fmt --check
step "clippy";  $nice cargo clippy --release --all-targets -- -D warnings
step "tests";   $nice cargo test --release
step "build";   $nice cargo build --release
step "query";   tests/query.sh
step "scripts"; for f in scripts/*.sh bench/*.sh tests/*.sh; do bash -n "$f"; done
host_or_lab shellcheck -S style scripts/*.sh bench/*.sh tests/*.sh lab/*.sh
step "bench tools"
cc -O2 -Wall -Wextra -Werror -o target/measure bench/measure.c -lX11 -lXdamage
cc -O2 -Wall -Wextra -Werror -o target/enter bench/enter.c -lX11 -lXtst
step "apps vs GLib"
if python3 -c 'import gi' 2> /dev/null; then scripts/apps-vs-glib.sh; else skip "PyGObject"; fi
step "cargo deny"
if cargo deny --version > /dev/null 2>&1; then cargo deny check; else skip "cargo-deny"; fi
step "e2e"
if command -v Xvfb > /dev/null || ! command -v podman > /dev/null; then tests/e2e.sh; else lab/run.sh; fi
printf '\nall checks passed\n'
