#!/bin/bash
# The processes among which an audit shares its work (docs/no-libc.md): as many as there are processors, none that outlives
# it, and the same answer whatever happens to them: they cannot be made, are killed halfway, or the one that made them is.
# Usage: tests/audit.sh [binary [std]], the second word when it is built on std, which has threads in their place.
set -uo pipefail
bin=$(realpath "${1:-target/release/lsinstalled}") fails=0
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export XDG_CACHE_HOME=$tmp/cache
# How the kernel is asked for a process: `aarch64` has no fork.
fork=fork; [ "$(uname -m)" = x86_64 ] || fork=clone
check() { if [ -z "$2" ]; then echo "ok   $1"; else printf 'FAIL %s:\n%s\n' "$1" "$2"; fails=$((fails + 1)); fi; }
truth() { taskset -c "$one" "$bin" --audit --all 2>&1; }
# How "$@" differs from the answer of a quiet run; from a new one when the machine changed meanwhile.
differs() {
    "$@" > "$tmp/said" 2>&1; cmp -s "$tmp/truth" "$tmp/said" && return
    truth > "$tmp/now"; cmp -s "$tmp/truth" "$tmp/now" || { echo "audit: the machine changed: again" >&2; mv "$tmp/now" "$tmp/truth"; "$@" > "$tmp/said" 2>&1; }
    diff "$tmp/truth" "$tmp/said" | head -5
}

one=$(taskset -cp $$ | sed 's/.*[ ,-]//')
truth > "$tmp/truth"
grep -q '^total' "$tmp/truth" || { cat "$tmp/truth"; echo "audit: no answer"; exit 1; }
here=$(nproc) most=$((here < 8 ? here : 8))
check audit_as_one_processor_answers "$(differs "$bin" --audit --all)"
# The pipes, or the files of eight threads, must not take the place of those it reads: six is what one processor needs.
for n in 6 8 10 12 20 40; do check "audit_$n""_files_open" "$(differs bash -c "ulimit -n $n; exec '$bin' --audit --all")"; done
# Where a container does not know the users: root's files are not told as another's.
if unshare -r true 2> /dev/null; then
    check audit_users_not_known "$(diff <(grep -v ^unowned "$tmp/truth") <(unshare -r "$bin" --audit --all 2>&1 | grep -v ^unowned) | head -5)"
fi
if [ "$here" = 1 ]; then echo "audit: one processor, so nothing is shared and nothing more to see"; exit "$fails"; fi

# One for each processor and 8 at most, all of them ended before the first, which alone says anything.
# Only what is looked at below: every call would be 110 MB, and a full disk cuts it short.
strace -f -q -e trace=execve,write,exit_group -o "$tmp/trace" "$bin" --audit > /dev/null 2>&1
first=$(head -1 "$tmp/trace" | cut -d' ' -f1)
count() { n=$(cat); [ "$n" = "$most" ] || echo "$n, not $most"; }
check audit_processes "$(cut -d' ' -f1 "$tmp/trace" | sort -u | wc -l | count)"
check audit_all_end "$(grep -cE '^[0-9]+ +\+\+\+ exited with 0' "$tmp/trace" | count; tail -1 "$tmp/trace" | grep -v "^$first ")"
check audit_one_speaks "$(grep -E '^[0-9]+ +write\([12],' "$tmp/trace" | grep -v "^$first ")"
# None is made: that is seen at the start, and no audit by one processor waited for. The first line shows that the time is enough.
soon() { timeout 5 "$@" > /dev/null 2>&1; }
# What was made: the end that `timeout` puts to it is in the trace too.
made() { grep -E '^[0-9]+ +(fork|clone3?|pipe2)\(' "$tmp/trace"; }
soon strace -f -qq -e trace=fork,clone,clone3 -o "$tmp/trace" "$bin" --audit
check audit_shared_soon "$(made > /dev/null || echo "nothing was made in 5 seconds")"
soon taskset -c "$one" strace -f -qq -e trace=fork,clone,clone3,pipe2 -o "$tmp/trace" "$bin" --audit
check audit_alone_on_one_processor "$(made)"
# Nor where a container has the time of one, though it sees them all. Not everywhere can a test have that.
if [ "${2:-}" != std ] && systemd-run --user --scope -q -p CPUQuota=100% true 2> /dev/null; then
    soon systemd-run --user --scope -q -p CPUQuota=100% strace -f -qq -e trace=$fork -o "$tmp/trace" "$bin" --audit
    check audit_alone_with_the_time_of_one "$(made)"
fi
# Nor where there is memory for one: the kernel would end them all, and the answer with them. Only how it starts matters.
if [ "${2:-}" != std ] && systemd-run --user --scope -q -p MemoryMax=32M true 2> /dev/null; then
    timeout 5 systemd-run --user --scope -q -p MemoryMax=32M strace -f -qq -e trace=$fork -o "$tmp/trace" "$bin" --audit > /dev/null 2>&1
    check audit_alone_with_little_memory "$(made)"
fi
if [ "${2:-}" = std ]; then [ "$fails" = 0 ] && echo "audit: all passed"; exit "$fails"; fi

