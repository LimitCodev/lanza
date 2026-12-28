# `--root DIR`: a system that is not running

Not in version 0.1.0: until the next one, [build it](../README.md#install).

```sh
lsinstalled --root DIR NAME...
lsinstalled --root DIR --search [--all] WORDS...
lsinstalled --root DIR --all
lsinstalled --root DIR --audit [--all] [--deep]
```

DIR is the top of another system: the files of a container image, a mounted disk, a backup, a chroot. The answers are the ones that
lsinstalled gives inside of it, without starting anything of it, and also where there is nothing to start: an image without a shell, or
one of another processor.

An image that podman has, without unpacking it:

```sh
podman run --rm --network none -v "$(command -v lsinstalled):/l:ro" --mount type=image,source=IMAGE,destination=/img \
    alpine /l --root /img --audit
```

`docker export CONTAINER | tar -x -C DIR` works for names and lists. Unpacked by a user who is not root, every file is of that user, and
`--audit` says so of each package that records owners.

## What is different

- **Paths** are as that system has them: `/usr/bin/git`, not `DIR/usr/bin/git`. A name that is a path is taken there too.
- **`PATH`** is `/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin`, and the home is `/root`: what an image sets for its
  programs is in its configuration, not in its files. A program somewhere else is `missing`, and the note says where it is when that
  is one of the usual places, as `/root/.cargo/bin` is and `/app` is not. The apps of Flatpak and snap are always looked for.
- **Who may run a program**: a file is `noexec` when its mode lets nobody run it, and not when it does not let whoever asks.
- **The processor** is not compared: the programs of an image for `aarch64` are not `noexec` on `x86_64`.
- **`--audit` reads every file**, as `--deep` does: the times that spare it that on the running system are what whoever made DIR says.
  `--deep` still adds the search for programs that run with more rights.
- **No cache** is read or written: one inside of DIR could say anything. A lookup takes 3 ms in place of 0.3, and more with many names
  that are links from one package to another.
- `--state`, `--since` and `--agents` are of the running system only.

A command offered in a note has the `--root` in it.

## Nothing leads out

Every path is opened by the kernel with DIR as its root (`openat2` with `RESOLVE_IN_ROOT`): a link to `/etc/shadow` or to
`../../../etc` leads to what DIR has there. Only files and directories are opened, never a pipe or a device that a stranger's image has in
the place of one. Nothing is written. `tests/root.sh` checks it with `strace`.

A list or a database can be made to grow without end from a few kilobytes. Whatever takes more than 512 MB of memory, or for names and
lists more than 10 seconds of processor, ends with 2 and says so, without an answer. An audit has no such time, as it reads all there
is: give it one with `timeout`. A name that could pass for more of a note, or for a command in it, is told between quotes.

That is about reading an image safely. Whoever made it could write its package database as well: a clean `--audit` says that the files are
those of the database, not that they are those of the distribution. Asked from outside, though, the kernel and the
programs of a system that is not running cannot hide a file from it.

## Where it works

In the builds for `x86_64` and `aarch64`, on Linux 5.6 or newer with `/proc` mounted. Where the kernel or a sandbox does not allow `openat2`
it says so and ends with 2, as a build on std does ([no-libc.md](no-libc.md#one-source-built-twice)).

Compared on every pull request, for twelve distributions: the image seen from outside and lsinstalled inside of it say the same
(`tests/outside.sh`). The two builds, on a machine each, say the same of the same images (`tests/arches.sh`).
