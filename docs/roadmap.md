# Roadmap: what is left, in order

Measured state and the reasons behind each number are in [measurements.md](measurements.md) and
[lsinstalled.md](lsinstalled.md). Items here are open; each is done only when measured or tested as the rest.

## Next

- **There, but not on `PATH`.** A `missing` program that nvm, rustup, pyenv, cargo, or `/usr/lib/jvm` has: a shell that reads no
  startup file, as an agent's, does not find it. Said in the note, with its path, and looked for only when the name is missing. First because
  agents are the ones who meet it: the shell they get can lack what the person's has
  ([a report](https://github.com/anthropics/claude-code/issues/89422)).
- **`--audit` on several threads.** On a desktop it reads 593 files and asks for the state of 390 000: 0.55 of its 0.87 s. The same
  questions from 2, 4, 8 and 16 threads take 0.28, 0.14, 0.08 and 0.05 s (a trial apart, 8 cores). `io_uring` would not
  help: the kernel hands each `statx` to a thread of its own.
- **Programs that run as root whoever starts them**, of no package, wherever they are: `--audit` looks on `PATH` only.
- **Compared with paccheck, debsums and [paketkoll](https://github.com/VorpalBlade/paketkoll)**, the closest tool there is: `pacman -Qkk`, which
  `audit.md` compares with, is the slowest of all.

## `lsinstalled`

The agents in [lsinstalled.md](lsinstalled.md#tested-with-agents) answered everything right; 1 to 3 are the extra
commands they still ran.

1. **File capabilities**, in `noexec` and in [`--audit`](audit.md#what-it-cannot-see). A program whose capabilities a container withholds fails with "Operation not
   permitted" and is still a `cmd`. The other reasons are told ([why](lsinstalled.md#why-it-does-not-run)).
2. **What a wrapper runs.** `~/.local/bin/docker` is a shell script that `exec`s podman; agents read the file to
   find out. A cheap answer: the `#!` interpreter, and the target of a one-line `exec`.
3. **Categories.** `browser` also finds Thunar (a file browser). The `.desktop` `Categories` (`WebBrowser`) in the
   output, or as a filter, would separate them.
4. **rpm before SQLite** (openSUSE, RHEL 8), and Void's xbps. `package` is `-` there today, and a missing name says that those
   packages are not read. A Nix package by its own name, too: it is found only through its programs.
5. **The program's own version**, read from files, never by running it: a package's version can differ from what the
   program prints.
6. **Another round with agents** on the present command line.
7. **Read-only system images.** Where a file system gives every file the same ctime (some erofs and squashfs images), a new
   image could leave a stamp as it was. To be seen on Fedora Atomic before anything is changed.
8. **`--root DIR`**: what an image or a mounted disk holds, without starting it. With `--audit --deep`, the only audit that does not
   trust the kernel it runs on.
9. **The first audit of a machine made from an image** waits for its disk: 207 s on GitHub's runner against 9 s with the files in
   memory. Files are read one after another; asking the kernel for the next ones ahead is to be measured there.

10. **A sum of the package index.** Its length and zero bytes are checked, which is what a power cut leaves; bytes changed by a failing
   disk are not, and `--state` would name a list with fewer packages.

## Launcher

11. **Per-key costs again.** `bench/keys.sh` with the incremental filter and the startup changes. It types on the
   real screen for about 5 minutes: nobody may use the keyboard meanwhile.
12. **Other launchers.** rlaunch and gmenu are not reviewed yet ([research.md](research.md)).

## Decisions for the maintainer

13. The weekly update routine (dependencies, `cargo deny`, the agent test of `lsinstalled.md` run again).

## Decided against

- **A daemon with the index in memory.** `lsinstalled git` takes 0.3 ms and `--version`, which reads nothing, 0.19: a client that
  asks a daemon costs those 0.19 too. It would save 0.1 ms for a process that never ends.
- **A one-line summary of the machine** (`compilers: ..., containers: ...`): the groups would be a guess, and the versions are of
  packages. `lsinstalled gcc rustc podman` answers what was asked, one line each.