# Without processes, with fewer, or with some that may not stay: a sandbox that refuses a call, or a limit.
inject() { strace -f -qq --seccomp-bpf -o "$tmp/injected" -e trace="$1" -e inject="$1:$2" "$bin" --audit --all; }
refused() {
    check "audit_$1_$2" "$(differs inject "$1" "$2"; [ -s "$tmp/injected" ] || echo "nothing was refused")"
}
refused $fork error=EAGAIN
refused $fork error=EAGAIN:when=2+
refused pipe2 error=EMFILE
refused pipe2 error=EMFILE:when=2+
refused sched_getaffinity error=EPERM
soon strace -f -qq -o "$tmp/trace" -e trace=$fork,sched_getaffinity -e inject=sched_getaffinity:error=EPERM "$bin" --audit
check audit_alone_when_not_told "$(made)"
refused prctl error=EPERM
refused prctl signal=KILL
refused wait4 error=ECHILD
# The memory they share is one of many blocks asked for: which, a first run tells.
strace -qq -e trace=mmap "$bin" --audit 2>&1 > /dev/null | grep -n MAP_SHARED | cut -d: -f1 > "$tmp/which"
refused mmap "error=ENOMEM:when=$(head -1 "$tmp/which")"
check audit_no_more_processes "$(differs bash -c "ulimit -u 1; exec '$bin' --audit --all")"
# With a space of process numbers for those it makes and not for itself, the first of them ends only when all the others have
# been waited for. Not every time: that one may end before there is another.
if unshare -rp true 2> /dev/null; then
    stuck=; for _ in $(seq 15); do timeout 20 unshare -rp "$bin" --audit > /dev/null 2>&1; [ $? != 124 ] || { stuck=1; break; }; done
    check audit_numbers_of_their_own "${stuck:+it never ended}"
fi
check audit_children_ignored "$(differs bash -c "trap '' CHLD; exec '$bin' --audit --all")"

# Starts an audit, waits until it has made its helpers and for part of what they take, and leaves their numbers in `kids`.
begin() {
    "$bin" --audit --all > "$tmp/said" 2>&1 & pid=$!
    kids=()
    while [ -z "${kids[*]:-}" ] && kill -0 $pid 2> /dev/null; do read -ra kids < "/proc/$pid/task/$pid/children"; done 2> /dev/null
    sleep "0.0$((RANDOM % 6))"
}
killed=0 wrong=
for i in $(seq 12); do
    begin
    # It ended before they were seen.
    [ ${#kids[@]} -gt 0 ] || { wait $pid; continue; }
    # One of them, or all, as a machine without memory does.
    if [ $((i % 4)) = 0 ]; then kill -9 "${kids[@]}"; else kill -9 "${kids[i % ${#kids[@]}]}"; fi 2> /dev/null && killed=$((killed + 1))
    wait $pid || wrong+="ended with $? "
    wrong+=$(diff "$tmp/truth" "$tmp/said" | head -3)
done
check audit_helpers_killed "$wrong$([ $killed -gt 3 ] || echo "only $killed killed in time")"
# Waits for "$@" to be so, and not for ever.
until_so() { for _ in $(seq 3000); do "$@" && return; sleep 0.01; done; echo "audit: waited in vain for: $*"; return 1; }
asked() { local n; n=$(grep -cs ' prctl(' "$1"); [ "${n:-0}" -ge "$2" ]; }
# When the first ends before them, by whatever signal, the kernel ends them all.
# Whoever runs this may ignore SIGPIPE, as the runners of GitHub do, and that is passed on.
for s in TERM PIPE KILL; do
    env --default-signal=PIPE strace -f -q --seccomp-bpf -o "$tmp/ends" -e trace=prctl "$bin" --audit --deep > /dev/null 2>&1 & tracer=$!
    until_so asked "$tmp/ends" $((most - 1))
    kill -$s "$(cat "/proc/$tracer/task/$tracer/children")"; wait $tracer 2> /dev/null
    check "audit_killed_by_SIG$s" "$(grep -c "killed by SIG\($s\|KILL\)" "$tmp/ends" | count)"
    rm "$tmp/ends"
done
# Killed between making one and that one's asking to be told: it sees that it is alone, and does nothing. Nor does one that
# the kernel would not end with it.
alone_does_nothing() {
    awk "/$1/ { alone[\$1] = 1 }
        alone[\$1] && !/prctl|getppid|exit_group/
        END { if (!length(alone)) print \"none was alone\" }" "$tmp/orphans"
}
orphans() { ${most_time:-} strace -f -qq -o "$tmp/orphans" -e trace=prctl,getppid,openat,exit_group -e inject=prctl:"$1" "$bin" --audit; }
orphans delay_enter=400000 > /dev/null 2>&1 &
until_so asked "$tmp/orphans" 1
kill -9 "$(head -1 "$tmp/orphans" | cut -d' ' -f1)"; wait $! 2> /dev/null
check audit_orphans "$(alone_does_nothing getppid)"
most_time="timeout 5" orphans error=EPERM > /dev/null 2>&1
check audit_would_be_orphans "$(alone_does_nothing prctl)"

if [ "$fails" != 0 ]; then echo "audit: $fails failed"; exit 1; fi
echo "audit: all passed"
