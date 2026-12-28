#!/bin/sh
# What lsinstalled says of every package and every program of this machine, against its own package manager: names, versions
# and owners. For a container of each distribution, with nothing but sh there. Usage: tests/distro.sh BINARY
set -eu
bin=$1 tmp=$(mktemp -d) fails=0
trap 'rm -rf "$tmp"' EXIT
export XDG_CACHE_HOME="$tmp/cache" LC_ALL=C
# `packages` prints "name version" of each package; `owner FILE`, the name of the one that has it, or nothing.
if command -v pacman > /dev/null; then
    packages() { pacman -Q; }
    owner() { pacman -Qqo "$1" 2> /dev/null; }
elif command -v dpkg-query > /dev/null; then
    packages() { dpkg-query -Wf '${db:Status-Status} ${Package} ${Version}\n' | sed -n 's/^installed //p'; }
    owner() { dpkg-query -S "$1" 2> /dev/null | grep -v '^\(local \)\{0,1\}diversion ' | sed 's/[:,].*//' | head -n 1; }
elif command -v rpm > /dev/null; then
    packages() { rpm -qa --qf '%{NAME} %{EVR}\n' | grep -v '^gpg-pubkey '; }
    owner() { rpm -qf --qf '%{NAME}\n' "$1" 2> /dev/null | grep -v ' ' | head -n 1; }
else
    packages() { apk list -I 2> /dev/null | sed 's/ .*//; s/-\([0-9][^-]*-r[0-9]*\)$/ \1/'; }
    owner() { apk info -qW "$1" 2> /dev/null | sed 's/-[0-9][^-]*-r[0-9]*$//'; }
fi
# Neither diff nor cmp: Arch's image has none.
same() {
    if [ "$(cat "$tmp/want")" = "$(cat "$tmp/got")" ] && [ -s "$tmp/want" ]; then
        echo "ok   $(wc -l < "$tmp/want") $1"
    else
        echo "FAIL $1, each line that only one of them has:"
        sort "$tmp/want" "$tmp/got" | uniq -u | head -n 20
        fails=1
    fi
}
packages | sort -u > "$tmp/want"
# A program of the same name answers before the package does: the version is asked of those that are packages.
# Without xargs, which some of these images do not have. No name here has a space.
# shellcheck disable=SC2046
env PATH=/nosuch "$bin" $(cut -d' ' -f1 "$tmp/want") > "$tmp/said"
awk -F'\t' 'NR > 1 && $2 == "pkg" { print $4, $5 }' "$tmp/said" | sort -u > "$tmp/got"
same packages
for f in /usr/bin/* /usr/sbin/*; do
    [ -f "$f" ] || continue
    own=$(owner "$f" || true)
    [ -z "$own" ] || printf '%s %s\n' "$f" "$own"
done > "$tmp/want"
# shellcheck disable=SC2046
"$bin" $(cut -d' ' -f1 "$tmp/want") | awk -F'\t' 'NR > 1 && $1 != "query" { print $1, $4 }' > "$tmp/got"
same programs
exit $fails
