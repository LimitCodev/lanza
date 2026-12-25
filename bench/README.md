# bench

Measurements against a running X server. They type into the real screen and grab the keyboard for a few seconds:
don't touch the keyboard while they run. Each lanza they start has a `timeout`, so a missed Escape can't keep the
grab.

| Script | Measures | Needs |
|---|---|---|
| `keys.sh <bin> <scale> <cpu\|xrender> [runs=5]` | CPU time per keystroke of lanza, Xorg and picom (from `/proc/PID/schedstat`), GPU busy %, RSS, syscalls per key, paint and send µs | xdotool, strace; picom and an amdgpu `gpu_busy_percent` are optional |
| `startup.sh <bin> [runs=10]` | time to a mapped and to a fully drawn window, memory and CPU at startup, against `rofi -show drun` | a C compiler, libX11, libXdamage |
| `measure.c` | what `startup.sh` runs: one launcher, one line of numbers | libX11, libXdamage |
| `vs-terminal.sh <bin> [terminal=alacritty] [runs=7]` | lanza's commands mode against typing into bash in a new terminal: open to drawn, and Return to the picked program running | xdotool, libXtst |
| `enter.c` | what `vs-terminal.sh` runs: sends Return through XTest and waits for a stamp program to write the time | libX11, libXtst |
| `../lanza/tests/parity.sh <bin> <backend> [scale]` | a backend's window against cpu's, pixel by pixel | xdotool, ImageMagick |

`LANZA_TRACE=1` makes lanza print `T <paint µs> <send µs>` to stderr per frame; `keys.sh` reads it.

Every number is a median of the runs. Results and method: [docs/measurements.md](../docs/measurements.md).
