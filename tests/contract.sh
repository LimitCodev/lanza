#!/bin/bash
# What lsinstalled promises whoever lets an agent run it, seen from the kernel: it starts no program, opens no socket and
# writes nothing but its own caches. Every mode is traced, with and without caches. And how the binary is linked: a fixed
# address or writable relocations would make a memory bug worse. Only an audit makes processes, to share its work:
# tests/audit.sh. Usage: tests/contract.sh [binary [std]], the second word when it is built on std on purpose.
set -uo pipefail
bin=$(realpath "${1:-target/release/lsinstalled}") fails=0
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export XDG_CACHE_HOME=$tmp/cache
forks='fork|vfork|clone|clone3|'
# The calls of "$@" that break a promise. Its own start is the first execve.
broken() {
    strace -f -qq -s 200 -o "$tmp/trace" "$@" > /dev/null 2>&1
    grep -E "^[0-9]+ +(${forks}execve|execveat|socket|connect|sendto|sendmsg|bind)\(" "$tmp/trace" | tail -n +2
    grep -E '^[0-9]+ +(open|openat|openat2|creat)\(.*(O_WRONLY|O_RDWR|O_CREAT)' "$tmp/trace" |
        grep -vF -e "\"$XDG_CACHE_HOME/lsinstalled/" -e '"/dev/null"'
    grep -E '^[0-9]+ +(unlink|unlinkat|rename|renameat|renameat2|mkdir|mkdirat|chmod|fchmodat|link|linkat|symlink|symlinkat|truncate)\(' \
        "$tmp/trace" | grep -vF "\"$XDG_CACHE_HOME"
}
# How many of the calls $1 are the dynamic loader's, where there is one: without its libraries the program does not start. --help reads nothing.
loads() { strace -qq -e trace="$1" "$bin" --help 2>&1 > /dev/null | grep -c "^$1("; }
check() { if [ -z "$2" ]; then echo "ok   $1"; else printf 'FAIL %s:\n%s\n' "$1" "$2"; fails=$((fails + 1)); fi; }

# The test itself: a shell that runs a program and writes a file must not pass.
[ "$(broken sh -c "ls / | cat; : > $tmp/x" | grep -cE 'execve|clone|fork|O_CREAT')" -ge 3 ] || check sees_what_breaks "nothing seen"
for round in cold cached; do
    check "names_$round" "$(broken "$bin" sh findutils "$bin" zzqq-no-such-thing)"
    check "search_$round" "$(broken "$bin" --search a)"
    check "all_$round" "$(broken "$bin" --all --json)"
    check "audit_$round" "$(forks='' broken "$bin" --audit)"
    check "agents_$round" "$(broken "$bin" --agents)$(broken "$bin" --agents "$PWD")"
    check "state_$round" "$(broken "$bin" --state)"
    check "since_$round" "$(broken "$bin" --since "$("$bin" --state | tail -1 | cut -f4)")"
done
[ -s "$tmp/cache/lsinstalled/cmds" ] || check caches_were_written "no cache: the cold round tested less than it says"

# Many calls at once after an upgrade: one makes the package cache, the others wait for it. One that is stopped meanwhile
# holds nobody for long.
rm -rf "$tmp/cache"
for i in $(seq 12); do strace -qq -e trace=rename,renameat,renameat2 -o "$tmp/turn$i" "$bin" sh > "$tmp/said$i" & done; wait
check one_makes_the_cache "$([ "$(cat "$tmp"/turn* | grep -c pkgs)" = 1 ] || { echo "made by none or by several"; cat "$tmp"/turn*; })"
check all_say_the_same "$(sort -u "$tmp"/said* | tail -n +3)"
rm "$tmp/cache/lsinstalled/pkgs"
flock "$tmp/cache/lsinstalled/pkgs.lock" sleep 6 & holder=$!
sleep 0.2; check does_not_wait_for_ever "$(timeout 4 "$bin" sh | cmp - "$tmp/said1" 2>&1)"
kill "$holder"

# A directory or a file that fails once while it is read, a bad disk or a lost mount, must not leave a cache of what was
# read until then: it would answer wrong long after.
truth=$("$bin" sh findutils zzqq; "$bin" --all)
for call in getdents64 read; do
    for n in $(seq 12); do
        rm -rf "$tmp/cache"
        timeout 20 strace -o /dev/null -e trace=$call -e inject=$call:error=EIO:when="$n" "$bin" sh findutils zzqq > /dev/null 2>&1
        check "after_an_error_${call}_$n" "$( ("$bin" sh findutils zzqq; "$bin" --all) | diff - <(echo "$truth") | head -5)"
    done
