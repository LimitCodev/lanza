# Changes

What breaks the contract of the command ([docs/lsinstalled.md](docs/lsinstalled.md#versions)) goes first in each version.

## Next

- `--audit` tells the capabilities that a file of rpm has and its package did not record: a `setcap` on a packaged `python3`. `--need` then fails.
  A program marked with setuid whose owner this container does not know is no longer said to run as user 65534: the kernel does not do it.
- `--root DIR`: names, `--search`, `--all` and `--audit` of a system that is not running, such as a container image or a mounted disk
  ([docs/root.md](docs/root.md)).
- `--root OLD --state` and `--root NEW --since ID`: what two images, or two servers, have different, without starting them. These states go by
  what the files hold and not by inodes and times; ids of the running machine are as they were
  ([docs/root.md](docs/root.md#what-an-agent-left-in-its-container)).
- The note of a program that no system package has says what brought it, with its version: npm (also through pnpm, yarn and bun), pipx, uv,
  conda or mise ([docs/lsinstalled.md](docs/lsinstalled.md#programs-of-no-system-package)).
- The note of a shell script that ends in `exec PROGRAM` says which program: a `docker` that runs podman, for one
  ([docs/lsinstalled.md](docs/lsinstalled.md#scripts-that-start-another-program)).
- A missing name says more: a link on `PATH` that leads to nothing, with where it led; `libc6:amd64`, `zlib.x86_64` and `extra/ripgrep`, copied from a
  package manager, with how to ask for them.
- On rpm a link that several packages name without bringing it, as `/usr/bin/java`, is told as of the package that it leads to, and not of the last that names it.
- `--since` reads `Hidden=1` in an autostart entry as GLib does.
- An empty name, or one that is not UTF-8, says which argument it was.
- A Nix package is found by its own name, `pkg` with its programs; one that is only in the store is `missing`, and the note says that it is there.
  Before, every missing name on a machine with Nix said `Nix packages are not read: it may be one`.
- The index of the packages has a sum of each block: a byte that a disk changed makes it again, where it could give another answer.
- On `aarch64` it needs neither std nor a C library either, as on `x86_64` since the first version ([docs/no-libc.md](docs/no-libc.md)).
- `--audit` computes SHA-256 with the processor's own instructions on `aarch64` too, where it has them.
- A program marked to start with a capability that this container withholds is `noexec`, with which one: the kernel answers "Operation not
  permitted" to whoever starts it. It was `cmd`.
- The launcher, which no version has yet: `lanza dmenu -P` asks for a password; a link called `dmenu` is dmenu; options that ask for something
  else than the text of a line are refused; Ctrl+V and Shift+Insert paste on X11; a long query shows its end. It opens on servers without RANDR,
  shows the titles of older programs, and sees its arguments when built for musl.

## 0.1.0, 2026-12-28

The first version: names, `--search`, `--all`, `--state`, `--since`, `--audit` and `--agents`, with the packages of pacman, dpkg, apk, rpm, Portage and xbps,
and those of Flatpak, Nix, snap and Homebrew told by their paths.

For Linux on `x86_64` and `aarch64`. The launcher, `lanza`, is not part of it yet.
