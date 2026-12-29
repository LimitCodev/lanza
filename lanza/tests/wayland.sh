#!/bin/bash
# End-to-end tests on Wayland: lanza in a Sway without a screen, driven with wtype and point.py as a user would. The first frame is
# compared, pixel by pixel, with the one on X11. e2e.sh has what does not depend on the screen.
# Usage: lanza/tests/wayland.sh [lanza binary]   Needs sway, cage, wtype, grim, python3, xdotool, foot, Xvfb and ImageMagick; skips with a
# message when sway is missing.
set -u
bin=$(realpath "${1:-target/release/lanza}")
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
    sway -c "$tmp/config" 2> "$tmp/sway" & sway=$!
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
    # Here, and not only by the process in the background: the frame of the one before is no frame of this one.
    : > "$tmp/err"
    timeout 10 "$bin" "$@" < "$tmp/in" > "$tmp/out" 2> "$tmp/err" & pid=$!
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
    wtype "$@"
    ends; same "$name" "$got" "$want"
}

start 1
run picks 'uno\ndos\ntres\n' '0 dos' 'do' -k Return
run escape 'uno\ndos\n' '1 ' -k Escape
run moves 'uno\ndos\ntres\n' '0 tres' -k Down -k Down -k Return
run shift_enter 'uno\ndos\n' '0 un' un -M shift -k Return
run ctrl 'uno\ndos\n' '0 dos' xx -M ctrl w -m ctrl d -k Return
run other_alphabets 'año\nмир\nñu да\n' '0 ñu да' 'ñ да' -k Return
# A held key repeats, by this end: after 600 ms, 25 times a second.
open "$(seq 40)" dmenu
wtype -P Down -s 1000 -p Down -k Return
ends; line=${got#0 }
if [ "${line:-0}" -ge 4 ] && [ "$line" -le 20 ]; then ok held_key; else fail held_key "$got"; fi

# Another key pressed and released meanwhile, one that types nothing, does not end it.
open "$(seq 40)" dmenu
wtype -P Down -s 700 -P Shift_L -p Shift_L -s 500 -p Down -k Return
ends; line=${got#0 }
if [ "${line:-0}" -ge 10 ] && [ "$line" -le 30 ]; then ok held_key_and_shift; else fail held_key_and_shift "$got"; fi

# A key binding works with lanza open: the second one ends, and the first is still there.
open 'uno\n' dmenu
same second_lanza "$(echo dos | timeout 3 "$bin" dmenu 2>&1; echo $?)" "$(printf 'lanza: could not grab the keyboard (another program holds it)\n2')"
wtype -k Return
ends; same first_lanza "$got" '0 uno'
: > "$tmp/err"
same one_after_another "$(printf 'uno\n' | "$bin" dmenu 2> "$tmp/err" & until_ frames 1; wtype -k Return; wait)" uno

# The same pixels as cpu on X11 (xrender rounds in its own way), for the first frame of a list and for the one after a key.
open 'uno\ndos\n' dmenu
until_ grim "$tmp/way1.png"; wtype -k Down; until_ frames 2; sleep 0.1; grim "$tmp/way2.png"
wtype -k Escape; ends
# shellcheck source=lanza/tests/xvfb.sh
. "$here/xvfb.sh"
xvfb "$tmp"; x=$xvfb
: > "$tmp/err"
LANZA_BACKEND=cpu timeout 5 "$bin" dmenu < "$tmp/in" 2> "$tmp/err" & pid=$!
until_ frames 1; sleep 0.2; import -window root "$tmp/x1.png"
xdotool key Down; until_ frames 2; sleep 0.1; import -window root "$tmp/x2.png"
kill $pid $x; wait $pid $x 2> /dev/null
unset DISPLAY
# Cut out: with an odd number of pixels left, Sway and lanza differ in the one above.
for n in 1 2; do
    for i in x way; do convert "$tmp/$i$n.png" -trim +repage "$tmp/$i$n-cut.png"; done
    same "frame_${n}_as_on_x11" "$(compare -metric AE "$tmp/x$n-cut.png" "$tmp/way$n-cut.png" null: 2>&1)" 0
done

# The frame is 640x373 in the middle of 1280x800, so its corner is at 320,213, and the second row 108 below that.
open 'uno\ndos\ntres\n' dmenu
"$here/point.py" 500 321 1280 800 click
ends; same click "$got" '0 dos'
open 'uno\ndos\ntres\n' dmenu
"$here/point.py" 500 321 1280 800 wheel
wtype -k Return
ends; same wheel "$got" '0 dos'
open 'uno\ndos\ntres\n' dmenu
for _ in 1 2; do "$here/point.py" 500 321 1280 800 wheel; done
wtype -k Return
ends; same unplugged_and_back "$got" '0 tres'

foot -T first sleep 60 2> /dev/null & a=$!
until_ sh -c 'swaymsg -t get_tree | grep -q "\"name\": \"first\""'
foot -T second sleep 60 2> /dev/null & b=$!
until_ sh -c 'swaymsg -t get_tree | grep -q "\"name\": \"second\""'
open '' windows
wtype first -k Return
ends
focused() { swaymsg -t get_tree | python3 -c 'import json, sys
def names(n): return [n["name"]] * n["focused"] + [m for c in n["nodes"] for m in names(c)]
print(*names(json.load(sys.stdin)))'; }
same windows "$got $(focused)" '0  first'
kill $a $b; wait $a $b 2> /dev/null

swaymsg output HEADLESS-1 disable > /dev/null
same no_monitor "$(timeout 5 "$bin" apps 2>&1; echo $?)" "$(printf 'lanza: Wayland: the compositor closed the window before it was shown\n2')"

same no_compositor "$(LANZA_BACKEND=wayland WAYLAND_DISPLAY=nosuch "$bin" 2>&1; echo $?)" \
    "$(printf 'lanza: no Wayland compositor at WAYLAND_DISPLAY\n2')"

# At one and a half, the frame takes as many pixels as on a monitor of that size with Xft.dpi 144, and a click falls where it shows.
start 1.5
open 'uno\ndos\ntres\n' dmenu
until_ grim "$tmp/big.png"
same scale "$(convert "$tmp/big.png" -fill black +opaque '#00E5FF' -trim -format '%wx%h' info:)" 960x563
"$here/point.py" 400 280 1280 800 click
ends; same click_scaled "$got" '0 dos'

open '' apps
kill $sway $keys; wait $sway $keys 2> /dev/null; sway='' keys=''
ends; same compositor_gone "$got" '2 '
# Where the compositor has no layer-shell and tells of no windows, as GNOME: a window, and what it lacks is told in it.
cat > "$tmp/plain.sh" <<'P'
until_() { for _ in $(seq 250); do "$@" > /dev/null 2>&1 && return; sleep 0.02; done; return 1; }
wtype -s 100000 & k=$!
go() { : > "$tmp/err"; "$bin" "$@" < "$tmp/in" > "$tmp/out" 2> "$tmp/err" & pid=$!; until_ grep -q '^T ' "$tmp/err"; sleep 0.2; }
go dmenu; wtype 'do' -k Return; wait $pid; echo "$? $(cat "$tmp/out")"
go commands; wtype -k Tab; sleep 0.2; wtype -k Escape; wait $pid; echo "$?"
kill $k
P
printf 'uno\ndos\n' > "$tmp/in"
same plain_window "$(export bin tmp; unset WAYLAND_DISPLAY; timeout 20 cage -- bash "$tmp/plain.sh" 2> /dev/null)" "$(printf '0 dos\n0')"

if pgrep -f "^$bin" > /dev/null; then fail left "a lanza process is still alive"; else ok nothing_left; fi
[ $fails = 0 ] && echo "wayland: all passed" || echo "wayland: $fails failed"
exit $((fails > 0))
