# Research: what other launchers and the kernel taught lanza

What was looked at, what lanza took, what it left and why. Links point at the lines that were read; `master`
branches drift, so line numbers are as of December 2026. Status: **done** (in lanza, measured), **open** (worth
trying), **no** (measured or argued not worth it).

## Other launchers

| project | what it does at startup | what lanza took |
|---|---|---|
| [rofi](https://github.com/davatorium/rofi) | GTK-free but cairo + pango + fontconfig; a `.desktop` cache only on request (`-drun-use-desktop-cache`), rebuilt by hand | the comparison baseline: 94 ms and 36 MB to a drawn window |
| [tofi](https://github.com/philj56/tofi) | Wayland; a `.desktop` cache checked by directory mtime ([drun.c 217-296](https://github.com/philj56/tofi/blob/master/src/drun.c)); its README measures where the time goes | the cache idea, without its three bugs (below); a direct font path instead of fontconfig (tofi: about 120 ms vs under 1 ms) |
| [fuzzel](https://codeberg.org/dnkl/fuzzel) | Wayland; reads the apps on a second thread while the window opens ([main.c 2364-2375](https://codeberg.org/dnkl/fuzzel/src/branch/master/main.c)) | done the same, then dropped: with the caches, one thread opens as fast (2.6-2.9 ms both, warm and cold) and uses 0.2 MB less |
| [dmenu](https://git.suckless.org/dmenu) | grabs the keyboard first, retrying 1000 × 1 ms while the window manager still holds it ([dmenu.c 213-225, 797-802](https://git.suckless.org/dmenu/file/dmenu.c.html)); `dmenu_path` caches `PATH` by directory mtime | the dmenu mode and its flags; the per-directory stamp for `PATH` |
| [j4-dmenu-desktop](https://github.com/enkore/j4-dmenu-desktop) | an optional daemon (`--wait-on`) that keeps the list warm with inotify | noted: a resident process is the only way under 1 ms, see the end |
| GLib [`gdesktopappinfo.c`](https://gitlab.gnome.org/GNOME/glib/-/blob/main/gio/gdesktopappinfo.c) | the reference for which apps a desktop shows | `scripts/apps-vs-glib.sh` checks lanza's list against it: 53 = 53 |

Not reviewed yet: rlaunch and gmenu.

### tofi's cache, and the three things lanza does differently

1. tofi stamps only the top-level `applications/` directories: a file added in `applications/wine/` goes unseen.
   lanza stamps every directory it walks.
2. tofi compares whole seconds with `>`: a change in the second the cache was written goes unseen. lanza compares
   inode, mtime in nanoseconds and size, for inequality.
3. tofi writes the cache in place (`fopen("wb")`): a second tofi starting meanwhile reads half a file. lanza writes a
   temporary file and renames it, and ends the file with a marker.

Details in [caches.md](caches.md).

## Startup, from the X server down to the kernel

Numbers are lanza's drawn-window time before and after, from [measurements.md](measurements.md).

| # | idea | status | result or reason |
|---|---|---|---|
| 1 | map the 2.5 MB font file instead of reading it | done | 5.8 → 4.9 ms, RSS 6.7 → 4.7 MB: only the pages of the glyphs drawn are read |
| 2 | link glibc statically (`+crt-static`) | done | 4.9 → 4.5 ms, RSS 4.7 → 3.4 MB: no dynamic loader, no shared-library relocations |
| 3 | rasterize common glyphs while the list loads | done | 4.5 → 4.2 ms: the main thread used to wait 0.8 ms for the scan |
| 4 | cache the parsed `.desktop` files | done | 4.2 → 2.8 ms |
| 5 | cache the rasterized glyphs ([tofi](https://github.com/philj56/tofi#options) measured hinting at 4-6 ms) | done | 2.8 → 2.6 ms |
| 6 | cache `PATH` | done | commands mode 11.2 → 4.5 ms; 3332 `statx` → 37 |
| 7 | `posix_spawn` for the picked program | done (std already does it) | Rust's `Command` uses `posix_spawn` unless uid, groups, chroot or `pre_exec` are set ([unix.rs 469-477](https://github.com/rust-lang/rust/blob/b455f3aea5ac5f266921f270b20c1e3a0ad436b5/library/std/src/sys/process/unix/unix.rs)); glibc uses `clone3(CLONE_VM\|CLONE_VFORK)` ([spawni.c 398-426](https://sourceware.org/git/?p=glibc.git;a=blob;f=sysdeps/unix/sysv/linux/spawni.c)). Return to program running: 1.13 ms (lanza) vs 1.58 ms (bash in alacritty) |
| 8 | drop the second thread once the cache is warm | done | same drawn time in alternating rounds (apps 2.6-2.9 ms, commands 4.2-4.6 ms, cold apps cache 12.3-12.9 ms with both), RSS 3232 → 3020 KB: no clone, no second stack, no second glibc arena ([arena.c 30-34, 336](https://sourceware.org/git/?p=glibc.git;a=blob;f=malloc/arena.c)) |
| 9 | send CreateWindow, MapWindow, the first frame and GrabKeyboard in one write; collect the grab reply later | done | first frame after Mod+d in i3: 115 → 23 ms, because i3 holds the keyboard until the key is released ([measurements](measurements.md#round-trips-before-the-first-frame)); an override-redirect window maps at once ([X11 protocol, MapWindow](https://www.x.org/releases/X11R7.7/doc/xproto/x11protocol.html)); tofi finds half its startup is "simply spent waiting" ([README](https://github.com/philj56/tofi#where-is-the-time-spent)) |
| 10 | skip std's runtime init (`#![no_main]`) | done | std's `main` calls `pthread_getattr_np`, which reads `/proc/self/maps` ([pthread_getattr_np.c 85](https://sourceware.org/git/?p=glibc.git;a=blob;f=nptl/pthread_getattr_np.c)), and sets up a `sigaltstack`. Costs: the stack-overflow message, fd sanitising, the SIGPIPE reset; 434-445 → 380-382 µs per process, 35 → 16 syscalls ([measurements](measurements.md#before-main)) |
| 11 | static non-PIE (`relocation-model=static`) | no | saves the self-relocation of a static PIE, but loses ASLR; `-z pack-relative-relocs` is the middle ground if page faults show it matters ([static-pie notes](https://marcusgrass.github.io/static-pie.html)) |
| 12 | `MAP_POPULATE` / `madvise` on the font | no | for a file in the page cache the kernel already maps 64 KiB around each fault ([memory.c `fault_around_pages`](https://github.com/torvalds/linux/blob/master/mm/memory.c)) |
| 13 | huge pages | no | zeroing a 2 MiB page costs more than lanza's whole heap |
| 14 | io_uring for the cache files | no | with the caches, a start reads 3 files: the ring setup costs more than it batches |
| 15 | MIT-SHM for the first frame | no | measured: the segment setup makes shm the slowest backend to a drawn window (3.4 vs 2.9 ms for cpu) |

## Outside lanza

- **The compositor.** picom waits for vblank on every frame: up to 16.7 ms at 60 Hz before anything is on the glass.
  With fading on (picom's default step 0.028 every 10 ms), a window takes about 0.36 s to reach full opacity. Turn
  fading off for lanza: `fade-exclude = [ "class_g = 'Lanza'" ];` or `--no-fading-openclose`
  ([picom man page](https://github.com/yshui/picom/blob/next/man/picom.1.adoc)). Do not count on
  `_NET_WM_BYPASS_COMPOSITOR`: picom honours it only with `--unredir-if-possible`, which flickers.
- **CPU power state.** tofi measured 4.0 ms on AC against 6.0 ms on battery. lanza cannot change it; on AMD the lever
  is the energy-performance preference ([amd-pstate](https://docs.kernel.org/admin-guide/pm/amd-pstate.html)).

## Under 1 ms: a resident process

Every number above includes `fork`, `exec` and connecting to X. Going under 1 ms means not starting at all: a process
that keeps the window created and unmapped, and maps it when asked (j4-dmenu-desktop's `--wait-on` is one such
design). It costs memory and wakeups at rest, which lanza's design avoids, so if it ever comes it will be opt-in.
