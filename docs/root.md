# `--root DIR`: a system that is not running

Not in version 0.1.0: until the next one, [build it](../README.md#install).

```sh
lsinstalled --root DIR NAME...
lsinstalled --root DIR --search [--all] WORDS...
lsinstalled --root DIR --all
lsinstalled --root DIR --audit [--all] [--deep]
lsinstalled --root DIR --state
lsinstalled --root DIR --since ID [--all] [--need]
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

## What an agent left in its container

`--state` gives what an image has a name of 16 digits, and `--since` with that name tells what another one has that is different. Neither is
started, and the states are kept in the cache of whoever asks:

```sh
mkdir -p ~/.cache/lsinstalled
ask() {
    podman run --rm --network none -v "$(command -v lsinstalled):/l:ro" -v "$HOME/.cache/lsinstalled:/root/.cache/lsinstalled" \
        --mount "type=image,source=$1,destination=/img" alpine /l --root /img "${@:2}"
}
podman commit CONTAINER localhost/work       # running or not
ask debian:12 --state
ask localhost/work --since ID
```

```text
kind	path	package	version	note
added	/usr/local/bin/mytool	-	-	-
added	/etc/systemd/system/agent.service	-	-	a unit: a link to it in a .wants directory says whether it starts by itself
added	/etc/systemd/system/multi-user.target.wants/agent.service	-	-	starts by itself, with multi-user.target
changed	-	hostname	9.99	was 3.23+nmu1
changed	/root/.bashrc	-	-	read when a shell starts: 1 lines, was 0
state	-	-	7c1973be6df4d806	88 packages, 2 programs and 5 links of no package, 66 files that start something
```

A program that somebody put on `PATH`, a service that starts with the machine, another version of a package, and a line more for the shell.
A command that a note offers says `--root /img`, which is what the image is called in the container that asks.

A program is known by its SHA-256, its size, its mode and [what brought it](lsinstalled.md#programs-of-no-system-package), a file that
starts something by what it says, a link by where it leads, a package by its version. None by its inode or its times, so a copy has the
id of what it was copied from, and these can be compared:

- **Two images**, or an image and what somebody made of it, as above.
- **Two servers.** On each, `lsinstalled --root / --state`; then copy the file `~/.cache/lsinstalled/states/ID` of the one to the same place on
  the other, where only its user can write to it (`chmod 600`), and ask there `lsinstalled --root / --since ID`. That is the system: of the homes,
  only root's is looked at.
- **An unpacked archive**, if it was unpacked with the permissions that it has: `tar -xp`. Without the `p` each mode is cut by the `umask` of
  who unpacks, and every program and file that has another one is `changed`.

What is not compared, besides [what no state has](state.md#what-it-does-not-tell):

- **Whose a file is, and its [capabilities](https://man7.org/linux/man-pages/man7/capabilities.7.html)**: an unpacked copy has neither as they
  were. The note of a program that came or changed says what rights it gives; `--audit` says it of all of no package.
- **What this user cannot read**, or whose name is not text. The last line says of how many files, and `--since` then never says `same`, nor does `--need` exit
  with 0: ask as root of a server or of a disk of another machine.
- **An upgrade by pip into the system's Python**, when the script that it leaves in `PATH` is the same as before.
- **A program whose name is in the file list of a package**, also when somebody added it to that list. `--audit` compares those with
  what their package recorded.
- **Files outside `PATH`** such as `/app` and `/opt`: `podman diff` lists them. Nor the mode of the directories of `PATH`.
- **The configuration of an image**, which is in none of its files: what it starts, as which user and with which variables. `podman inspect` tells it.
- An empty `/etc/hosts` counts as none, as it is where the engine mounts its own: one that was emptied is told as `removed`.

These states are of another kind than those of the running machine, which go by stamps and cost no reading of the programs: an id of
the one asked of the other is an error, exit status 2, that says which command to use. So is an id of which the state is not kept here,
also when what is in DIR has that very id: whoever makes both images could look for two with the same 16 digits. A state of more than
1 MB is not kept, and the last line says so; the largest of an honest image so far has 24 KB.

## What is different

- **Paths** are as that system has them: `/usr/bin/git`, not `DIR/usr/bin/git`. A name that is a path is taken there too.
- **`PATH`** is `/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin`, and the home is `/root`: what an image sets for its
  programs is in its configuration, not in its files. A program somewhere else is `missing`, and the note says where it is when that
  is one of the usual places, as `/root/.cargo/bin` is and `/app` is not. The apps of Flatpak and snap are always looked for.
- **Who may run a program**: a file is `noexec` when its mode lets nobody run it, and not when it does not let whoever asks.
- **The processor** is not compared: the programs of an image for `aarch64` are not `noexec` on `x86_64`.
- **`--audit` reads every file**, as `--deep` does: the times that spare it that on the running system are what whoever made DIR says.
  `--deep` still adds the search for programs that run with more rights.
- **No cache** is read or written: one inside of DIR could say anything. Only the states asked for are kept, in the cache of whoever
  asks. A lookup takes 3 ms in place of 0.3, and more with many names that are links from one package to another.
- **`--state`** goes by content: [above](#what-an-agent-left-in-its-container).
- `--agents` is of the running system only.

A command offered in a note has the `--root` in it.

## Nothing leads out

Every path is opened by the kernel with DIR as its root (`openat2` with `RESOLVE_IN_ROOT`): a link to `/etc/shadow` or to
`../../../etc` leads to what DIR has there. Only files and directories are opened, never a pipe or a device that a stranger's image has in
the place of one. Nothing is written there. `tests/root.sh` checks it with `strace`.

A list or a database can be made to grow without end from a few kilobytes. Whatever takes more than 512 MB of memory, or for names,
lists and states more than 10 seconds of processor, ends with 2 and says so, without an answer: for a state that is some 15 GB of
programs of no package, or a fifth of that where the instructions of the processor for SHA-256 are not used (`aarch64`). An audit has no
such time, as it reads all there is: give it one with `timeout`. A name that could pass for more of a note, or for a command in it, is
told between quotes.

That is about reading an image safely. Whoever made it could write its package database as well: a clean `--audit` says that the files are
those of the database, not that they are those of the distribution. Asked from outside, though, the kernel and the
programs of a system that is not running cannot hide a file from it.

## Where it works

In the builds for `x86_64` and `aarch64`, on Linux 5.6 or newer with `/proc` mounted. Where the kernel or a sandbox does not allow `openat2`
it says so and ends with 2, as a build on std does ([no-libc.md](no-libc.md#one-source-built-twice)).

Compared on every pull request, for twelve distributions: the image seen from outside and lsinstalled inside of it say the same
(`tests/outside.sh`), and the image has the same id as a container of it that ran and was unpacked from a tar. The two builds, on a machine each, say the same of the same images (`tests/arches.sh`).
