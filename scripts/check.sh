#!/bin/bash
# Everything that must pass before a commit: format, lints, tests, the release build, the bench tools, the app list
# against GLib, cargo-deny and the X end-to-end tests. Tools that are missing are reported as skipped, not passed.
set -euo pipefail
cd "$(dirname "$0")/.."
step() { printf '\n== %s\n' "$1"; }
skip() { echo "skipped: $1"; }
nice="nice -n 19 ionice -c3"

step "rustfmt"; cargo fmt --check
step "clippy";  $nice cargo clippy --release --all-targets -- -D warnings
step "tests";   $nice cargo test --release
step "build";   $nice cargo build --release
step "scripts"; for f in scripts/*.sh bench/*.sh tests/*.sh; do bash -n "$f"; done
if command -v shellcheck > /dev/null; then shellcheck -S warning scripts/*.sh bench/*.sh tests/*.sh; else skip "shellcheck"; fi
step "medir.c"; cc -O2 -Wall -Wextra -Werror -o target/medir bench/medir.c -lX11 -lXdamage
step "apps vs GLib"
if python3 -c 'import gi' 2> /dev/null; then scripts/apps-vs-glib.sh; else skip "PyGObject"; fi
step "cargo deny"
if cargo deny --version > /dev/null 2>&1; then cargo deny check; else skip "cargo-deny"; fi
step "e2e"; tests/e2e.sh
printf '\nall checks passed\n'
