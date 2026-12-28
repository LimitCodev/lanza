#!/bin/bash
# End-to-end tests on a private Xvfb: lanza is driven with xdotool, as a user would, and nothing it starts may outlive
# it. Also checks the MIT-SHM fallback (a second Xvfb without the extension) and runs parity.sh there.
# Usage: lanza/tests/e2e.sh [lanza binary]   Needs Xvfb, xdotool, python3 and ImageMagick; skips with a message when Xvfb is missing.
set -u
bin=$(realpath "${1:-target/release/lanza}")
here=$(dirname "$(realpath "$0")")
command -v Xvfb > /dev/null || { echo "e2e: skipped, Xvfb is not installed"; exit 0; }
export LC_ALL=C LANZA_FONT=$here/fonts/DejaVuSansMono.ttf
tmp=$(mktemp -d)
fails=0 xvfb=
trap 'kill $xvfb 2> /dev/null; rm -rf "$tmp"' EXIT

# Starts Xvfb on a free display with the extra arguments given and exports DISPLAY.
xstart() {
    [ -n "$xvfb" ] && kill $xvfb && wait $xvfb 2> /dev/null
    Xvfb -displayfd 3 -screen 0 1280x800x24 -nolisten tcp "$@" 3> "$tmp/display" 2> /dev/null &
    xvfb=$!
    for _ in $(seq 50); do [ -s "$tmp/display" ] && break; sleep 0.1; done
    DISPLAY=:$(cat "$tmp/display")
    export DISPLAY
}

ok() { echo "ok   $1"; }
fail() { echo "FAIL $1: $2"; fails=$((fails + 1)); }

# run NAME STDIN EXPECTED_OUT EXPECTED_RC ARGS... -- KEYS...: starts lanza, types KEYS once its window shows, then
# checks stdout, the exit code and that no lanza process is left.
run() {
    local name=$1 input=$2 want_out=$3 want_rc=$4
    shift 4
    local args=()
    while [ "$1" != -- ]; do args+=("$1"); shift; done
    shift
    printf '%b' "$input" | timeout 10 "$bin" "${args[@]}" > "$tmp/out" 2> "$tmp/err" &
    local pid=$!
    if ! timeout 5 xdotool search --sync --classname '^lanza$' > /dev/null; then
        fail "$name" "no window ($(cat "$tmp/err"))"
        kill $pid 2> /dev/null
        wait $pid 2> /dev/null
        return
    fi
    for k in "$@"; do
        case $k in
            type:*) xdotool type --delay 20 "${k#type:}" ;;
            codes:*) read -ra codes <<< "${k#codes:}"; "$here/press.py" "${codes[@]}" ;;
            *) xdotool key "$k" ;;
        esac
    done
    wait $pid
    local rc=$?
    local out
    out=$(cat "$tmp/out")
    if [ "$out" != "$want_out" ] || [ $rc != "$want_rc" ]; then
        fail "$name" "got '$out' rc $rc, want '$want_out' rc $want_rc; stderr: $(cat "$tmp/err")"
    elif pgrep -f "^$bin" > /dev/null; then
        fail "$name" "a lanza process is still alive"
    else
        ok "$name"
    fi
}

xstart
run dmenu_picks 'uno\ndos\ntres\n' dos 0 dmenu -- type:do Return
run dmenu_esc 'uno\ndos\n' '' 1 dmenu -- Escape
run dmenu_empty_stdin '' hola 0 dmenu -- type:hola Return
run dmenu_moves 'uno\ndos\ntres\n' tres 0 dmenu -- Down Down Return
run dmenu_no_match 'uno\ndos\n' zzz 0 dmenu -- type:zzz Return
run dmenu_shift_enter 'uno\ndos\n' un 0 dmenu -- type:un shift+Return
run dmenu_not_utf8 'uno\n\0351\ntres\n' tres 0 dmenu -- End Return
# A slow producer: no window, and so no keyboard taken, until the last line is in.
(sleep 1.2; echo uno) | timeout 10 "$bin" dmenu > "$tmp/out" 2> "$tmp/err" & pid=$!
sleep 0.6
early=$(xdotool search --classname '^lanza$' 2> /dev/null)
timeout 5 xdotool search --sync --classname '^lanza$' > /dev/null && xdotool key Return
wait $pid
if [ -z "$early" ] && [ "$(cat "$tmp/out")" = uno ]; then ok dmenu_slow_stdin
else fail dmenu_slow_stdin "window before the lines: '$early', out '$(cat "$tmp/out")'"; fi
out=$(timeout 5 script -qec "'$bin' dmenu" /dev/null < /dev/null; echo "rc $?")
if grep -q 'stdin is a terminal' <<< "$out" && grep -q 'rc 2' <<< "$out"; then ok dmenu_terminal; else fail dmenu_terminal "$out"; fi
out=$(echo | timeout 5 "$bin" dmenu -P 2>&1; echo "rc $?")
if grep -q 'cannot hide' <<< "$out" && grep -q 'rc 2' <<< "$out"; then ok dmenu_password; else fail dmenu_password "$out"; fi
for scale in 1 2; do
    if out=$(LANZA_SCALE=$scale bash "$here/parity.sh" "$bin" xrender $scale 2>&1); then ok "parity xrender x$scale"
    else fail "parity xrender x$scale" "$out"; fi
done

# What each layout types, by the codes of the keys: 24 is q in English, 46 l, 79 the 7 of the keypad, 36 Enter. 135, Menu, goes to
# the next layout. Without -noreset the server forgets them when the last program leaves it.
xstart -noreset
layout() { setxkbmap -layout "$1" -option '' -option grp:menu_toggle; }
layout ru; run layout_ru 'дом\nйод\n' йод 0 dmenu -- 'codes:24 36'
layout gr; run layout_gr 'ένα\nδύο\n' δύο 0 dmenu -- 'codes:40 36'
layout tr; run layout_tr '' ı 0 dmenu -- 'codes:31 36'
layout pl; run layout_altgr '' łŁ 0 dmenu -- 'codes:108+46 108+50+46 36'
layout us,gr,ru; run layout_second_and_third '' 'q;йq' 0 dmenu -- 'codes:24 135 24 135 24 135 24 36'
layout us,ru; run layout_shortcut_in_russian '' q 0 dmenu -- 'codes:135 24 37+25 135 24 36'
run keypad '' 7 0 dmenu -- 'codes:77 79 77 36'
run keypad_moves 'uno\ndos\ntres\n' dos 0 dmenu -- 'codes:88 36'

xstart -extension RENDER
run xrender_without_extension 'uno\n' uno 0 dmenu -- Return
if grep -q 'using cpu' "$tmp/err"; then ok "xrender_without_extension_warns"
else fail "xrender_without_extension_warns" "no warning: $(cat "$tmp/err")"; fi

[ $fails = 0 ] && echo "e2e: all passed" || echo "e2e: $fails failed"
exit $((fails > 0))