done

# Nor may an audit that could not read something pass for a clean one.
for call in getdents64 read; do
    strace -o /dev/null -e trace=$call -e inject=$call:error=EIO:when=$(($(loads $call) + 1))+ "$bin" --audit --need > "$tmp/audit" 2>&1
    said="$? $(tail -1 "$tmp/audit" | grep -o '^total\|could not be read whole' | paste -sd ' ')"
    if [ "$said" = "1 total could not be read whole" ]; then said=; fi
    check "audit_$call" "$said"
done

# A program written to twice within a tick of the kernel's clock can keep its stamp: a state waits for the tick to end.
mkdir "$tmp/fresh"; printf '#!/bin/sh\n' > "$tmp/fresh/zz"; chmod +x "$tmp/fresh/zz"
# On a slow machine the tick may be over before it looks: any of ten.
for _ in $(seq 10); do
    touch "$tmp/fresh/zz"
    PATH=$tmp/fresh:$PATH strace -qq -e trace=nanosleep,clock_nanosleep -o "$tmp/waits" "$bin" --state > /dev/null 2>&1
    [ ! -s "$tmp/waits" ] || break
done
check state_waits "$([ -s "$tmp/waits" ] || echo "it did not wait")"

# Nor may a state be named after a part of what is installed.
# Without a cache to write, all is read each time. Every call that asks for few is failed once; of the thousands of the
# others some, evenly spread from another start each time.
id=$("$bin" --state | tail -1 | cut -f4)
one() {
    all=$(XDG_CACHE_HOME=/proc timeout 20 strace -o /dev/null -e trace="$1" -e inject="$1:error=EIO:when=$2" "$bin" --state 2>&1)
    status=$? said=$(tail -1 <<< "$all" | cut -f4)
    # The status is 124 when it took too long, and over 128 when it was killed.
    [ "$said" = "$id" ] || [ "$said" = - ] || echo "$1 $2: named $said, and it is $id; status $status: $(tail -1 <<< "$all" | cut -c1-200)"
}
export -f one; export bin id
wrong=$(for call in getdents64 faccessat statx readlinkat openat read; do
    XDG_CACHE_HOME=/proc strace -o "$tmp/calls" -e trace=$call "$bin" --state > /dev/null 2>&1
    n=$(wc -l < "$tmp/calls") step=$((n / 60 + 1))
    seq $(($(loads $call) + RANDOM % step + 1)) $step "$n" | sed "s/^/$call /"
    # Each that follows /usr/bin, where the programs would be nobody's.
    [ $call != readlinkat ] || grep -n '"/usr/bin"' "$tmp/calls" | sed 's/:.*//;s/^/readlinkat /'
done | xargs -P "$(nproc)" -L 1 bash -c "one \"\$@\"" one)
check state_after_an_error "$wrong"

# A sandbox may show /usr and not /var, where the packages are written down: said, and never taken for a machine without them.
places=(); for p in var/lib/pacman/local var/lib/dpkg/{info,status,updates,diversions} {usr/,}lib/apk/db/installed nix/var/nix/db \
    var/db/{xbps,pkg} usr/share/clear/bundles {usr/lib/sysimage,var/lib}/rpm{,/rpmdb.sqlite,/rpmdb.sqlite-wal,/Packages{,.db}}; do places+=(-P "/$p"); done
