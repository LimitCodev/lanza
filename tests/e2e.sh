#!/bin/bash
# End-to-end tests on a private Xvfb: lanza is driven with xdotool, as a user would, and nothing it starts may outlive
# it. Also checks the MIT-SHM fallback (a second Xvfb without the extension) and runs tests/parity.sh there.
# Usage: tests/e2e.sh [lanza binary]   Needs Xvfb, xdotool and ImageMagick; skips with a message when Xvfb is missing.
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
for backend in shm xrender; do
    for scale in 1 2; do
        if out=$(LANZA_SCALE=$scale bash "$here/parity.sh" "$bin" $backend $scale 2>&1); then ok "parity $backend x$scale"
        else fail "parity $backend x$scale" "$out"; fi
    done
done

xstart -extension MIT-SHM
LANZA_BACKEND=shm run shm_without_extension 'uno\n' uno 0 dmenu -- Return
if grep -q 'MIT-SHM; using cpu' "$tmp/err"; then ok "shm_without_extension_warns"
else fail "shm_without_extension_warns" "no warning: $(cat "$tmp/err")"; fi

[ $fails = 0 ] && echo "e2e: all passed" || echo "e2e: $fails failed"
exit $((fails > 0))
