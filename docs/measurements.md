# Measurements

2026-12-17 · AMD Ryzen 7 5825U, Radeon Barcelo iGPU (glamor) · Arch Linux, kernel 7.3.6 · xorg-server 21.1.26 · picom
v13 · i3 · eDP 1920×1080, 344×193 mm · rustc 1.100.0, release profile (LTO fat, one codegen unit) · rofi 2.1.1.

## Per keystroke

`bench/keys.sh <bin> <scale> <backend> 5`: 60 keys (15 × `f i r BackSpace`), 25 ms apart, while lanza lists the
apps. CPU time in µs per key, median of 5 runs. "Total" is lanza + Xorg + picom: the work the keystroke costs the
machine, not only lanza's share.

| scale | backend | lanza | Xorg | picom | total | GPU busy % | RSS KB | syscalls/key |
|---|---|---|---|---|---|---|---|---|
| 1 | cpu | 386 | 945 | 620 | 1951 | 5.8 | 6728 | 19 |
| 1 | shm | 362 | 801 | 608 | 1771 | 5.9 | 6796 | 25 |
| 1 | xrender | 122 | 856 | 641 | **1619** | 5.7 | 6844 | 37 |
| 1.25 | cpu | 561 | 1055 | 608 | 2224 | 5.9 | 7292 | 20 |
| 1.25 | shm | 535 | 804 | 610 | 1949 | 6.1 | 7364 | 25 |
| 1.25 | xrender | 125 | 857 | 651 | **1633** | 6.1 | 7444 | 37 |
| 1.5 | cpu | 746 | 1164 | 583 | 2493 | 6.2 | 7944 | 22 |
| 1.5 | shm | 719 | 819 | 600 | 2138 | 6.0 | 8016 | 25 |
| 1.5 | xrender | 125 | 884 | 657 | **1666** | 6.3 | 8116 | 37 |
| 2 | cpu | 1236 | 1491 | 593 | 3320 | 6.6 | 9540 | 21 |
| 2 | shm | 1175 | 834 | 590 | 2599 | 6.8 | 9612 | 25 |
| 2 | xrender | 131 | 883 | 665 | **1679** | 7.4 | 9924 | 37 |

GPU busy at rest, sampled just before each run, was 5.5–7.3 %: no backend moves it beyond the noise.

Before damage tracking (every key repainted and sent the whole window) cpu cost 631 µs in lanza and 941 µs in Xorg at
scale 1, 1947 and 1629 at scale 2.

What the numbers say:

- cpu grows with the window's area: paint and PutImage both touch every pixel of the rows that changed.
- shm takes the copy through the socket out of Xorg's share; lanza still paints every pixel.
- xrender sends glyph ids and rectangles; its cost barely moves with scale. Its extra syscalls are one `ppoll` per
  request inside x11rb, about 15 µs of the 125.

## Startup

`bench/startup.sh <bin> 15`: from fork to the first MapNotify ("mapped"), and to the last drawing on the launcher's
windows before 200 ms without any, seen through XDamage ("drawn"). Median of 15, with warm caches
(`~/.cache/lanza/apps` and `~/.cache/lanza/glyphs` written by an earlier run).

| launcher | mapped ms | drawn ms | RSS KB | CPU ms | threads |
|---|---|---|---|---|---|
| lanza cpu | 1.0 | 2.9 | 3088 | < 10 | 1 |
| lanza shm | 1.0 | 3.4 | 3140 | < 10 | 1 |
| lanza xrender | 1.0 | 3.0 | 3180 | < 10 | 1 |
| rofi -show drun | 50.4 | 94.6 | 36400 | 130 | 24 |

CPU time comes from `/proc/PID/stat` in clock ticks (10 ms): lanza's startup is below one tick.

### What each change bought

Each row was measured against the binary of the row above it, in alternating rounds of 15 (lanza cpu, drawn ms):

| change | drawn ms | RSS KB | how it was found |
|---|---|---|---|
| base (task 7) | 5.7-5.9 | 6732 | |
| map the font file instead of reading it | 4.9 | 4672 | timing each startup phase: `fs::read` of the 2.5 MB font took 2.1 of 4.5 ms |
| link glibc statically | 4.4-4.6 | 3400 | no dynamic loader before `main` |
| rasterize common glyphs while the list loads | 4.1-4.3 | 3450 | the main thread waited 0.8 ms for the scan thread |
| cache the parsed `.desktop` files | 2.8-2.9 | 3400 | the scan (82 files, 245 KB) took 1.1-1.6 ms |
| cache the rasterized glyphs | 2.5-2.7 | 3160 | a cold frame painted in 0.85 ms, a warm one in 0.14 ms |

`round_rect` working out a corner row's middle coverage once took a full warm frame from 224 to 140 µs; it does not
show in the drawn time, which is still bound by the first frame on a cold process (about 0.7 ms painting in the
real run against 0.14 ms in a loop).

Outside lanza: picom with `vsync = true` adds up to one refresh (16.7 ms at 60 Hz) before anything is on the glass,
and picom's fade, when on, about 0.36 s. lanza cannot change either; turn fading off for it with a picom rule on
`class_g = 'lanza'`.

## Correctness of the backends

`tests/parity.sh` captures the window with each backend after typing `bra` and moving down a row, and counts the
pixels that differ from cpu's by more than 2/255. shm and xrender: 0 at scales 1, 1.25, 1.5 and 2. Drawing glyphs
in the wrong color makes it count 653 and fail.

## The app list

`scripts/apps-vs-glib.sh` compares the names lanza lists with the ones GLib's `g_app_info_should_show()` lists, the
freedesktop reference most toolkits use: 53 and 53, no difference. GLib's display name prefers `X-GNOME-FullName`
("Mozilla Firefox"); the script compares `Name`, the key the spec says to show.

`desktop-file-validate` on the 80 files in `/usr/share/applications` finds three with errors, and lanza handles each:

| file | error | lanza |
|---|---|---|
| `qemu.desktop` | no `Exec` and not `DBusActivatable` | skipped (it is also `NoDisplay`) |
| `brave-browser.desktop` | `MimeType` inside a `Desktop Action` group | only `[Desktop Entry]` is read |
| `thunar-bulk-rename.desktop` | an empty keyword in `Keywords[ca]` | empty keywords match nothing |