hidden() {
    strace -qq -o /dev/null "${places[@]}" -e trace=openat,statx,newfstatat,readlinkat -e inject=openat,statx,newfstatat:error="${error:-ENOENT}" "$bin" "$@"
}
none="no package database was found"
is() { check "$1" "$([ "$2" = "$3" ] || printf 'got: %s\nwant: %s' "$2" "$3")"; }
is hidden_package "$(hidden findutils | tail -1 | cut -f2,6)" "missing	$none: it may be a package"
is shown_missing "$("$bin" zz-no-such-program | tail -1 | cut -f6)" "-"
is hidden_owner "$(hidden /usr/bin/env | tail -1 | cut -f2-)" "cmd	/usr/bin/env	-	-	$none"
ln -s /usr/lib/os-release "$tmp/zzlink"
is hidden_link "$(hidden "$tmp/zzlink" | tail -1 | cut -f2,6)" "noexec	there, but not executable: mode 0644; $none"
is unread_owner "$(error=EIO XDG_CACHE_HOME="$tmp/eio-cache" hidden /usr/bin/env | tail -1 | cut -f2-)" "cmd	/usr/bin/env	-	-	the package database could not be read whole"
is hidden_owners "$(hidden /usr/bin/env /usr/bin/ls /usr/bin/cat | grep -c "$none")" 3
is hidden_and_no_package_could "$(cp "$bin" "$tmp/zzown"; hidden "$tmp/zzown" | tail -1 | cut -f6)" "-"
is hidden_search "$(hidden --search env | grep -m1 "^#") $(hidden --all | tail -1) $(hidden --all --json | grep -c "$none")" "# $none # $none 0"
is hidden_state "$(hidden --state | tail -1 | grep -c "^state.*; $none")" 1
open=$("$bin" --state | tail -1 | cut -f4) shut=$(hidden --state | tail -1 | cut -f4)
apart="not compared: only one of the two has packages"
is hidden_since "$(hidden --since "$open" | tail -n +2 | grep -o "^state\|$apart\|^[a-z]*\|same") $(hidden --need --since "$open" > /dev/null; echo $?)" "state
$apart 1"
is shown_since "$("$bin" --since "$shut" | tail -n +2 | grep -o "^state\|$apart\|^[a-z]*\|same") $("$bin" --need --since "$shut" > /dev/null; echo $?)" "state
$apart 1"
is hidden_same "$(hidden --need --since "$shut" | tail -1 | grep -c 'same;') $("$bin" --since "$open" | tail -1 | grep -c 'same;')" "1 1"

elf=$(LC_ALL=C readelf -hldW "$bin")
grep -q 'Type:.*DYN' <<< "$elf" || check position_independent "loaded at a fixed address"
grep -q GNU_RELRO <<< "$elf" || check read_only_relocations "missing"
grep -qE 'BIND_NOW|FLAGS.* NOW' <<< "$elf" || check read_only_relocations "only in part: bound late"
# Without a C library: nothing to load, nobody to ask for one, no thread to be careful of; and what the start code says it
# does to its own memory, seen once it runs. The command built on std (other machines) has glibc in it.
if ! grep -aq 'GLIBC_\|GNU C Library' "$bin"; then
    check no_loader "$(grep -E 'INTERP|\(NEEDED\)' <<< "$elf")"
    calls=$(strace -f -qq "$bin" sh 2>&1 > /dev/null)
    check data_made_read_only "$(grep -q '^mprotect(.*PROT_READ) *= 0' <<< "$calls" || head -3 <<< "$calls")"
    # Any call can be cut short by a signal: asked again, the answer is whole.
    said=$("$bin" sh findutils)
    for c in openat read pread64 write flock; do
        check "signal_during_$c" "$(strace -o /dev/null -e inject="$c":error=EINTR:when=1+2 "$bin" sh findutils 2>&1 | diff - <(echo "$said"))"
    done
    # A bad disk or a lost network mount: every directory opens and none can be read. An answer, and soon.
    check unreadable_directories "$(rm -rf "$tmp/cache"; timeout 5 strace -o /dev/null -e inject=getdents64:error=EIO "$bin" sh zzqq > "$tmp/eio" || echo "stopped"
        grep -q '^sh.cmd' "$tmp/eio" || cat "$tmp/eio")"
    out=$( (ulimit -v 3000; exec "$bin" sh) 2>&1 > /dev/null)
    check no_memory "$(grep -q 'memory allocation' <<< "$out" || echo "said: $out")"
    # Older kernels and some sandboxes do not know statx, or refuse it.
    for e in ENOSYS EPERM; do
        check "statx_$e" "$(strace -o /dev/null -e inject=statx:error=$e "$bin" sh findutils 2>&1 | diff - <(echo "$said"))"
    done
    check never_code_from_data "$(grep PROT_EXEC <<< "$calls")"
    check loaded_anywhere "$(for _ in 1 2 3 4; do strace -e trace=mprotect "$bin" sh 2>&1 > /dev/null | grep -o '^mprotect(0x[0-9a-f]*'; done |
        sort -u | awk 'END { if (NR < 2) print "always at one address" }')"
elif [ "${2:-}" != std ]; then
    check without_std "built on std and glibc (LSINSTALLED_STD?)"
fi
if grep GNU_STACK <<< "$elf" | grep -q RWE; then check stack_not_executable "it is"; fi

if [ "$fails" != 0 ]; then echo "contract: $fails failed"; exit 1; fi
echo "contract: all passed"
