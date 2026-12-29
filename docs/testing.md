# Testing

What checks that an answer is right, and that a change meant to be faster changes nothing else. The rules are in
[AGENTS.md](../AGENTS.md); the numbers, in [measurements.md](measurements.md).

## On every commit

`scripts/check.sh`: format, lints, unit tests, release build, the scripts below, the app list against GLib, licenses
and the launcher end to end on Xvfb and on Sway. A step it reports as skipped has not passed.

It is three parts, `base`, `command` and `audit`, that CI runs at the same time on a machine each: `scripts/check.sh audit` runs one. Three
more run in CI only: `std`, where the command is built on std, `arches`, whose answers must be the same on both processors, and `distros`. The
last two download images. `command`, `audit` and `arches` run on an x86_64 and on an ARM machine, `std` on the second.

| Where | What it holds |
|---|---|
| `src/**/tests*`, `mod tests` | the parts, on made-up package databases and directories |
| `tests/cli.sh` | what [lsinstalled.md](lsinstalled.md) promises: columns, kinds, notes, exit codes |
| `src/audit/tests*` | a file installed as a package manager does it, changed in one way, and looked at again; gzip against the program itself |
| `src/state/tests.rs`, `tests/state.sh` | states as text and what is different between two; the command, on directories changed in one way at a time |
| `src/state/starts/tests.rs` | what starts by itself, on a made-up machine: units, cron, accounts, keys, agents' settings, files that cannot be read |
| `src/sys/tests*` | the layer in place of std ([no-libc.md](no-libc.md)): the same questions to both |
| `tests/twins.sh` | the command built without std and on it: every answer, error, exit code and cache the same |
| `tests/contract.sh` | with `strace`: nothing described is run, the network is not opened, only the caches are written; a call that fails, tried on some sixty of each kind, never gives a state another name; no library is loaded, and a call cut short by a signal changes nothing |
| `tests/root.sh`, `tests/outside.sh` | `--root`: a made-up system whose links try to lead out, seen with `strace`, and files that are pipes or have no end; images of twelve distributions seen from outside and from inside |
| `tests/arches.sh` | the builds for `x86_64` and `aarch64`, each on its own processor: the same lists, names, JSON and audits of six images |
| `tests/audit.sh` | the processes that share an audit: the same answer when they cannot be made or are killed halfway, and none left when the one that made them is killed |
| `lanza/tests/e2e.sh`, `lanza/tests/wayland.sh` | the launcher driven with keys and a pointer, on Xvfb and in a Sway without a screen; the same pixels on both |
| `lanza/tests/keymaps.sh` | what each key types on Wayland, for one of each five layouts of xkeyboard-config, against libxkbcommon; without the 5, for all |
| `tests/origins.sh` | in containers, programs that npm, pnpm 9 and the latest, bun, pipx, uv, conda and mise install: the package and version in the note are those the manager says |
| `tests/nix.sh` | in Nix's image, without network: every package of `nix-env -q` by its name and version, one of `nix profile`, a system without a list as NixOS's, and one that is only in the store |
| `tests/distro.sh` | in a container of Arch, Debian 12 and 13, Ubuntu, Alpine, Fedora, openSUSE, Oracle Linux 9, Rocky Linux 8, Amazon Linux 2, Void and Gentoo: name and version of every package, and the owner of every program, as its own package manager gives them; and the programs that lack a library, as things are and with four of them taken away in turn, as the loader's `--list` tells them. In a distroless image, that packages are found |
| `tests/libraries.sh` | in Gentoo's image, which has a compiler: programs whose libraries are hard to find or lack a version, started under six environments; `noexec` when the loader refuses, and only then |
| `tests/powers.sh` | in five containers that allow different capabilities, 40 ways each to mark a program: `noexec` when the kernel refuses to start it, and only then |
| `tests/noise.py` | the databases of six package managers, programs, settings of agents, caches and states, damaged at random: every answer comes in time and with an exit code of its own, never by a panic. The seed repeats a run |

## A change that must not change an answer

The old and the new binary are asked the same and compared byte by byte, each with a cache of its own:

1. **This machine**: every package, every program, some of the paths, searches, JSON, and all names in one call.
2. **Made-up systems**, hundreds in a sandbox with its own `/usr/bin` and `/var`: random pacman and apk databases with
   versions side by side, names that differ by case, long names, bytes that are not UTF-8, and programs missing from the disk, and
   apps with several words, accents, translations and a `TryExec`.
   Each is asked without a cache and with one.

The first is not enough. When the package cache became an index, 5405 equal answers on one desktop hid three mistakes: a zero byte in
one file list made every package `missing`, the version told was not the one of the program told, and a name with the
cache's separator in it was found. The second kind shows all three. A comparison must be seen to fail: run it on a
version known to be wrong first.

## Tests that can fail

Each new check is broken on purpose, one change at a time in a copy of the tree, and the unit tests or `tests/cli.sh` must fail.
A change that nothing notices means one of three things:

- **A test is missing**, or is too weak: it is written, and seen to fail.
- **The code is not needed**: it goes. The end mark of the package index went this way, as its size already tells.
- **Only the cost changes**, or the case cannot happen: it stays, and is known.

Look at which test failed, not only that one did: a test that already failed before the change catches everything.
