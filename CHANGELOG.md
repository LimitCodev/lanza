# Changes

What breaks the contract of the command ([docs/lsinstalled.md](docs/lsinstalled.md#versions)) goes first in each version.

## Next

- `--root DIR`: names, `--search`, `--all` and `--audit` of a system that is not running, such as a container image or a mounted disk
  ([docs/root.md](docs/root.md)).
- The note of a program that no system package has says what brought it, with its version: npm (also through pnpm, yarn and bun), pipx, uv,
  conda or mise ([docs/lsinstalled.md](docs/lsinstalled.md#programs-of-no-system-package)).
- The note of a shell script that ends in `exec PROGRAM` says which program: a `docker` that runs podman, for one
  ([docs/lsinstalled.md](docs/lsinstalled.md#scripts-that-start-another-program)).
- A Nix package is found by its own name, `pkg` with its programs; one that is only in the store is `missing`, and the note says that it is there.
  Before, every missing name on a machine with Nix said `Nix packages are not read: it may be one`.
- On `aarch64` it needs neither std nor a C library either, as on `x86_64` since the first version ([docs/no-libc.md](docs/no-libc.md)).
- A program is `noexec` when a shared library that it needs, itself or through another, is not there, or has not the version of a symbol that it
  asks for (`GLIBC_2.38`), and the note says which. It was `cmd`, and `--need` passed ([docs/lsinstalled.md](docs/lsinstalled.md#why-it-does-not-run)).
- A program marked to start with a capability that this container withholds is `noexec`, with which one: the kernel answers "Operation not
  permitted" to whoever starts it. It was `cmd`.

## 0.1.0, 2026-12-28

The first version: names, `--search`, `--all`, `--state`, `--since`, `--audit` and `--agents`, with the packages of pacman, dpkg, apk, rpm, Portage and xbps,
and those of Flatpak, Nix, snap and Homebrew told by their paths.

For Linux on `x86_64` and `aarch64`. The launcher, `lanza`, is not part of it yet.
