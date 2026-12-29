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
elif command -v xbps-query > /dev/null; then
    packages() { xbps-query -l | awk '{ print $2 }' | sed 's/-\([^-]*\)$/ \1/'; }
    owner() { xbps-query -o "$1" 2> /dev/null | sed -n '1s/-[^-]*:.*//p'; }
elif command -v emerge > /dev/null; then
    # Portage takes a second to start: asked once for all.
    python3 - > "$tmp/portage" << 'END'
import portage
db = portage.db[portage.root]["vartree"].dbapi
for p in db.cpv_all():
    category, name, version, revision = portage.catpkgsplit(p)
    if category in ("acct-group", "acct-user", "app-alternatives", "virtual"):
        # Not asked for by name: with a slash it would be a path.
        name = category + "/" + name
    else:
        print("package", name, version if revision == "r0" else version + "-" + revision)
    for f in db._dblink(p).getcontents():
        print("file", f, name)
END
    packages() { sed -n 's/^package //p' "$tmp/portage"; }
    # Packages still bring files to /bin and /usr/sbin, which are links to /usr/bin.
    owner() { b=${1##*/} awk '$1 == "file" && $2 ~ "^(/usr)?/s?bin/[^/]*$" && substr($2, match($2, "[^/]*$")) == ENVIRON["b"] { print $3; exit }' "$tmp/portage"; }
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
# Of several versions side by side the newest has the line, and its note the others.
awk -F'\t' 'NR > 1 && $2 == "pkg" {
    print $4, $5
    if (sub(/.*also installed: /, "", $6)) { n = split($6, v, ", "); for (i = 1; i <= n; i++) print $4, v[i] }
}' "$tmp/said" | sort -u > "$tmp/got"
same packages
for f in /usr/bin/* /usr/sbin/*; do
    [ -f "$f" ] || continue
    own=$(owner "$f" || true)
    [ -z "$own" ] || printf '%s %s\n' "$f" "$own"
done > "$tmp/want"
# shellcheck disable=SC2046
"$bin" $(cut -d' ' -f1 "$tmp/want") | awk -F'\t' 'NR > 1 && $1 != "query" { print $1, $4 }' > "$tmp/got"
same programs
# What someone leaves to come back as root, where nobody looks: in no package and not on PATH. Told by --deep.
hidden="/opt/a b"; mkdir -p "$hidden"
for f in user group plain; do cp "$bin" "$hidden/$f"; done
chmod 4755 "$hidden/user"; chmod 2755 "$hidden/group"
printf '%s\n' "$hidden/group" "$hidden/user" > "$tmp/want"
"$bin" --audit --deep > "$tmp/said"
awk -F'\t' '$1 == "unowned" && / whoever starts it/ { print $2 }' "$tmp/said" > "$tmp/got"
same "programs with more rights in no package"
# What the loader of this system cannot start for a library that is not there: as things are, and with one taken away at a time.
for loader in /lib64/ld-linux-x86-64.so.2 /lib/ld-linux-aarch64.so.1 /lib/ld-musl-*.so.1; do [ ! -e "$loader" ] || break; done
lists() { "$loader" --list "$1" 2>&1 || true; }
for f in /usr/bin/* /usr/sbin/*; do
    # One that starts with more rights goes by other rules. Those with capabilities, which nothing here can tell, by name.
    case $f in */new[ug]idmap | */arping | */clockdiff | */ping) continue ;; esac
    [ ! -f "$f" ] || [ -u "$f" ] || [ -g "$f" ] || readlink -f "$f"
done | sort -u > "$tmp/programs"
while read -r f; do lists "$f"; done < "$tmp/programs" | sed -n 's/.* => \(\/[^ ]*\) (0x.*/\1/p' | sort | uniq -c | sort -rn |
    awk '{ print $2 }' > "$tmp/libraries"
# On RHEL, `cat` is a script for `coreutils`.
own=$(for f in awk cat coreutils env mv sh sort; do ! p=$(command -v $f) || lists "$(readlink -f "$p")"; done)
: > "$tmp/want"; : > "$tmp/got"
broken() {
    while read -r p; do
        case $(lists "$p") in
            *"=> not found"* | *"cannot open shared object"* | *"Error loading shared"* | *"version "*" not found"*) echo "$1 $p" ;;
        esac
    done < "$tmp/programs" >> "$tmp/want"
    # shellcheck disable=SC2046
    "$bin" $(cat "$tmp/programs") |
        awk -F'\t' -v without="$1" '$6 ~ /^there, but (a library it needs|it needs|its library)/ { print without, $1 }' >> "$tmp/got"
}
broken nothing
away=0
while read -r f; do
    # What this script itself needs stays.
    case $own in *" $f "*) continue ;; esac
    mv "$f" "$f.away"; broken "$f"; mv "$f.away" "$f"
    away=$((away + 1)); [ $away -lt 4 ] || break
done < "$tmp/libraries"
[ $away -gt 0 ] || { echo "no library was taken away"; fails=1; }
same "programs that lack a library, $away of them taken away"
exit $fails
