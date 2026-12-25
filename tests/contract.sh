#!/bin/bash
# What lsinstalled promises whoever lets an agent run it, seen from the kernel: it starts no program, opens no socket and
# writes nothing but its own caches. Every mode is traced, with and without caches. And how the binary is linked: a fixed
# address or writable relocations would make a memory bug worse. Usage: tests/contract.sh [binary]
set -uo pipefail
bin=$(realpath "${1:-target/release/lsinstalled}") fails=0
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export XDG_CACHE_HOME=$tmp/cache
# The calls of "$@" that break a promise. Its own start is the first execve.
broken() {
    strace -f -qq -s 200 -o "$tmp/trace" "$@" > /dev/null 2>&1
    grep -E '^[0-9]+ +(execve|execveat|fork|vfork|clone|clone3|socket|connect|sendto|sendmsg|bind)\(' "$tmp/trace" | tail -n +2
    grep -E '^[0-9]+ +(open|openat|openat2|creat)\(.*(O_WRONLY|O_RDWR|O_CREAT)' "$tmp/trace" |
        grep -vF -e "\"$XDG_CACHE_HOME/lsinstalled/" -e '"/dev/null"'
    grep -E '^[0-9]+ +(unlink|unlinkat|rename|renameat|renameat2|mkdir|mkdirat|chmod|fchmodat|link|linkat|symlink|symlinkat|truncate)\(' \
        "$tmp/trace" | grep -vF "\"$XDG_CACHE_HOME"
}
check() { if [ -z "$2" ]; then echo "ok   $1"; else printf 'FAIL %s:\n%s\n' "$1" "$2"; fails=$((fails + 1)); fi; }

# The test itself: a shell that runs a program and writes a file must not pass.
[ "$(broken sh -c "ls / | cat; : > $tmp/x" | grep -cE 'execve|clone|fork|O_CREAT')" -ge 3 ] || check sees_what_breaks "nothing seen"
for round in cold cached; do
    check "names_$round" "$(broken "$bin" sh findutils "$bin" zzqq-no-such-thing)"
    check "search_$round" "$(broken "$bin" --search a)"
    check "all_$round" "$(broken "$bin" --all --json)"
done
[ -s "$tmp/cache/lsinstalled/cmds" ] || check caches_were_written "no cache: the cold round tested less than it says"

# Many calls at once after an upgrade: one makes the package cache, the others wait for it. One that is stopped meanwhile
# holds nobody for long.
rm -rf "$tmp/cache"
for i in $(seq 12); do strace -qq -e trace=rename -o "$tmp/turn$i" "$bin" sh > "$tmp/said$i" & done; wait
check one_makes_the_cache "$([ "$(cat "$tmp"/turn* | grep -c pkgs)" = 1 ] || cat "$tmp"/turn*)"
check all_say_the_same "$(sort -u "$tmp"/said* | tail -n +3)"
rm "$tmp/cache/lsinstalled/pkgs"
flock "$tmp/cache/lsinstalled/pkgs.lock" sleep 6 & holder=$!
sleep 0.2; check does_not_wait_for_ever "$(timeout 4 "$bin" sh | cmp - "$tmp/said1" 2>&1)"
kill "$holder"

elf=$(LC_ALL=C readelf -hldW "$bin")
grep -q 'Type:.*DYN' <<< "$elf" || check position_independent "loaded at a fixed address"
grep -q GNU_RELRO <<< "$elf" || check read_only_relocations "missing"
grep -qE 'BIND_NOW|FLAGS.* NOW' <<< "$elf" || check read_only_relocations "only in part: bound late"
if grep GNU_STACK <<< "$elf" | grep -q RWE; then check stack_not_executable "it is"; fi

if [ "$fails" != 0 ]; then echo "contract: $fails failed"; exit 1; fi
echo "contract: all passed"
