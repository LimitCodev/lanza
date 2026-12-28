#!/bin/bash
# What lanza reads in a keymap against what libxkbcommon does, for the layouts of this machine and all their variants: every
# key, with ten sets of modifiers. Up to one in 1000 may differ: two Tamil layouts that write letters of another alphabet, with
# Caps Lock, two for Braille, which move Num Lock, and with an old libxkbcommon the capitals of Georgian, which it lacks.
# Usage: lanza/tests/keymaps.sh <keytext> [EVERY=1]   EVERY=5 takes one layout of each five.
#   keytext: cargo build --release -p lanza --example keytext. Needs xkbcli, a C compiler and libxkbcommon's headers.
set -eu
ours=$(realpath "$1") every=${2:-1} here=$(dirname "$(realpath "$0")")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
rules=$(find /usr/share/xkeyboard-config-2/rules /usr/share/X11/xkb/rules -name evdev.lst 2> /dev/null | head -1 || true)
cc -O2 -Wall -Wextra -o "$tmp/theirs" "$here/keymaps.c" -lxkbcommon
mkdir "$tmp/maps"; cd "$tmp/maps"
# shellcheck disable=SC2016
{
    awk '/^! /{in_ = $2} !/^!/ && NF && in_ == "layout" {print $1} !/^!/ && NF && in_ == "variant" {sub(":", "", $2); print $2, $1}' "$rules" |
        awk -v n="$every" 'NR % n == 0'
    printf '%s\n' us,ru de,us,ara fr,ru,ua,gr
} | xargs -P4 -L1 sh -c 'xkbcli compile-keymap --layout "$0" ${1:+--variant "$1"} > "$0-$1" 2> /dev/null || rm -f "$0-$1"'
find . -type f | sort > ../all
xargs "$tmp/theirs" < ../all | sort > ../want
# shellcheck disable=SC2016
xargs -P4 -n8 sh -c '"$0" "$@" > "../got.$$"' "$ours" < ../all
sort ../got.* > ../got
python3 - ../want ../got <<'P'
import collections, sys
want, got = ([l.split() for l in open(p)] for p in sys.argv[1:])
assert [l[:3] for l in want] == [l[:3] for l in got], "not the same layouts"
keys = sum(len(l) - 3 for l in want)
off = collections.Counter(w[0] for w, g in zip(want, got) for a, b in zip(w[3:], g[3:]) if a != b)
print(f"keymaps: {len({l[0] for l in want})} layouts, {keys} keys, {sum(off.values())} differ {off.most_common(6)}")
sys.exit(keys < 100000 or sum(off.values()) * 1000 > keys)
P
