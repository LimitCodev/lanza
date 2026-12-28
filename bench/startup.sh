#!/bin/bash
# Startup against rofi: runs bench/measure 10 times per launcher, prints the median of each column:
#   cmd map_ms ready_ms rss_kb hwm_kb cpu_ms_startup cpu_ms_per_s_idle threads children
# Usage: bench/startup.sh <lanza binary> [runs=10]. LANZA_BACKEND and LANZA_SCALE pass through to lanza.
set -eu
unset WAYLAND_DISPLAY # Else lanza opens there, not on X11.
bin=$1 n=${2:-10}
here=$(dirname "$0") med=$(dirname "$0")/../target/measure
[ -x "$med" ] || cc -O2 -Wall -Wextra -o "$med" "$here/measure.c" -lX11 -lXdamage
median() {
    local name=$1; shift
    for _ in $(seq "$n"); do "$med" 1300 "$@"; sleep 0.3; done |
        awk -v name="$name" '{for (i = 1; i <= NF; i++) c[i][NR] = $i} END {
            printf "%s", name
            for (i = 1; i <= NF; i++) { asort(c[i]); printf " %s", c[i][int((NR + 1) / 2)] }
            print "" }'
}
median lanza "$bin"
command -v rofi > /dev/null && median rofi rofi -show drun
