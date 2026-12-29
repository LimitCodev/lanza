#!/bin/bash
# End-to-end tests on a private Xvfb: lanza is driven with xdotool, as a user would, and nothing it starts may outlive
# it. Also checks the MIT-SHM fallback (a second Xvfb without the extension) and runs parity.sh there.
# Usage: lanza/tests/e2e.sh [lanza binary]   Needs Xvfb, xdotool, python3 and ImageMagick; skips with a message when Xvfb is missing.
set -u
bin=$(realpath "${1:-target/release/lanza}")
here=$(dirname "$(realpath "$0")")
command -v Xvfb > /dev/null || { echo "e2e: skipped, Xvfb is not installed"; exit 0; }
unset WAYLAND_DISPLAY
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
            wait) sleep 0.2 ;; # Another program answers.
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
ln -s "$bin" "$tmp/dmenu"
lanza=$bin bin=$tmp/dmenu
run dmenu_by_its_name 'uno\ndos\n' dos 0 -i -l 10 -- type:do Return
bin=$lanza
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
# Of two passwords of one length nothing is left that tells them apart, nor on the screen (golden.rs).
for word in qxj wvk; do
    XDG_CACHE_HOME=$tmp/$word XDG_STATE_HOME=$tmp/$word LANZA_TRACE=1 run "password_$word" 'uno\n' $word 0 dmenu -P -p pass -- type:$word Return
    # A line for each frame, with its times.
    sed 's/^T [0-9]* [0-9]*$/T/' "$tmp/err" | sort -u > "$tmp/$word/stderr"
done
if [ -s "$tmp/qxj/lanza/glyphs" ] && diff -r "$tmp/qxj" "$tmp/wvk" > /dev/null; then ok password_leaves_nothing
else fail password_leaves_nothing "$(find "$tmp/qxj" -type f; diff -r "$tmp/qxj" "$tmp/wvk")"; fi
run password_empty '' '' 0 dmenu -P -- Return
out=$(echo uno | timeout 5 "$bin" dmenu -format i 2>&1; echo "rc $?")
if grep -q 'text of the one line.*: -format' <<< "$out" && grep -q 'rc 2' <<< "$out"; then ok dmenu_only_text; else fail dmenu_only_text "$out"; fi
for scale in 1 2; do
    if out=$(LANZA_SCALE=$scale bash "$here/parity.sh" "$bin" xrender $scale 2>&1); then ok "parity xrender x$scale"
    else fail "parity xrender x$scale" "$out"; fi
done

# client ARGS...: starts press.py as another program on the screen, $other, and waits until it is ready.
client() {
    rm -f "$tmp/client"
    "$here/press.py" "$@" > "$tmp/client" & other=$!
    for _ in $(seq 50); do [ -s "$tmp/client" ] && break; sleep 0.05; done
}
# Not picked, it would stay open, and `run` would end it: 124.
client window $'caf\xe9 without its new name'
run windows_older_title '' '' 0 windows -- type:cafe Return
kill $other; wait $other 2> /dev/null

client own $'dos\nuno' $'tres\nuno'
run paste_clipboard 'uno\ndos\ntres\n' tres 0 dmenu -- ctrl+v wait Return
run paste_primary 'uno\ndos\ntres\n' dos 0 dmenu -- shift+Insert wait Return
run paste_as_in_dmenu 'uno\n' 'x dostres' 0 dmenu -- type:'x ' ctrl+y wait ctrl+shift+y wait Return
run paste_password '' tres 0 dmenu -P -- ctrl+v wait Return
kill $other; wait $other 2> /dev/null
run paste_of_nobody 'uno\n' uno 0 dmenu -- ctrl+v wait Return
# 4 KB at most, and no half of a letter.
many() { printf 'a'; printf 'é%.0s' $(seq "$1"); }
client own '' "$(many 3000)"
run paste_cut '' "$(many 2047)" 0 dmenu -- ctrl+v wait Return
kill $other; wait $other 2> /dev/null

# Fake terminals that write down what they are given, on a PATH with nothing else, and picks that do not start: the window
# stays and says why.
mkdir -p "$tmp"/{term,none,data/applications}
# shellcheck disable=SC2016
printf '#!/bin/sh\necho "${0##*/} $*" >> "%s/ran"\n' "$tmp" > "$tmp/term/xterm"; chmod 755 "$tmp/term/xterm"
cp "$tmp/term/xterm" "$tmp/term/mine"; cp "$tmp/term/xterm" "$tmp/term/zztool"
entry() { printf '[Desktop Entry]\nType=Application\nName=%s\nExec=%s\n%s\n' "$2" "$3" "$4" > "$tmp/data/applications/$1.desktop"; }
entry in "Zz Inside" "zztool one" Terminal=true
entry lost "Zz Lost" zztool Path=/nope
# on PATH_DIR TERMINAL NAME WANT_RC WANT_RAN WANT_ERR KEYS...: picks from the apps, with only PATH_DIR to look for programs.
on() {
    local dir=$1 term=$2 name=$3 rc=$4 ran=$5 err=$6 before=$fails real=$bin
    local bin=$tmp/launch
    shift 6
    printf '#!/bin/sh\nPATH=%s TERMINAL=%s exec %s "$@"\n' "$tmp/$dir" "$term" "$real" > "$bin"; chmod 755 "$bin"; : > "$tmp/ran"
    XDG_DATA_HOME=$tmp/data XDG_DATA_DIRS=$tmp/none XDG_CACHE_HOME=$tmp/cache XDG_STATE_HOME=$tmp/state run "$name" '' '' "$rc" -- "$@"
    for _ in $(seq 20); do [ "$(cat "$tmp/ran")" = "$ran" ] && break; sleep 0.05; done
    [ "$fails" = "$before" ] || return
    [ "$(cat "$tmp/ran")" = "$ran" ] || fail "${name}_ran" "$(cat "$tmp/ran")"
    [ -z "$err" ] || grep -q "$err" "$tmp/err" || fail "${name}_says" "$(cat "$tmp/err")"
}
on term '' terminal_found 0 'xterm -e zztool one' '' type:inside Return
on term mine terminal_chosen 0 'mine -e zztool one' '' type:inside Return
on term mine terminal_asked 1 '' 'no such directory: /nope' type:lost ctrl+Return Escape
on none '' terminal_none 1 '' 'no terminal found' type:inside Return Escape
on term '' error_then_another 0 'xterm -e zztool one' 'no such directory' type:lost Return ctrl+u type:inside Return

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

xstart -extension RANDR
run randr_missing 'uno\ndos\n' dos 0 dmenu -- type:do Return

[ $fails = 0 ] && echo "e2e: all passed" || echo "e2e: $fails failed"
exit $((fails > 0))
