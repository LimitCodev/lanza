#!/bin/bash
# Everything that must pass before a commit: format, lints, tests, the release build, the command line of `lsinstalled`,
# the bench tools, the app list against GLib, cargo-deny and the X end-to-end tests. Shellcheck and Xvfb run in the
# lab container (lab/run.sh) when the host lacks them and podman is there. Tools that are missing anyway are reported
# as skipped, not passed. All of it is three parts, which CI runs on a machine each: base, command and audit. `std` is
# lsinstalled as processors other than x86_64 and aarch64 get it, built on std. `arches` leaves in target/arches-PROCESSOR what must be
# the same on both of those: CI compares the two. `distros` compares its answers with the package manager
# of each distribution, whose images it downloads.
# Usage: scripts/check.sh [base|command|audit|std|arches|distros]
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
# As the runners of GitHub start everything: a test that needs the signal must ask for it, here too.
trap '' PIPE

build() { step "build"; $nice cargo build --locked --release "$@"; }
base() {
    step "rustfmt"; cargo fmt --all --check
    step "clippy";  $nice cargo clippy --locked --release --all-targets -- -D warnings
    step "tests";   $nice cargo test --locked --release
    # Without the optimizations a sum that does not fit ends the test, in place of giving another number.
    step "tests with overflow checks"; $nice cargo test --locked -p lsinstalled --lib
    step "files under 300 lines"
    if git ls-files '*.rs' | xargs wc -l | awk '$2 != "total" && $1 >= 300 { print; bad = 1 } END { exit !bad }'; then exit 1; fi
    build
    step "cli";     tests/cli.sh; tests/state.sh
    step "no X11 in lsinstalled"
    if cargo tree -p lsinstalled -e normal --prefix none | grep -E '^(x11rb|ab_glyph)'; then exit 1; fi
    step "scripts"; for f in scripts/*.sh bench/*.sh tests/*.sh lanza/tests/*.sh; do bash -n "$f"; done
    host_or_lab shellcheck -S style scripts/*.sh bench/*.sh tests/*.sh lanza/tests/*.sh lab/*.sh
    step "bench tools"
    cc -O2 -Wall -Wextra -Werror -o target/measure bench/measure.c -lX11 -lXdamage
    cc -O2 -Wall -Wextra -Werror -o target/enter bench/enter.c -lX11 -lXtst
    cc -O2 -Wall -Wextra -Werror -o target/cost bench/cost.c
    step "apps vs GLib"
    if python3 -c 'import gi' 2> /dev/null; then scripts/apps-vs-glib.sh; else skip "PyGObject"; fi
    step "cargo deny"
    if cargo deny --version > /dev/null 2>&1; then cargo deny --workspace check; else skip "cargo-deny"; fi
    step "e2e"
    if command -v Xvfb > /dev/null || ! command -v podman > /dev/null; then lanza/tests/e2e.sh; else lab/run.sh; fi
    step "e2e on Wayland"
    if command -v sway > /dev/null; then lanza/tests/wayland.sh
    elif command -v podman > /dev/null; then lab/run.sh lanza/tests/wayland.sh; else skip "sway"; fi
    step "keymaps vs libxkbcommon"
    build -p lanza --example keytext
    if command -v xkbcli > /dev/null; then lanza/tests/keymaps.sh target/release/examples/keytext 5; else skip "xkbcli"; fi
}
command_() {
    build -p lsinstalled
    step "twins";   $nice tests/twins.sh
    step "contract"
    if command -v strace > /dev/null; then tests/contract.sh; else skip "strace"; fi
    step "root"
    if command -v strace > /dev/null; then tests/root.sh; else skip "strace"; fi
    # As `cargo install` and the distributions build it, without .cargo/config.toml.
    step "contract, built with other flags"
    RUSTFLAGS="-C force-frame-pointers=yes" $nice cargo build --locked --release -p lsinstalled --target-dir target/packager
    if command -v strace > /dev/null; then tests/contract.sh target/packager/release/lsinstalled; else skip "strace"; fi
    step "noise"; $nice python3 tests/noise.py target/release/lsinstalled 40
    # Told, not judged: another program on the machine would fail it. The second of each pair is on std, which has no --root.
    step "times"
    cc -O2 -Wall -Wextra -Werror -o target/cost bench/cost.c
    local ask runs=() caches
    caches=$(mktemp -d)
    for ask in --version sh "sh ls cat env awk sed grep find" nosuch --all; do
        runs+=("XDG_CACHE_HOME=$caches/bare target/release/lsinstalled $ask" "XDG_CACHE_HOME=$caches/std target/twin/release/lsinstalled $ask")
    done
    target/cost 500 "${runs[@]}"
    target/cost 50 "target/release/lsinstalled --root / sh" "target/release/lsinstalled --root / --all"
    rm -rf "$caches"
}
audit() {
    build -p lsinstalled
    step "audit"
    if command -v strace > /dev/null; then tests/audit.sh; else skip "strace"; fi
}
std() {
    export LSINSTALLED_STD=1 CARGO_TARGET_DIR=target/std
    step "tests on std"; $nice cargo test --locked --release -p lsinstalled
    $nice cargo test --locked --release -p lsinstalled --lib how_fast -- --ignored
    build -p lsinstalled
    bin=target/std/release/lsinstalled
    step "cli";      tests/cli.sh $bin; tests/state.sh $bin
    step "contract"; tests/contract.sh $bin std
    step "audit";    tests/audit.sh $bin std
}
arches() {
    build -p lsinstalled
    step "cli"; tests/cli.sh; tests/state.sh
    step "answers"
    if command -v podman > /dev/null; then tests/arches.sh podman > "target/arches-$(uname -m)"; else skip "podman"; fi
}
distros() {
    build -p lsinstalled
    local engine image bad=0 images=()
    engine=$(command -v podman || command -v docker) || { echo "check: neither podman nor docker"; exit 1; }
    # From openSUSE on: rpm's own database, one that is empty beside the real one, and two of Berkeley DB; then xbps and Portage.
    for image in archlinux:latest debian:13 debian:12 ubuntu:24.04 alpine:latest registry.fedoraproject.org/fedora:latest \
        registry.opensuse.org/opensuse/leap:latest oraclelinux:9 rockylinux:8 amazonlinux:2 \
        ghcr.io/void-linux/void-glibc:latest docker.io/gentoo/stage3:latest; do
        case $image in */*) ;; *) image=docker.io/library/$image ;; esac
        step "$image"
        "$engine" run --rm --init -v "$PWD/target/release:/b:ro" -v "$PWD/tests:/t:ro" "$image" sh /t/distro.sh /b/lsinstalled || bad=1
        images+=("$image")
    done
    # The same images seen from outside. Docker mounts none.
    step "outside"
    if command -v podman > /dev/null; then tests/outside.sh podman "${images[@]}" || bad=1; else skip "podman"; fi
    step "origins"; tests/origins.sh "$engine" || bad=1
    step "nix"; tests/nix.sh "$engine" || bad=1
    # Without a shell or a package manager to compare with: that its packages are found, libc6 by its version.
    step "distroless"
    local said
    said=$("$engine" run --rm --init -v "$PWD/target/release:/b:ro" --entrypoint /b/lsinstalled \
        gcr.io/distroless/base-debian13:latest --need libc6 tzdata zlib1g) || bad=1
    echo "$said"
    grep -qP '^libc6\tpkg\t-\tlibc6\t2\.' <<< "$said" || bad=1
    step "powers"; tests/powers.sh "$engine" || bad=1
    step "libraries"; tests/libraries.sh "$engine" || bad=1
    [ $bad = 0 ] || exit 1
}
case "${1:-all}" in
    all) base; command_; audit ;;
    base) base ;;
    command) command_ ;;
    audit) audit ;;
    std) std ;;
    arches) arches ;;
    distros) distros ;;
    *) echo "check: no such part: $1" >&2; exit 2 ;;
esac
printf '\nall checks passed\n'
