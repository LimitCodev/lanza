#!/bin/bash
# End-to-end tests on Wayland: lanza in a Sway without a screen, driven with wtype and point.py as a user would. The first frame is
# compared, pixel by pixel, with the one on X11. e2e.sh has what does not depend on the screen.
# Usage: lanza/tests/wayland.sh [lanza binary]   Needs sway, cage, wtype, grim, python3, xdotool, foot, Xvfb and ImageMagick; skips with a
# message when sway is missing.
set -u
bin=$(realpath target/release/lanza)
here=$(dirname "$(realpath "$0")")
command -v sway > /dev/null || { echo "wayland: skipped, sway is not installed"; exit 0; }
export LC_ALL=C.UTF-8 LANZA_FONT=$here/fonts/DejaVuSansMono.ttf LANZA_TRACE=1
unset DISPLAY WAYLAND_DISPLAY
tmp=$(mktemp -d)
export XDG_RUNTIME_DIR=$tmp/run HOME=$tmp WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
mkdir -m 700 "$tmp/run"
fails=0 sway='' keys=''
trap 'kill $sway $keys 2> /dev/null; [ -z "${KEEP:-}" ] || cp "$tmp"/*.png "$KEEP"; rm -rf "$tmp"' EXIT

ok() { echo "ok   $1"; }
fail() { echo "FAIL $1: $2"; fails=$((fails + 1)); }
same() { if [ "$2" = "$3" ]; then ok "$1"; else fail "$1" "got '$2', want '$3'"; fi; }
# Waits up to 5 s until a command succeeds.
until_() { for _ in $(seq 250); do "$@" > /dev/null 2>&1 && return; sleep 0.02; done; return 1; }

# A Sway with an output of 1280x800 pixels at the scale given.
start() {
    [ -n "$sway" ] && kill $keys $sway && wait $keys $sway 2> /dev/null
    rm -f "$tmp"/run/*
    printf 'output * resolution 1280x800 scale %s\noutput * bg #000000 solid_color\nxwayland disable\n' "$1" > "$tmp/config"
    sway -d -c "$tmp/config" 2> "$tmp/sway" & sway=$!
    # shellcheck disable=SC2016
    until_ sh -c 'ls "$XDG_RUNTIME_DIR"/wayland-? "$XDG_RUNTIME_DIR"/sway-ipc.*' || { cat "$tmp/sway"; exit 1; }
    WAYLAND_DISPLAY=$(basename "$(find "$tmp/run" -name 'wayland-?')")
    SWAYSOCK=$(find "$tmp/run" -name 'sway-ipc.*')
    export WAYLAND_DISPLAY SWAYSOCK
    until_ swaymsg -t get_outputs
    # A keyboard that stays, as on any machine: wtype types 4 ms after it plugs its own in, too soon to be asked for it.
    wtype -s 1000000 & keys=$!
    until_ sh -c 'swaymsg -t get_inputs | grep -q keyboard'
}

# open STDIN ARGS...: starts lanza and waits for its first frame. `ends` waits for its end: its code and its answer are $got.
open() {
    printf '%b' "$1" > "$tmp/in"; shift
    : > "$tmp/err"
    timeout 2 "$bin" "$@" < "$tmp/in" > "$tmp/out" 2> "$tmp/err" & pid=$!
    until_ grep -q '^T ' "$tmp/err"
    # Sway answers this after it has put the window up and given it the keyboard.
    [ -z "$sway" ] || swaymsg -t get_version > /dev/null
}
# shellcheck disable=SC2317
frames() { [ "$(grep -c '^T ' "$tmp/err")" -ge "$1" ]; }
ends() { wait $pid; got="$? $(cat "$tmp/out")"; }

# run NAME STDIN WANT KEYS...: what dmenu answers to the keys, as wtype takes them.
run() {
    local name=$1 want=$3
    open "$2" dmenu; shift 3
    WAYLAND_DEBUG=1 wtype "$@" 2> "$tmp/wtype"; echo "wtype $?" >> "$tmp/wtype"
    ends; same "$name" "$got" "$want"
}


busy=''
[ "$1" -gt 2 ] && { for _ in 1 2 3; do (while :; do :; done) & busy="$busy $!"; done; trap 'kill $busy $sway $keys; rm -rf "$tmp"' EXIT; }
start 1
n=0 bad=0 end=$((SECONDS + 600))
while [ $SECONDS -lt $end ] && [ $bad -lt 4 ]; do
    n=$((n + 1)); : > "$tmp/sway"; was=$fails
    if [ $((n % 2)) = 0 ]; then run alphabets 'año\nмир\nñu да\n' '0 ñu да' 'ñ да' -k Return > "$tmp/said"
    else run ctrl 'uno\ndos\n' '0 dos' xx -M ctrl w -m ctrl d -k Return > "$tmp/said"; fi
    if [ $fails != $was ]; then
        bad=$((bad + 1)); cat "$tmp/said"; echo "round $n"; echo "-- lanza"; tail -60 "$tmp/err"; echo "-- wtype"; tail -60 "$tmp/wtype"
        echo "-- sway"; tail -60 "$tmp/sway"
    fi
done
kill $busy 2> /dev/null
echo "RESULT rounds $n bad $bad"
