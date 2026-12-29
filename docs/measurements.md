# Measurements

2026-12-17 · AMD Ryzen 7 5825U, Radeon Barcelo iGPU (glamor) · Arch Linux, kernel 7.3.6 · xorg-server 21.1.26 · picom
v13 · i3 · eDP 1920×1080, 344×193 mm · rustc 1.100.0, release profile (LTO fat, one codegen unit) · rofi 2.1.1.

## Per keystroke

`bench/keys.sh <bin> <scale> <backend> 5`: 60 keys (15 × `f i r BackSpace`), 25 ms apart, while lanza lists the
apps. CPU time in µs per key, median of 5 runs. "Total" is lanza + Xorg + picom: the work the keystroke costs the
machine, not only lanza's share.

| scale | backend | lanza | Xorg | picom | total | GPU busy % | RSS KB | syscalls/key |
|---|---|---|---|---|---|---|---|---|
| 1 | cpu | 356 | 933 | 594 | 1883 | 4.8 | 3180 | 19 |
| 1 | shm | 335 | 772 | 610 | 1717 | 4.8 | 3180 | 25 |
| 1 | xrender | 128 | 861 | 649 | **1638** | 5.2 | 3276 | 37 |
| 1.25 | cpu | 519 | 1027 | 579 | 2125 | 4.7 | 3700 | 19 |
| 1.25 | shm | 480 | 817 | 605 | 1902 | 5.3 | 3732 | 25 |
| 1.25 | xrender | 126 | 868 | 637 | **1631** | 4.9 | 3876 | 37 |
| 1.5 | cpu | 684 | 1145 | 571 | 2400 | 5.5 | 4336 | 19 |
| 1.5 | shm | 653 | 814 | 573 | 2040 | 5.3 | 4372 | 25 |
| 1.5 | xrender | 123 | 899 | 659 | **1681** | 5.9 | 4592 | 37 |
| 2 | cpu | 1147 | 1524 | 558 | 3229 | 6.2 | 5980 | 20 |
| 2 | shm | 1071 | 847 | 592 | 2510 | 6.0 | 6024 | 25 |
| 2 | xrender | 125 | 899 | 639 | **1663** | 6.6 | 6392 | 37 |

Measured again after the caches, the font map and static glibc (commit e8cbc8a): RSS while open fell by a third to a
half at every scale; per-key CPU is within noise of the first run. GPU busy at rest, sampled just before each run,
was 4.7-6.6 %: no backend moves it beyond the noise.

Before damage tracking (every key repainted and sent the whole window) cpu cost 631 µs in lanza and 941 µs in Xorg at
scale 1, 1947 and 1629 at scale 2.

What the numbers say:

- cpu grows with the window's area: paint and PutImage both touch every pixel of the rows that changed.
- shm takes the copy through the socket out of Xorg's share; lanza still paints every pixel.
- xrender sends glyph ids and rectangles; its cost barely moves with scale. Its extra syscalls are one `ppoll` per
  request inside x11rb, about 15 µs of the 125.

Decision: xrender is the default, the cheapest in total at every scale; cpu is kept as the fallback for an X server
without RENDER (`tests/e2e.sh` starts Xvfb with `-extension RENDER` and checks that lanza warns and still works). shm
was removed: never the cheapest per key, the slowest to open, and with cpu as the fallback it had no case left. The
binary lost 10 KB and x11rb's `shm` feature.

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

With xrender as the default, measured again after the scale changes (10 runs): default 3.3 ms drawn, cpu 2.9 ms,
rofi 93 ms; RSS 3.5 MB against 36 MB. xrender's 0.4 ms more to open is paid back by the second key at scale 1 and by
the first at scale 2.

### Round trips before the first frame

