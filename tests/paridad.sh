#!/bin/bash
# paridad.sh <bin> <backend> [escala]: the backend's window must look like cpu's: at most 0.1% of pixels may differ by
# more than 2/255. (A mean over the window is too weak: text in the wrong color moves it by under 1/255.)
# Needs a running X server ($DISPLAY), xdotool and ImageMagick. Types "bra" and moves down one row in both.
set -eu
export LC_ALL=C
bin=$1 dib=$2 esc=${3:-1}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
shot() {
    LANZA_SCALE=$esc LANZA_BACKEND=$1 timeout 10 "$bin" 2> "$tmp/$1.err" &
    local w; w=$(timeout 5 xdotool search --sync --classname '^lanza$' | head -1)
    sleep 0.2; xdotool type --delay 30 bra; xdotool key Down; sleep 0.3
    import -window "$w" "$tmp/$1.png"
    xdotool key Escape; wait || true
}
shot cpu; shot "$dib"
if grep -q "using cpu" "$tmp/$dib.err"; then echo "FALLA: $dib cayó a cpu: $(cat "$tmp/$dib.err")"; exit 1; fi
n=$(compare -fuzz 0.8% -metric AE "$tmp/cpu.png" "$tmp/$dib.png" null: 2>&1 | cut -d' ' -f1)
total=$(identify -format '%[fx:w*h]' "$tmp/cpu.png")
echo "$dib escala $esc: $n de $total píxeles difieren en más de 2/255"
awk -v n="$n" -v t="$total" 'BEGIN{exit !(n <= t / 1000)}' || { echo "FALLA: más del 0.1%"; exit 1; }
