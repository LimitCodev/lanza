#!/bin/bash
# parity.sh <bin> <backend> [scale]: the backend's window must look like cpu's: at most 0.1% of pixels may differ by
# more than 2/255. (A mean over the window is too weak: text in the wrong color moves it by under 1/255.)
# Needs a running X server ($DISPLAY), xdotool and ImageMagick. Types "bra" and moves down one row in both.
set -eu
unset WAYLAND_DISPLAY # Else lanza opens there, not on X11.
export LC_ALL=C
bin=$1 backend=$2 scale=${3:-1}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
shot() {
    LANZA_SCALE=$scale LANZA_BACKEND=$1 timeout 10 "$bin" 2> "$tmp/$1.err" &
    local w; w=$(timeout 5 xdotool search --sync --classname '^lanza$' | head -1)
    sleep 0.2; xdotool type --delay 30 bra; xdotool key Down; sleep 0.3
    import -window "$w" "$tmp/$1.png"
    xdotool key Escape; wait || true
}
shot cpu; shot "$backend"
if grep -q "using cpu" "$tmp/$backend.err"; then echo "FAIL: $backend fell back to cpu: $(cat "$tmp/$backend.err")"; exit 1; fi
n=$(compare -fuzz 0.8% -metric AE "$tmp/cpu.png" "$tmp/$backend.png" null: 2>&1 | cut -d' ' -f1)
total=$(identify -format '%[fx:w*h]' "$tmp/cpu.png")
echo "$backend scale $scale: $n of $total pixels differ by more than 2/255"
awk -v n="$n" -v t="$total" 'BEGIN{exit !(n <= t / 1000)}' || { echo "FAIL: more than 0.1%"; exit 1; }
