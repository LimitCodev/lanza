#!/bin/bash
# Cost of one keystroke: lanza opens, 60 keys are typed (15 × "f i r BackSpace"), and the CPU time each process spent
# (ns from /proc/PID/schedstat) is divided by 60. Prints one line, the median of the runs:
#   scale backend lanza_us xorg_us picom_us gpu_% gpu_idle_% rss_kb syscalls_per_key paint_us put_us
# Usage: bench/keys.sh <lanza binary> <scale> <cpu|xrender> [runs=5]
# Needs xdotool and a running X server; picom and the amdgpu busy counter are optional (printed as -).
set -eu
unset WAYLAND_DISPLAY # Else lanza opens there, not on X11.
bin=$1 scale=$2 backend=$3 n=${4:-5}
tmp=$(mktemp -d) && trap 'rm -rf "$tmp"' EXIT
ns() { [ -n "$1" ] && awk '{print $1}' "/proc/$1/schedstat" || echo 0; }
X=$(pgrep -o Xorg || pgrep -o X) P=$(pgrep -o picom || true)
gpu=$(compgen -G "/sys/class/drm/card*/device/gpu_busy_percent" | head -1 || true)
keys=()
for _ in $(seq 15); do keys+=(f i r BackSpace); done
mean() { awk '{s+=$1; n++} END {printf "%.1f", n ? s/n : 0}' "$1"; }
# Samples the GPU busy counter every 20 ms into $1 in the background; stop stops it. No counter, no samples.
sample() { S=; [ -z "$gpu" ] && return; while :; do cat "$gpu"; sleep 0.02; done > "$1" & S=$!; }
stop() { [ -n "$S" ] && kill "$S"; wait "$S" 2> /dev/null || true; }
# timeout: if Escape is ever missed, lanza still lets go of the keyboard within 15 s.
run() { LANZA_SCALE=$scale LANZA_BACKEND=$backend LANZA_TRACE=1 timeout 15 "$@" 2> "$tmp/trace" & }

for _ in $(seq "$n"); do
    sample "$tmp/idle"; sleep 0.3; stop
    run "$bin"; T=$!; sleep 0.5; L=$(pgrep -P $T)
    l0=$(ns "$L") x0=$(ns "$X") p0=$(ns "$P"); : > "$tmp/trace"
    sample "$tmp/gpu"
    xdotool key --delay 25 "${keys[@]}"; sleep 0.2
    l1=$(ns "$L") x1=$(ns "$X") p1=$(ns "$P"); stop
    rss=$(awk '/VmRSS/{print $2}' "/proc/$L/status")
    xdotool key Escape; wait $T || true
    tr=$(awk '/^T /{print $2, $3}' "$tmp/trace" | sort -n | awk '{a[NR]=$1; b[NR]=$2} END {print a[int((NR+1)/2)], b[int((NR+1)/2)]}')
    echo "$(( (l1-l0)/60000 )) $(( (x1-x0)/60000 )) $(( P ? (p1-p0)/60000 : 0 )) $(mean "$tmp/gpu") $(mean "$tmp/idle") $rss $tr"
done > "$tmp/runs"

# Syscalls per key: one run traced with no keys and one with the 60; the difference over 60.
syscalls() {
    run strace -f -c -o "$tmp/st" "$bin"; T=$!; sleep 1
    [ "$1" = 1 ] && xdotool key --delay 25 "${keys[@]}" && sleep 0.2
    xdotool key Escape; wait $T || true
    awk '$NF=="total"{print $4}' "$tmp/st"
}
sc=$(( ($(syscalls 1) - $(syscalls 0)) / 60 ))

# Median of each column across runs.
for c in 1 2 3 4 5 6 7 8; do
    cut -d' ' -f$c "$tmp/runs" | sort -n | awk '{a[NR]=$1} END {printf "%s ", a[int((NR+1)/2)]}'
done | awk -v e="$scale" -v d="$backend" -v sc="$sc" '{print e, d, $1, $2, $3, $4, $5, $6, sc, $7, $8}'
