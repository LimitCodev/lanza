#!/bin/bash
# lanza against opening a terminal and typing the command, for the same program: a stamp that writes the time.
# Two numbers per path, medians of the runs:
#   open_ms   from fork to the window drawn and quiet (bench/measure)
#   enter_ms  from the Return key (XTest) to the picked program running (bench/enter)
# Usage: bench/vs-terminal.sh <lanza binary> [terminal=alacritty] [runs=7]. Types into the real screen.
set -eu
unset WAYLAND_DISPLAY # Else lanza opens there, not on X11.
bin=$(realpath "$1") term=${2:-alacritty} n=${3:-7}
here=$(cd "$(dirname "$0")" && pwd) t=$here/../target
[ -x "$t/measure" ] || cc -O2 -Wall -Wextra -o "$t/measure" "$here/measure.c" -lX11 -lXdamage
[ -x "$t/enter" ] || cc -O2 -Wall -Wextra -o "$t/enter" "$here/enter.c" -lX11 -lXtst
tmp=$(mktemp -d) && trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/bin" && ln -s "$t/enter" "$tmp/bin/stamp"
export ENTER_STAMP=$tmp/t PATH="$tmp/bin:$PATH"
median() { sort -n | awk '{a[NR]=$1} END {print a[int((NR+1)/2)]}'; }

open_ms() { for _ in $(seq "$n"); do "$t/measure" 1300 "$@" | awk '{print $2}'; sleep 0.3; done | median; }
lanza_enter() {
    for _ in $(seq "$n"); do
        timeout 5 "$bin" commands & p=$!; sleep 0.4
        xdotool type --delay 20 stamp; sleep 0.2; "$t/enter" press "$tmp/t"; wait $p || true; sleep 0.2
    done | median
}
term_enter() {
    for _ in $(seq "$n"); do
        "$term" -e bash -i & p=$!; sleep 1.2
        xdotool type --delay 20 stamp; sleep 0.2; "$t/enter" press "$tmp/t"; kill $p; wait $p 2> /dev/null || true
    done | median
}
echo "path open_ms enter_ms"
echo "lanza $(open_ms "$bin" commands) $(lanza_enter)"
echo "$term+bash $(open_ms "$term" -e bash -i) $(term_enter)"
