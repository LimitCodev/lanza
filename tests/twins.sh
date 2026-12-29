#!/bin/bash
# The command without std and the same modules built on it must say the same, byte by byte, exit codes and caches included:
# on this machine's own programs and packages, and on directories made to be awkward. Usage: tests/twins.sh [binary]
set -euo pipefail
cd "$(dirname "$0")/.."
bare=$(realpath "${1:-target/release/lsinstalled}")
LSINSTALLED_STD=1 RUSTFLAGS="-C target-feature=+crt-static" cargo build --locked --release -p lsinstalled --target-dir target/twin
std=$PWD/target/twin/release/lsinstalled
grep -aq 'GNU C Library\|GLIBC_' "$std" || { echo "twins: the second binary is not built on std"; exit 1; }
if grep -aq 'GNU C Library\|GLIBC_' "$bare"; then echo "twins: the first is built on std"; exit 1; fi
tmp=$(mktemp -d); trap 'chmod -R u+rwx "$tmp"; rm -rf "$tmp"' EXIT

# Programs that are not, names that are not text, links that lead nowhere or round, a FIFO nobody writes to.
d=$tmp/dirs; mkdir -p "$d"/{one,two,locked,share/applications/sub}
printf '#!/bin/sh\n' > "$d/one/ok"; printf '#!/no/such\n' > "$d/one/orphan"; head -c 100 "$bare" > "$d/one/cut"
printf 'x' > "$d/one/plain"; printf '#!/usr/bin/env -S nope\n' > "$d/two/env"; cp "$d/one/ok" "$d/two/ok"
printf '#!%s/one/loop\n' "$d" > "$d/one/loop"; : > "$d/one/$(printf 'bad\xff')"; : > "$d/one/$(printf 'new\nline')"
chmod +x "$d"/one/{ok,orphan,cut,loop,bad*,new*} "$d"/two/*
ln -s ok "$d/one/link"; ln -s gone "$d/one/dangling"; ln -s round "$d/one/round"; ln -s ../one "$d/two/dir"
mkfifo -m 755 "$d/one/fifo"; mkdir "$d/one/folder"; ln -s two "$d/again"; chmod 311 "$d/locked"
printf '[Desktop Entry]\nType=Application\nName=Odd \\s App\nName[es]=Raro\nExec=ok %%F\nTryExec=ok\nKeywords=a;b;\n' \
    > "$d/share/applications/sub/odd.desktop"
printf '[Desktop Entry]\nType=Application\nName=Gone\nExec=gone\n' > "$d/share/applications/gone.desktop"
printf '[Desktop Entry]\nName=\xff\xfe\nType=Application\nExec=x\n' > "$d/share/applications/bad.desktop"

"$std" --all 2> /dev/null | tail -n +2 | cut -f2,3 | tr '\t' '\n' | sort -u | grep -v '^-$' > "$tmp/names" || true
mapfile -t some < <(shuf -n 60 --random-source="$std" "$tmp/names")
long=$(printf 'x%.0s' $(seq 3000))
calls=0 moved=0 with=()
# Runs both with "$@", in the environment `with`; twice, so that the second finds caches.
both() {
    local b
    for b in bare std bare std; do
        env "${with[@]}" XDG_CACHE_HOME="$tmp/cache-$b" "${!b}" "$@" > "$tmp/$b" 2> "$tmp/$b.err" < /dev/null || echo "exit $?" >> "$tmp/$b"
        [ $b = std ] || continue
        # Each time, not only the last: the first is the one without caches.
        if ! cmp "$tmp/bare" "$tmp/std" || ! cmp "$tmp/bare.err" "$tmp/std.err"; then
            # The machine may have changed between the two, as a network that writes /etc/resolv.conf: then the first says it now too.
            # Without what the one that failed left in its cache, which could put it right.
            rm -rf "$tmp"/cache-*
            env "${with[@]}" XDG_CACHE_HOME="$tmp/cache-bare" "$bare" "$@" > "$tmp/later" 2> /dev/null < /dev/null || echo "exit $?" >> "$tmp/later"
            if [ $((moved += 1)) -le 5 ] && ! cmp -s "$tmp/bare" "$tmp/later"; then echo "twins: the machine changed: again"; both "$@"; return; fi
            echo "twins: they differ on: $*" | head -c 300; diff "$tmp/bare" "$tmp/std" | head -5; exit 1
        fi
    done
    calls=$((calls + 1))
}
round() {
    both; both --help; both --version; both --bogus; both $'\xff'; both ''; both -- --all; both --need sh nope
    both --all; both --all --json; both --search a; both --search --all e; both --search zzqq; both --json sh zlib nope
    both --audit --all; both --deep; both --audit x
    both --agents; both --agents "$d"; both --agents --json /; both --agents /nope
    both --state; both --state --json; both --since "$(tail -1 "$tmp/std" | grep -o '[0-9a-f]\{16\}')"; both --since 0123456789abcdef; both --since x
    both ok orphan cut plain env loop "$(printf 'bad\xef\xbf\xbd')" link dangling round dir fifo folder Odd GONE gone "$long"
    for n in "$d"/one/* "$d/two/dir/ok" "$d/again/ok" "$d/locked/x" "$d/" / . .. 'a b' OK libc zlib; do both "$n"; done
}
round
# From the root, from a directory that is gone, and with an output that cannot be written.
cd /; both usr/bin/env; both bin/sh usr/../usr/bin/env; with=(PATH=usr/bin:.); both env sh
mkdir "$tmp/gone"; cd "$tmp/gone"; rmdir "$tmp/gone"; with=(PATH=.:usr/bin:/usr/bin); both env ./x ok; with=(); cd "$d/one"; both ./ok ../one/link
for n in "$bare" "$std"; do
    a=0 b=0 c=0
    XDG_CACHE_HOME=$tmp/cache-bare "$n" sh 1< /dev/null || a=$?
    XDG_CACHE_HOME=$tmp/cache-bare "$n" sh > /dev/full 2> "$tmp/full" || b=$?
    XDG_CACHE_HOME=$tmp/cache-bare "$n" --all <&- >&- 2>&- || c=$?
    echo "$a $b $c $(cat "$tmp/full")"
done | uniq | awk 'END { if (NR != 1) { print "twins: they differ when they cannot write"; exit 1 } }'
for n in "${some[@]}"; do both "$n"; done
both "${some[@]}"
with=("XDG_DATA_HOME=$d/share" LANG=es_PE.UTF-8 "PATH=$d/one:$d/again:$d/two/:$d/locked:$d/nope::relative:$PATH")
round
with=(PATH= HOME= XDG_DATA_DIRS=); round
with=(-u PATH -u HOME LC_ALL=C); round
# A last quiet moment, so that nothing is too recent to keep: then the caches must be the same too.
sleep 0.1; both zzqq
for f in cmds apps pkgs libs; do
    [ ! -e "$tmp/cache-std/lsinstalled/$f" ] || cmp "$tmp/cache-bare/lsinstalled/$f" "$tmp/cache-std/lsinstalled/$f"
done
echo "twins: $calls calls, all the same"