Timing each phase inside the process (median of 10, ms from the start of `main`) showed xrender's extra 0.4 ms was
`Render::new`: two round trips (RENDER's version, then its picture formats) plus a third, hidden one for RENDER's
opcode, since x11rb only asks for an extension's opcode on its first request. Three changes:

- RENDER's and RandR's opcodes are asked for first in `connect`, and RENDER's version and formats go with the other
  connect requests; their replies are read when the backend is built.
- The keyboard and pointer grabs are sent in `connect` too, before the window exists, and `create` flushes, so the
  server answers while lanza loads the font and the list.
- The keyboard grab's reply is read only after the first frame is on screen.

| phase (xrender) | before | after |
|---|---|---|
| backend built | 1.37 | 0.75 |
| first frame sent | 2.28 | 1.72 |

`bench/startup.sh`, 15 runs, alternating with the old binary: default **2.6 ms** drawn (was 3.2), cpu 2.9 ms. xrender
now opens faster than cpu as well as costing less per key.

The last change matters most in real use, which `bench/startup.sh` cannot see: started from i3's `Mod+d`, the
keyboard stays i3's until the `d` is released, and lanza used to wait for its grab before drawing. With an 80 ms key
press sent through xdotool and i3 (5 runs, ms from the key press):

| | lanza starts | first frame | keyboard grabbed |
|---|---|---|---|
| grab, then draw | 21 | 115-116 | 114-115 |
| draw, then grab | 21 | **22.5-23.5** | 114-115 |

So the window shows about 92 ms sooner, a whole key press. Keys typed before the grab holds were never lanza's either
way; the 21 ms before lanza starts are xdotool, i3 and `sh -c`.

Asking XKB for the keyboard map in place of the core protocol's table, which does not say whose each column is when there are two layouts, sends
two small requests more and waits for nothing more. In Xvfb, 50 starts of each in alternation, three rounds, means without the five
fastest and slowest: mapped 0.848, 0.845, 0.888 ms before and 0.860, 0.858, 0.895 after; drawn 1.820, 1.817, 1.897 and 1.855, 1.835, 1.885.
The binary is 1936 -> 1941 KB.

### Before `main`

std's own entry point ran 19 syscalls before lanza's first line: it reads `/proc/self/maps` (through glibc's
`pthread_getattr_np`, to find the main stack's guard page), asks for the CPU affinity, maps an 8 KB signal stack and
installs SIGSEGV and SIGBUS handlers for its "stack overflow" message, ignores SIGPIPE, and polls fds 0-2.
`#![no_main]` with a C `main` keeps only the fd check (`stdio_open`: one open, one close). Timed with a loop of
`posix_spawn` and `waitpid` (`lanza --version`, 3000 runs, 3 alternating rounds):

| entry | µs per process | syscalls |
|---|---|---|
| std `main` | 434-445 | 35 |
| C `main` | **380-382** | 16 |

`lanza query brave` (300 runs): 1.69 → 1.54 ms. Every start, with or without a window, saves the same.

Two behaviours change, both for the better: `lanza query ... | head -1` used to print "lanza: Broken pipe" and exit
2, and now ends on SIGPIPE (status 141) like any Unix tool; a stack overflow, which lanza's code has no recursion to
cause, is a plain SIGSEGV instead of std's message.

RSS of the binary's own mapped text varies between 0.8 and 1.6 MB from run to run with the state of the page cache
(the same file copied again maps twice the pages); the process's anonymous memory, 1.2 MB, is the stable number.

CPU time comes from `/proc/PID/stat` in clock ticks (10 ms): lanza's startup is below one tick.

### What each change bought

Each row was measured against the binary of the row above it, in alternating rounds of 15 (lanza cpu, drawn ms):

| change | drawn ms | RSS KB | how it was found |
|---|---|---|---|
| base | 5.7-5.9 | 6732 | |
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
`class_g = 'Lanza'`.

## Against a terminal

`bench/vs-terminal.sh target/release/lanza alacritty 7`: the same program (a stamp that writes the time) started two
ways: through lanza's commands mode, and by typing its name into bash in a new alacritty 0.17 window, with the
user's own `~/.bashrc`. "Open" is fork to the window drawn and quiet; "Enter" is the Return key, sent through XTest,
to the program's first instruction. Median of 7 (open: of 9).

| path | open ms | Enter ms | RSS while open |
|---|---|---|---|
| lanza commands | 4.5 | **1.13** | 3.1 MB |
| alacritty + bash | 124-138 | 1.58 | 103 MB |

Enter includes the X server delivering the key, lanza ranking the query, and `posix_spawn`; for bash, alacritty
reading the key, writing it to the pty, readline, `fork` and `exec`.

The commands mode stat'ed every one of 3400 `PATH` entries on each start: 11.2 ms. With the `PATH` cache
([caches.md](caches.md)) 4.5 ms; folding ASCII names with one lowercase call instead of a char at a time took
building its 3304 items from 0.9 to 0.6 ms.

## `lsinstalled`

`posix_spawn` to `wait4`, median of 400 runs each (40 for the last three), in alternating rounds with the command it
replaces, `lanza query`:

| command | wall ms | CPU ms |
|---|---|---|
| `/bin/true` | 0.81 | 0.66 |
| `which brave` | 0.79 | 0.64 |
| `lanza query brave` (before) | 2.04 | 1.91 |
| `lsinstalled brave` | **1.14** | 1.00 |
| `lsinstalled git jq rg python3 node docker make curl` | **1.30** | 1.16 |
| `lanza query ripgrep` (before, by package name) | 2.29 | 2.16 |
| `lsinstalled ripgrep` | 2.12 | 1.96 |
| `lsinstalled zlib` (a package without programs) | 1.98 | 1.85 |
| `lanza query zzz` (before, no match) | 2.05 | 1.90 |
| `lsinstalled zzz` (missing) | 2.14 | 1.99 |
| `lanza query -a` (before, 3355 lines) | 14.03 | 13.79 |
| `lsinstalled --all` | 13.22 | 13.00 |
| `pacman -Qo /usr/bin/brave` | 18.02 | 17.76 |

What changed: an exact name used to load every app and program to rank them; now it is looked for in the `PATH`
directories first, and the lists are read only for the names not found there.

Checked against pacman on the same machine: all 1344 installed packages asked by name in one call, none reported
missing, every `pkg` line with pacman's version, and the 194 programs with an owner with the owner `pacman -Qo` gives.

## `lanza query`, which `lsinstalled` replaced

40 runs each, median, from Python's `subprocess.run` (process start included), user and system CPU from
`getrusage`:

| command | wall ms | user ms | sys ms |
|---|---|---|---|
| `/bin/true` | 0.48 | 0.26 | 0.16 |
| `which brave` | 0.85 | 0.30 | 0.45 |
| `lanza query brave`, JSON without packages (before) | 2.17 | 1.31 | 1.03 |
| `lanza query brave`, TSV with package and version | 1.95 | 1.05 | 0.84 |
| `lanza query zzz` (no match) | 1.54 | 0.97 | 0.52 |
| `lanza query -a` (3355 lines, all with owners) | 11.5 | 5.2 | 6.2 |
| first call after a package changed (owners rebuilt) | 39 | 26 | 14 |

From a bash loop, 30 runs: `pacman -Qo /usr/bin/brave` 15 ms, `pacman -Qs brave` 24 ms. Adding the package and
version cost nothing in the end: building no item for a program whose name cannot match paid for reading the owners.
The owners cache is read in one pass that keeps only the printed paths (a full table cost 1.2 ms more), and each
directory is resolved once.

Output size, which is what an agent pays for: `brave` 162 bytes as TSV, 388 as JSON (296 before, without packages);
`git` 636 and 1387.

## Scale

A desktop has about 3 000 programs; a machine with many toolchains or a Nix profile can have tens of thousands.
`tests/scale.rs` (run with `cargo test --release --test scale -- --ignored --nocapture`) builds 3 000, 30 000 and
300 000 program items and types `fire git` a key at a time, as the launcher does:

| programs | build items ms | typing 8 keys, total ms | slowest key ms | RSS MB |
|---|---|---|---|---|
| 3 000, before | 0.7 | 1.0 | 0.14 | 0.8 |
| 3 000, after | 0.5 | 0.17 | 0.05 | 0.8 |
| 30 000, before | 6.3 | 9.9 | 1.4 | 7.8 |
| 30 000, after | 4.3 | 1.5 | 0.53 | 6.9 |
| 300 000, before | 88.6 | 110 | 15.1 | 77.8 |
| 300 000, after | 64.0 | 16.6 | 6.6 | 68.7 |

What changed:
- each key searches only the previous matches when the query grew (typing can only drop matches); a property test
  checks this equals a full search after any keys, and fails when the narrowing ignores a deleted char;
- ranking puts matches in one bucket per tier, filled in name order, and sorts only the few items ever picked: linear
  instead of a sort (300 000 items: 4.7 to 0.8 ms);
- a program whose folded name equals its name (all lowercase ASCII, nearly all) keeps one string, not two, and no
  history key (found by name instead): one allocation fewer each.

Tried and dropped: a byte-at-a-time substring search instead of `str::find`, no faster (5.5 ms for 300 000 names
either way).

`lanza query` against a fake `PATH` of hard links (the `PATH` cache warm):

| programs | before ms | after ms |
|---|---|---|
| 30 000 | 13.7 | 4.7 |
| 300 000 | 185 | 43 |

The `PATH` cache is now written sorted, so loading it needs no sort, and `query` builds no item for a name that
cannot match. The first run, which reads every directory entry, takes 65 ms for 30 000 programs and 0.8 s for
300 000.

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

## Package databases and stamps

`lsinstalled` before and after reading apk, dpkg's journal and the owners of links and apps, in alternating rounds, each
version with a cache directory of its own; medians of 300 to 400 runs, 60 for `--all`, 15 for the rebuild:

| command | before ms | after ms |
|---|---|---|
| `lsinstalled brave` | 0.83 | 0.91 |
| eight programs | 1.01 | 1.06 |
| `lsinstalled ripgrep` (a package name) | 1.70 | 1.77 |
| `lsinstalled zzz` (missing) | 1.75 | 1.83 |
| `lsinstalled --all` | 11.49 | 11.99 |
| the package cache rebuilt | 40.5 | 39.6 |

What it costs is what it answers: four more stamps per call (dpkg's journal and diversions, apk's two places), and for `--all` a
second pass for the links no package owns. Two mistakes on the way, found by counting system calls: the clock read once
per stamp instead of once per scan (110 reads, 0.2 ms, on a machine whose clock source is `hpet`), and copying 20 MB of
file lists already known to be UTF-8 (12 ms of the rebuild).

Checked against each package manager, every installed package asked by name: none missing and no version different in
Arch (1344 packages), Alpine 3.25 (131), Debian 13 (78) and Ubuntu 24.04 (92). The owners of the first 150 programs of
`--all` equal `apk info -W` in Alpine and `dpkg -S` in the other two, but for `awk`: dpkg says nobody owns that link,
`lsinstalled` says `mawk`.

## Reading and writing files others may have made

Before and after checking each file read (regular, not too large, its owner) and creating the caches exclusively, in the
same alternating rounds:

| command | before ms | after ms |
|---|---|---|
| `lsinstalled brave` | 0.93 | 0.97 |
| eight programs | 1.10 | 1.13 |
| `lsinstalled ripgrep` (a package name) | 1.89 | 1.90 |
| `lsinstalled --all` | 12.81 | 12.89 |
| the package cache rebuilt | 42.2 | 40.7 |

## The launcher: whole names first, a history that forgets, stdin before the window

Against the binary before, alternating, medians of 24 starts on Xvfb in a container (4 CPUs), so not comparable with the
laptop's own numbers above:

| | before | after |
|---|---|---|
| `lanza apps`, start to drawn | 3.0 ms | 2.9 ms |
| `lanza commands`, start to drawn | 2.8 ms | 2.8 ms |
| ordering 1248 matches of 3000 names | 5-6 µs | 8 µs |
| ordering 122 222 matches of 300 000 names | 0.9-1.1 ms | 2.3-2.5 ms |

## Looking inside the program of an answer

Reading the first bytes of each program named, and asking the kernel about its permissions, in alternating rounds:

| command | before ms | after ms |
|---|---|---|
| `lsinstalled brave` | 1.00 | 1.03 |
| eight programs | 1.16 | 1.25 |
| `lsinstalled ripgrep` (a package name) | 1.94 | 1.96 |
| `lsinstalled --all` | 12.74 | 12.90 |

`--all` does not look inside: asking the kernel about each of 3304 programs alone took it to 16.1 ms.

Every program on `PATH` asked by name, on Arch (3304), Debian 13 (336), Alpine (318) and Ubuntu 24.04 (595): none was said
not to run. Nine files made to fail or to run, started for real in the last three: each answer matched the kernel's.

## Rebuilding less, and once

Alternating rounds, each version with its own cache; medians:

| | before | after |
|---|---|---|
| `lsinstalled git` | 0.90 ms | 0.62 ms |
| eight programs | 1.13 ms | 0.87 ms |
| `lsinstalled ripgrep` (a package name) | 1.80 ms | 1.81 ms |
| `lsinstalled --search zz` | 1.41 ms | 1.44 ms |
| the same, from two `PATH`s in turn | 7.90 ms | 1.51 ms |
| the same, after a change in a small `PATH` directory | 9.09 ms | 2.29 ms |
| `lsinstalled --all` | 11.63 ms | 11.64 ms |
| 8 calls at once without the package cache: CPU, last answer | 401 ms, 52 ms | 45 ms, 49 ms |
| 40 calls at once | 3122 ms, 209 ms | 67 ms, 54 ms |

The launcher, in a container on Xvfb, medians of 24: apps 2.5 and 2.5 ms to drawn, commands 2.5 and 2.5 ms.

## rpm's packages

Read from the database's own file, 8 MB on Fedora 45's container image: 148 packages in 10.4 ms the first time, then from
the cache as the others. AlmaLinux 9: 159 packages in 6.5 ms. On Arch, two more stamps per call: one name 0.58 -> 0.60 ms,
`--all` 11.7 ms before and after.

Compared with `dnf repoquery --installed` on Fedora and with rpm's Python module on AlmaLinux: every package asked by name
is found with the same version, and the owners of all 324 and 495 programs on `PATH` are the same.

## A review of the last changes

Its fixes cost nothing on the usual calls (medians of 200 to 300 alternating rounds, 40 for `--all`):

| | before | after |
|---|---|---|
| `lsinstalled git` | 0.64 ms | 0.64 ms |
| eight programs | 0.90 ms | 0.92 ms |
| `lsinstalled ripgrep` (a package name) | 1.87 ms | 1.78 ms |
| `lsinstalled zzz` (missing) | 1.90 ms | 1.82 ms |
| `lsinstalled --all` | 11.99 ms | 11.99 ms |

After one call with files from 3000 directories of `/usr/share`, as an audit makes:

| | before | after |
|---|---|---|
| the package cache | 2.5 MB | 0.16 MB |
| making it again, after a package changes | 901 ms | 39 ms |
| 100 calls at once then | 1.00 s | 0.06 s |

## Packages told by their path

Nothing is kept for them; each file no database owns has its links followed. `lsinstalled git` 0.65 ms before and after,
`--all` 11.92 -> 12.38 ms on a desktop with one Flatpak.

In Nix's container image all 181 programs have a package, 14 of them, each named as Nix's own `builtins.parseDrvName` names
it. The versions of Flatpak's app and runtimes are those of `flatpak list`.

## Fewer pages touched

Most of what a query cost was not computing: each page of memory a new process touches is a page fault, about 5 us here,
and loading the 160 KB package cache for one line took forty. That cache is now searched where it lies, the names of all
3300 programs are no longer copied to look for one, and the stamps of the package databases are taken once per call.

Medians of 400 alternating rounds (40 for `--all`) with `bench/cost.c`, each version with its own cache:

| | wall us, before | after | CPU us, before | after | page faults, before | after |
|---|---|---|---|---|---|---|
| a static program that does nothing | 279 | | 245 | | 29 | |
| `/bin/true` | 522 | | 482 | | 64 | |
| `lsinstalled git` | 575 | 427 | 537 | 392 | 85 | 49 |
| eight programs | 831 | 733 | 785 | 694 | 88 | 53 |
| `lsinstalled ripgrep` (a package name) | 1709 | 1046 | 1664 | 1006 | 165 | 72 |
| `lsinstalled zzz` (missing) | 1763 | 1037 | 1720 | 993 | 165 | 72 |
| `lsinstalled --search brave` | 1473 | 994 | 1428 | 956 | 165 | 72 |
| `lsinstalled --all` | 12145 | 11855 | 12092 | 11801 | 910 | 871 |

System calls: `git` 75 -> 63, `zzz` 282 -> 242. The price: the package cache takes 264 KB instead of 159, and making it again
after a package changes 42.2 ms instead of 39.9 (medians of 25).

The answers are the same, byte by byte, in 5405 calls: every package, every program and a fifth of the paths of a desktop
Arch one by one, searches, JSON, and all names at once. One machine shows little, so both were also run on 1640 made-up
systems in a sandbox, 78 720 calls, with pacman's and apk's databases, versions side by side, names that differ by case, bytes
that are not UTF-8, without a cache and with one: no difference. That comparison finds three mistakes an earlier version of this change had,
which the 5405 calls did not. With control bytes in names the order of two versions can differ, and a program with a zero in its
name, which no file can have, is no longer listed.

What is left of `zzz` is mostly the 87 `stat` calls that prove the app list is not stale (0.1 ms), and `--all` tests each
of 3200 programs before naming it. Tried and left out, as they gained less than 10 us: packed relocations and no separate code
segment in the linker.

## Fewer instructions

With the page faults down, what was left was counted by stepping through each call one instruction at a time. A name that is
not installed took 2.5 million: 44 % looked at 3300 program names one by one, and most of the rest took every app out of the
cache, tested its `TryExec` and wrote 110 stamps with `format!`. Now the text of the lists is searched 32 bytes at a time
(`src/needle.rs`), only the apps that can match are taken out, and a stamp's numbers are written by hand. That call takes about
1 million, and 201 system calls instead of 240.

Medians of 400 alternating rounds (40 for the last two). The machine was busy with other work, so times are longer than in the
tables above: compare the columns, not the tables.

| | wall us, before | after | | page faults, before | after |
|---|---|---|---|---|---|
| `/bin/true` | 971 | | | 64 | |
| `lsinstalled git` | 841 | 725 | -14 % | 49 | 42 |
| eight programs | 1233 | 1136 | -8 % | 53 | 46 |
| `lsinstalled ripgrep` (a package name) | 1671 | 1226 | -27 % | 72 | 55 |
| `lsinstalled zzz` (missing) | 1690 | 1195 | -29 % | 72 | 55 |
| `lsinstalled --search brave` | 1589 | 1148 | -28 % | 71 | 54 |
| `lsinstalled --all` | 18523 | 18529 | 0 | 872 | 840 |
| 200 names that are missing, in one call | 7963 | 5277 | -34 % | 77 | 64 |

The answers are the same in 5404 calls on this machine and in 48 640 on 760 made-up systems, now with apps too: names of
several words, accents, two languages, `TryExec` there or not. A version broken on purpose, that forgets the generic name, differs
in 26 of 80 systems.

Tried and left out: `opt-level` `s` and `z` make the binary 6 and 10 % smaller, not faster.

## Without std or a C library

A static program that does nothing took 425 us where one without a C library took 253, and `lsinstalled git` 610. The
command is now built without either ([no-libc.md](no-libc.md)). Medians of 2000 alternating rounds on a busy machine:
compare the columns, not the tables.

| | wall us, before | after | | page faults, before | after |
|---|---|---|---|---|---|
| `/bin/true` | 922 | | | 64 | |
| `lsinstalled --version` | 623 | 397 | -36 % | 36 | 14 |
| `lsinstalled git` | 824 | 547 | -34 % | 49 | 21 |
| eight programs | 1180 | 897 | -24 % | 53 | 22 |
| `lsinstalled ripgrep` (a package name) | 1333 | 1047 | -21 % | 62 | 38 |
| `lsinstalled zzz` (missing) | 1307 | 1029 | -21 % | 62 | 37 |
| `lsinstalled --search firefox` | 1281 | 1011 | -21 % | 61 | 40 |
| 200 names that are missing, in one call | 5974 | 5288 | -11 % | 73 | 53 |
| `lsinstalled --all` | 12981 | 12512 | -4 % | 847 | 988 |
| `lsinstalled zzz`, making the package cache again | 49436 | 47022 | -5 % | 1700 | 2503 |

With less running beside it (`/bin/true` at 670 us) `git` took 391 us instead of 525. System calls: `git` 61 -> 47, `zzz` 201 -> 185. The
binary: 1462 KB -> 617 KB.

The answers are the same in 5404 calls on this machine and in 149 760 on 2340 made-up systems. The caches the two write are the
same, byte by byte.

An independent review of the first version found what those calls could not: a directory that opens and cannot be read made it ask for
ever, running out of memory ended without a word, and two of the new checks could not fail. All are now tests that were
seen to fail.

Two mistakes that only measuring showed: reading a file reserved twice its size when one byte of room was left, and freeing the
larger file lists gave their pages back to the kernel to ask for them again. Together they made a new package cache cost 20 % more
than before, with every answer right.

Tried and left out: the first 64 KB of the heap mapped in one go (+70 us: most calls touch 6 pages of it), and no index of unwind
tables (no difference).

## There, but not on `PATH`

What looking in some sixty more places costs a name that is nowhere else, medians of 3000 alternating rounds against the binary before it,
both with the same caches:

| | wall us, before | after | page faults, before | after |
|---|---|---|---|---|
| `lsinstalled zzz` (missing) | 692 | 972 | 44 | 52 |
| `lsinstalled git` | 359 | 353 | 27 | 25 |

Only a missing name pays: 0.3 ms to see which places are there, and 2.4 us for each name more: 500 of them, 3.0 -> 4.5 ms. Where nvm
keeps 200 versions, past 10 000 questions (names times directories), the directories are listed instead: 500 missing names, 3.3 -> 7.2 ms.
Asked for one by one they took four times as long. The binary is 894 -> 926 KB. What was tried on the way:

- Listing the directories from 9 names on: 3.5 ms more for 500 names in a common home, where asking for each costs less.

- `/usr/lib/llvm*/bin` among the places: 3 ms more, as `/usr/lib` has 4400 names and all are listed. Left out.
- The names of the home directory read once, in place of thirty questions: no faster. Listing 183 names takes ext4 44 us, a question 1.3.
- A sort of its own for the versions: 12 KB of code and 5 us on every call, `git` included. They are sorted as text instead.

## A package database that cannot be seen

What saying so costs, against the binary before it, medians of 3000 alternating rounds with the same caches: a missing name 972 -> 987 us,
52 -> 54 page faults; `git` 353 -> 361 us, 25 -> 27. The binary is 926 -> 931 KB.

## What changed since

`lsinstalled --state` ([state.md](state.md)) on this desktop, 1344 packages and 68 programs of none, median of 200 rounds: 5.2 ms, of
which half is looking at the directories of `PATH` afresh. `--all`, which gives the same inventory whole, takes 11.5 ms and prints
184 KB. Asking first who owns each program, and only of those of nobody whether they run, took it from 10.9 to 6.5 ms in an earlier round.

On Debian 12, Ubuntu 24.04, Alpine, Fedora and AlmaLinux 9, after installing and removing packages, `--since` tells the
same changes as the lists of `dpkg-query`, `dnf` and apk's database before and after. Asked while Alpine's `apk` and Fedora's `dnf`
work, `--state` gives no name.

What starts by itself ([state.md](state.md#what-starts-by-itself)), 144 files here, takes `--state` from 5.3 to 9.2 ms, medians of 400 alternating
rounds. The rest stays as it was, of 2000: `git` 347 -> 342 us, a missing name 915 -> 904. The binary is 931 -> 1009 KB. Each `statx`
that it makes there was failed once with an error of the disk: no state got another name. In Debian 12, after installing nginx, cron and systemd,
`--since` told the services that they had enabled, and in Fedora and Alpine (OpenRC) those of cronie, OpenSSH and dropbear.

What `--since` cost the other answers, medians of 1500 alternating rounds against the binary before it: `git` 329 -> 334 us, `zzz` 651 -> 665 us;
`--all`, of 150: 11.45 -> 11.56 ms. The binary is 772 -> 894 KB.

## What is not as it was installed

`lsinstalled --audit` ([audit.md](audit.md)) on this desktop: 328 660 files of 1344 packages, all looked at, 593 of them read.

| | wall | memory |
|---|---|---|
| `lsinstalled --audit`, by eight processes | 0.14 s | 62 MB |
| the same by one, as it was before | 0.86 s | 28 MB |
| `lsinstalled --audit --deep`, which reads 18 GB, by one | 43 s | |
| `pacman -Qkk` | 73 s | |
| `lsinstalled --audit` in a Fedora image, every file read | 0.17 s | |
| in an Alpine image, the same | 0.08 s | |
| on GitHub's Ubuntu runner, 85 826 of 193 285 files read, none of them in memory | 207 s | |
| the same again, with the files in memory | 9 s | |

Since then `--deep` also looks in every directory for programs that give more rights: 53 s in all, by eight processes, in two runs. The search
alone, of 635 523 directories, took 35 to 38 s in three runs, waiting for the disk; shared out in smaller parts, 37 and 39 s. `lsinstalled git`
takes 994 us before and 1000 after, the mean of three fresh copies of each binary in two rounds of 200 (copies of the same one differ by up to
18 us in a round). The binary is 1098 -> 1134 KB.

By how many processes share it, on 16 processors, medians of 9 alternating rounds:

| processes | 1 | 2 | 4 | 8 | 12 | 16 |
|---|---|---|---|---|---|---|
| wall, ms | 853 | 441 | 230 | 138 | 135 | 134 |
| processor time, ms | 852 | 874 | 900 | 1041 | 1332 | 1543 |
| memory, MB | 20 | 27 | 36 | 62 | 73 | 88 |

Hence eight at most. What sharing costs the other answers: `git` 348 -> 350 us, a missing name 909 -> 916 us, `--state` 9.09 -> 9.14 ms. The
binary is 1009 -> 1044 KB. Beside debsums, paccheck and paketkoll: [audit.md](audit.md#against-the-other-tools).

`--deep` took 97 s, with `pacman -Qkk` beside it, before SHA-256 was the processor's own: that is the reason for the `unsafe` calls outside
`src/sys/`. Where the processor has none it is done in Rust, and a test compares the two.

The same on `aarch64`, on GitHub's `ubuntu-24.04-arm` runner, the least of 20 rounds: 1 MB takes 0.63 ms with the processor's instructions and
3.66 ms without them. `scripts/check.sh std` prints both times wherever it runs.

What it costs the other answers, medians of 1500 alternating rounds against the binary before it: the binary is 617 KB -> 771 KB.

| | wall us, before | after | page faults, before | after |
|---|---|---|---|---|
| `lsinstalled git` | 275 | 284 | 23 | 25 |
| `lsinstalled zzz` (missing) | 599 | 607 | 40 | 41 |

Two copies of one binary differed by 14 us on `git`: it is of the size of the noise, and the two faults are not.

Tried and left out: the audit marked `#[cold]`, alone and with the linker keeping such code apart (no difference), and asking for all the
pages of the program at once (+35 to 50 us).

## MD5, its steps written one by one

dpkg records an MD5 of each file, so an audit of Debian that reads them all spends most of its time there. As a loop of 64 steps each one
asked which round it was in and looked up how far to turn. In `node:24` (Debian 12, 413 packages, 18 694 files compared), medians of
15 alternating rounds, repeated with the order turned round:

| | loop | one by one |
|---|---|---|
| `lsinstalled --audit --deep`, wall | 294 ms | 214 ms |
| the same, CPU of all processes | 2319 ms | 1680 ms |
| MD5 alone, one processor, 64 MB in memory | 0.60 GB/s | 0.80 GB/s |

`openssl speed md5`, written in assembler, gives 0.98 GB/s on the same processor. The binary grows by 1.6 KB.

## Answers that were wrong

A program's link is read to tell when it leads to a program of another package, as Arch's `java` does. Medians of 1200 alternating
rounds against the binary before it, in microseconds, the second run in brackets:

| | before | after |
|---|---|---|
| `lsinstalled git` | 358 (358) | 362 (362) |
| `lsinstalled zzz` (missing) | 918 (911) | 931 (930) |

Asked for some 3000 names of `/usr/bin` on an Arch desktop, 20 answers changed, each of them a note that says where the link leads.

## rpm's three forms of database

Every name and version that `lsinstalled` gives in openSUSE Leap 16.1 (118 packages and 6 keys), Rocky Linux 8 (148) and Amazon Linux 2 (107) is the one
that a reader written apart, in Python, finds in the same file. Oracle Linux 9 has an empty database beside the real one: 0 packages
before, 188 now. On a machine without rpm nothing is slower: `lsinstalled git` took 962 and 1025 us before, 970 and 999 after, medians of two runs
of 300 alternating rounds, with `env` before each.

## Gentoo and Void

In their own images `lsinstalled` gives the names, versions and owners that Portage and xbps give: 215 packages and 1936 programs in
`gentoo/stage3`, 29 and 160 in `void-glibc`. `--audit` compares 49 262 files of Gentoo, and no line of it is a false one; Void's four lines
are three scripts whose `bash` the image leaves out, and `/etc/mtab`, which the container makes. On a machine with neither, `lsinstalled git`
took 952 and 999 us before, 965 and 999 after: medians of two runs of 300 alternating rounds, with `env` before each.

## Inside gVisor

gVisor (release-20261226.0, `runsc --rootless do`) puts a kernel of its own between a program and the machine, as some sandboxes for
agents do. On the files of an Arch desktop with 1344 packages the names, `--search` and `--audit --all` give the same bytes inside
and outside. One run of each, on four processors, in milliseconds:

| | outside | inside |
|---|---|---|
| `lsinstalled git`, with its cache | 1.4 | 8.4 |
| `lsinstalled zzz` (missing), with its cache | 2.0 | 12.7 |
| `lsinstalled --all`, with its cache | 14 | 99 |
| `lsinstalled --state`, with its cache | 10 | 42 |
| `lsinstalled --audit` | 316 | 10 929 |

These times include the start of the process by a shell. An audit asks for the state of 328 660 files, and there each question is
answered by a second process.

To tell of a missing name that a directory of `PATH` is closed, each is asked once: 935 -> 952 us for `lsinstalled zzz`, medians of 1000
alternating rounds; `lsinstalled git` stays as it was.

## Another system with `--root`

In a container of Debian 13 on one processor, medians of 20 alternating rounds of 200 calls each, us, against the commit before built alike:

| | before | after |
|---|---|---|
| `lsinstalled sh` | 343 | 347.5 |
| `lsinstalled nosuch` | 562.5 | 566 |

The binary is 19 KB bigger, and the calls to the kernel are the same 55. With the option, means of 200 calls in two rounds: `--root / sh`, which
has no cache, 2.6 ms; of an image mounted in the container, 2.9. Each path costs the kernel several calls and not one. `--root / --audit`
reads every file and took 76 ms, where `--audit` takes 65 and `--audit --deep` 107.

## Capabilities that are withheld

One attribute more is read of each program that runs. `bench/cost.c`, medians of 400 alternating rounds, three times; the middle one, in
microseconds, on an idle Ryzen 7 5825U, December 2026: `sh` 365 before and 371 after, eight programs 557 and 566. Without it the answer was
wrong: in a container as podman makes it, the kernel refused 16 of the 40 programs marked in different ways, and all were `cmd`.

The audit compares them with what rpm recorded: one `getxattr` for each file that can have them, 4 747 of the 34 003 recorded in Fedora's image. There
`--audit` takes 54.2 ms instead of 52.7, and 53.3 instead of 51.3 when asked again (medians of 30 alternating rounds, a laptop with other work).

## Without std on `aarch64` too

On GitHub's ARM runner (Ubuntu 24.04), the command against the same source on std and a static C library. Medians of 500 alternating
rounds, by `scripts/check.sh command`, which prints them on each run:

| | wall us, on std | without | | page faults, on std | without |
|---|---|---|---|---|---|
| `lsinstalled --version` | 202 | 142 | -30 % | 38 | 19 |
| `lsinstalled sh` | 293 | 211 | -28 % | 53 | 32 |
| eight programs | 506 | 397 | -22 % | 56 | 37 |
| `lsinstalled nosuch` (missing) | 683 | 550 | -19 % | 59 | 54 |
| `lsinstalled --all` | 10851 | 10314 | -5 % | 772 | 912 |

An earlier run, on a slower moment or machine, gave 397 -> 287, 542 -> 419, 804 -> 646, 1066 -> 845 and 14682 -> 14365. With `--root`, which
has no cache and was not there before, `--root / sh` takes 35.8 ms and `--root / --all` 90.4; on the `x86_64` runner of the same day, 38.8 and
94.4. How long an audit takes on `aarch64` was not measured.

On `x86_64`, where the code moved and should do the same, `lsinstalled sh` takes 345 us before and 345 after in one round, 348 and 349 in
another: medians of 2000, the mean of three fresh copies of each binary. A first version looked up the size of a page there too, which is always
4 KB, and took 1 % more.

`tests/arches.sh`: 9566 lines about six images, the same on an ARM runner, on an x86_64 one and on this desktop. A kernel with pages of 64 KB
(CentOS Stream 9, emulated) was tried once by hand: names, lists, audits and `--root` answer as they should.

## Characters that the font lacks

`lanza dmenu`, first frame painted, us: medians of 40 starts of each version, in alternation, on Xvfb with the glyphs of earlier runs
cached. The Chinese, Japanese and Korean came from Fedora's Noto Sans CJK, 32 MB with every weight in it.

| | before | after |
|---|---|---|
| 300 plain lines | 900 | 906 |
| the same with two of Chinese, Japanese, Korean and an emoji | 873, empty boxes | 1219 |

The second is paid at every start that shows such a line, since what another font drew is not kept. The binary is 3 KB bigger.

## What agents start

`lsinstalled --agents` takes 7.8 ms with the 4 settings files of a desktop, the look-up of the programs that they name included (median of 40).
A file of 1 MB made to be slow, 32,000 servers or hooks, took over 12 s and is given up after 0.3 to 0.7 s, saying so.
`lsinstalled git` went from 325 and 320 us to 331 and 326 in two runs of 300 alternating rounds, two pages more: the binary is 151 KB bigger.

## Which part of an agent's settings changed

`lsinstalled --state`, medians of 60 alternating rounds with made-up home directories: 6.3 -> 6.4 ms with the settings of one agent, 8.9 -> 14.1 ms
with a `.claude.json` of 1.9 MB beside them, which is now read as JSON and not only searched. That was 20.4 ms until the reader copied the plain
runs of a text at once, which took `--agents` from 13.8 to 8.1 ms with the same file. The binary is 30 KB bigger.

## lanza on Wayland

From the start of the process to the first frame handed over, medians of 200 starts of each, in alternation, in one container on 4 processors:

| | ms |
|---|---|
| X11 (Xvfb), before Wayland was added | 2.40, 2.42 |
| X11 (Xvfb), after | 2.36, 2.42 |
| Wayland (Sway without a screen) | 2.07 |

The laptop was at 100 °C with other work, the same for all three. In an earlier run of 24 starts each in Sway, lanza took 3.0 ms, tofi 5.5 and
fuzzel 16.6. At rest lanza takes 3.0 MB and no processor time. The binary is 79 KB bigger, 28 of them the names of the keys.

What each key types is read from the keymap text without libxkbcommon. Over 603 layouts and variants of xkeyboard-config, 212 answers of
1,504,230 differ, 198 of them in two Tamil layouts and two for Braille.

## Long lines, passwords and paste in lanza

Before and after long lines were measured only as far as the window is wide, `-P`, paste and the rest of that day, on Xvfb at 1280x800 in one
container on 4 processors. The long lines are as those of a clipboard's history: 300, a third of them of 20 KB, and one of 1 MB. Two rounds,
medians of 150 starts of each binary in alternation (60 with the long lines), to the first frame handed over; a key is processor time of lanza,
the mean of 40, three times:

| | before | after |
|---|---|---|
| start, `lanza commands` | 1.97, 2.04 ms | 1.97, 2.02 ms |
| start, 300 short lines | 1.96, 1.92 ms | 1.98, 1.92 ms |
| start, long lines | 9.1, 9.0 ms | 7.7, 8.0 ms |
| a key, short lines | 124, 105, 117 us | 119, 111, 120 us |
| a key, long lines | 708, 717, 694 us | 174, 177, 193 us |
| memory, `lanza commands` | 2272 KB | 2180, 2188 KB |

The laptop was at 80 to 88 °C with other work, the same for both. The binary is 9 KB bigger, 2039 KB.

## Where programs of no package come from

`bench/cost.c`, medians of 300 alternating rounds, repeated three times; the middle one, in microseconds. Ryzen 7 5825U, December 2026.

| `lsinstalled` | before | after |
|---|---|---|
| `sh` | 373 | 371 |
| eight programs of packages | 587 | 587 |
| a binary that no manager here brought | 415 | 449 |
| a program of npm | 442 | 487 |
| a program of conda, 119 packages in its environment | 406 | 2695 |

conda does not say which package a program is of without reading the 5 MB of its lists: once, however many names are asked. The command
grows by 28 KB, to 1432.

## What a script hands over to

`bench/cost.c`, medians of 300 alternating rounds, repeated three times; the middle one, in microseconds. Ryzen 7 5825U, December 2026.

| `lsinstalled` | before | after |
|---|---|---|
| `sh` | 327 | 329 |
| eight programs of packages | 545 | 544 |
| `/usr/bin/zcat`, a script of a package | 320 | 327 |
| `~/.local/bin/docker`, a script of no package | 358 | 366 |

Only a script is read again, whole: that a program is none is known from its first bytes, which are read to see whether it starts. Reading each
program anew cost 4 µs for `sh` and 23 for the eight. On an Arch desktop with 2959 programs on `PATH`, 276 are shell scripts, 44 end in a plain `exec`
and 33 of those name the program. The command grows by 7 KB, to 1441.

## Nix packages by their names

`bench/cost.c`, medians of 200 alternating rounds in Nix's image and of 60 with the made-up store, repeated three times; the middle one, in ms. Ryzen
7 5825U, December 2026. The store made up for this has 40 000 entries, and its profile 3000 programs, about what a NixOS desktop has.

| `lsinstalled` | before | after |
|---|---|---|
| Nix's image, 124 entries: a program | 0.57 | 0.57 |
| a package by its name | 0.57 | 2.1 |
| a name that is not there | 0.56 | 2.4 |
| 40 000 entries: a program | 0.41 | 0.41 |
| a package by its name | 0.63 | 18.2 |
| a name that is not there | 0.63 | 32.0 |

Before, the last two of each were answered with "it may be one". Each program of the profile is followed to its package, and for a name that is not
there the store is gone through once, however many names are asked. Resolving each path whole took 52 and 69 ms. Nothing is kept: a cache would need a stamp
of each profile. In Nix's image the 16 packages of `nix-env -q` are found, each with its version; before, 6 were, whose program has the package's name.
On a machine without Nix `sh` takes 288 µs before and 287 after, and a missing
name 826 and 829. The command grows by 40 KB, to 1481.

## Whether the libraries of a program are there

`bench/cost.c`, medians of alternating rounds with the caches made, in µs. Arch, Ryzen 7 5825U, December 2026. Before, a program without one of its
libraries was `cmd`, and `--need` passed.

| `lsinstalled` | before | after | libraries it needs |
|---|---|---|---|
| `sh` | 366 | 472 | 3 |
| `git` | 377 | 467 | 3 |
| `curl` | 369 | 755 | 25 |
| `ffmpeg` | 390 | 2833 | 179 |
| `sh git curl grep sed awk tar find` | 655 | 1154 | |

It is the dearest check of an answer: the loader's own search, done over the headers of each library, once for each however many need it. `ffmpeg -version`
itself takes 59 ms. Against the loader, on 192 programs made to need a library in every way there is (102 of 64 bits and 90 of 32), no answer
differs. On that desktop six packaged programs were found that do not start, `gxditview` without `libXaw.so.7` for one: their packages name it as optional.
