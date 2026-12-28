# Roadmap: what is left, in order

Measured state and the reasons behind each number are in [measurements.md](measurements.md) and
[lsinstalled.md](lsinstalled.md). Items here are open; each is done only when measured or tested as the rest.

## `lsinstalled`

The agents in [lsinstalled.md](lsinstalled.md#tested-with-agents) answered everything right; 1 is an extra
command they still ran.

1. **Categories.** `browser` also finds Thunar (a file browser). The `.desktop` `Categories` (`WebBrowser`) in the
   output, or as a filter, would separate them.
2. **A Nix package by its own name**: it is found only through its programs.
3. **The program's own version**, read from files, never by running it: a package's version can differ from what the
   program prints.
4. **Another round with agents** on the present command line.
5. **Read-only system images.** Where a file system gives every file the same ctime (some erofs and squashfs images), a new
   image could leave a stamp as it was. To be seen on Fedora Atomic before anything is changed.
6. **SHA-256 with the instructions of `aarch64`.** An audit there reads files with the plain code; on `x86_64` the processor's own are five
   times as fast.
7. **The first audit of a machine made from an image** waits for its disk: 207 s on GitHub's runner against 9 s with the files in
   memory. Files are read one after another; asking the kernel for the next ones ahead is to be measured there.

8. **A sum of the package index.** Its length and zero bytes are checked, which is what a power cut leaves; bytes changed by a failing
   disk are not, and `--state` would name a list with fewer packages.

## Launcher

9. **Per-key costs again.** `bench/keys.sh` with the incremental filter and the startup changes. It types on the
   real screen for about 5 minutes: nobody may use the keyboard meanwhile.
10. **Wayland in GNOME and KDE.** Tested in Sway, and without `layer-shell` in Cage. KDE has it and GNOME does not: to be tried in both. A
   click outside closes lanza on X11 only.
11. **Other launchers.** rlaunch and gmenu are not reviewed yet ([research.md](research.md)).

## Decisions for the maintainer

12. The weekly update routine (dependencies, `cargo deny`, the agent test of `lsinstalled.md` run again).

## Decided against

- **A daemon with the index in memory.** `lsinstalled git` takes 0.3 ms and `--version`, which reads nothing, 0.19: a client that
  asks a daemon costs those 0.19 too. It would save 0.1 ms for a process that never ends.
- **A one-line summary of the machine** (`compilers: ..., containers: ...`): the groups would be a guess, and the versions are of
  packages. `lsinstalled gcc rustc podman` answers what was asked, one line each.
