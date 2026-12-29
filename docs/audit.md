# `lsinstalled --audit`: what is not as it was installed

```sh
lsinstalled --audit [--all] [--deep] [--need] [--json]
```

Only what was installed, upgraded or removed since some moment is told by [`--since`](state.md), in a few milliseconds.

Compares every file of every package with what pacman, dpkg, apk, rpm, Portage or xbps recorded when it was installed, and adds the programs
on `PATH` that no package answers for. On a desktop with 1344 packages, 328 660 files, it takes 0.14 s on eight processors and 0.85 on one; `pacman -Qkk`, which finds the same
differences, takes 73. It runs no program, writes nothing but its caches and needs no root.

```text
kind	path	package	version	note
altered	/usr/bin/git	git	1:2.39.5-0+deb12u3	its content differs; last changed 2026-12-25T18:14:13Z
altered	/usr/bin/scp	openssh-client	1:9.2p1-2+deb12u10	a link to /tmp/evil, was a file; last changed 2026-12-25T18:14:13Z
gone	/usr/bin/ssh-add	openssh-client	1:9.2p1-2+deb12u10	-
unowned	/usr/local/bin/ls	-	-	hides /usr/bin/ls
total	-	-	-	13368 files of 172 packages: 4780 compared, 7923 not changed since their package was installed, 664 with nothing recorded to compare; dpkg records neither permissions nor owners; not shown: 1 config, see lsinstalled --audit --all
```

| kind | meaning |
|---|---|
| `altered` | the content, size, permissions, owner or type is not the recorded one, it has capabilities that rpm did not record, or a link leads elsewhere |
| `gone` | recorded and not there, and not left out on purpose |
| `unread` | it may have changed and this user cannot tell; also a directory of `PATH` that this user cannot list or go into |
| `unowned` | a program in a directory of `PATH` that no package brought, also when another of its name hides it: yours, or someone's. The note says if it runs as another user, or with powers of root (file capabilities: `runs with cap_setuid whoever starts it`); `marked to`, where the kernel does not do it: a script, or a mount with `nosuid`; if anyone can write to it, and what it hides |
| `noexec` | a program that does not run, and [why](lsinstalled.md#why-it-does-not-run) |
| `config` | configuration whose content was edited, as it is meant to be, or cannot be read: counted, and listed with `--all`. One with looser permissions, another owner, a link in its place or a link that leads elsewhere is `altered` |
| `total` | always the last line: how many files, how many were compared, and what this answer does not cover. Without it the output was cut |

At most 100 lines of a kind are printed, unless `--all`; the last line says how many are left. `altered` is not `attacked`: a
package's own scripts change a permission or fill a cache now and then. It is the short list to look at.

`--need` exits with 1 when anything is altered, gone or unread, and when the answer is not a whole one: no package database, one
that is empty, damaged or being written, a package whose list of files was lost, a changed file whose package has no digests.

## Why it is fast: what is not read

Reading 18 GB takes 40 s with the files in memory or on a fast disk, and on that desktop 24 of 288 000 files had been touched since
they were installed. The kernel knows which. It moves a file's ctime with every change, of content, permissions, owner or
name, and no call sets it back: `touch -d` and `cp -p` forge the mtime alone. So a file is taken as installed, without opening it, when

- its ctime lies between the first and the last moment of its package's installation, which the package manager's own record
  has: the ctimes of `mtree` and `files` for pacman, the three seconds before that of the `.list` for dpkg, the ten before `INSTALLTIME` for rpm or before that of `CONTENTS` for Portage; and
- its ctime is not its mtime: a file that someone writes to gets both at once; and
- it is not configuration, which a package manager may touch and leave as it was edited.

Everything else is read and compared. That is every file when the times prove nothing:

- **An image or a restored copy.** Its times are of the copying. The record gives itself away, as its mtime is older than its ctime.
  A cloud machine is often half of each: GitHub's Ubuntu runner has 193 285 files of packages, and 85 826 of them came with its base
  image. Its first audit takes 3 min 27 s, which is its disk, and the next one 9 s.
- **A record touched later.** The installation would have lasted more than ten minutes, or the package's other files are older
  than it.
- **A package that took longer** to install than dpkg's three seconds or rpm's ten: right, only slower.
- **xbps**, whose record does not tell when a file came: every one is read.
- **apk**, which keeps one file for all packages. Alpine's are few: 0.08 s for 39 packages.

Nothing is assumed of a file the times do not vouch for, and `--deep` leaves the times aside and reads all. It also looks [outside `PATH`](#programs-that-give-more-rights-wherever-they-are).

## Programs that give more rights, wherever they are

A copy of a shell with `chmod u+s` in `/opt/x` or `/var/tmp` makes root of whoever starts it, and is on no `PATH`. `--deep` looks into every
directory for setuid, setgid and file capabilities, and tells those of no package as `unowned`, with what they give. Nothing less than a look at
every file finds them: neither change moves a time of the directory.

- **Every disk of this machine**, each once, though it is mounted in several places. Not what is on another machine or answered by a
  program (NFS, sshfs), which can make an audit wait for ever: the last line names each one left out, and any type of file system not
  known here. FAT and what the kernel makes up have no such marks.
- **What this user cannot look at** is counted in the last line; as root there is next to nothing. Where `/proc` does not say what is mounted
  nothing is searched, the last line says so, and `--need` fails.
- **Programs of a package** are named in the last line where the package does not record the mark: all of them with dpkg, Portage and xbps, and capabilities
  with any, as only rpm records them and not of every file. `su` and `passwd` are to be expected there, and `perl` is not.
- **Containers and snapshots** are whole systems with a `su` of their own. Each store is one line with a count, and `--all` tells
  every program in it. A file that lies in a store and not inside a container is told as any other.
- Seen where the audit runs: in a container, the container.

## Many processors

The packages are shared among as many processes as there are processors, eight at most: [how](no-libc.md#many-processors-one-thread).
The answer is the one that a single process gives, byte by byte, and it stays so when they cannot be made or are killed
halfway. A container that is given the time of one processor gets one, and so does one
with less than 64 MB of memory.

## What it cannot see

- **Root who knows how this works**, unless `--deep`. The times are made to go together again with no more than `touch` and `chmod`:
  the record, every file of the package, the record again. A directory prepared while the package was being installed and
  renamed into place later passes too, as renaming it moves its own ctime and not those of its files. `--deep` finds both.
- **Root who rewrites the package database**, or the kernel's answers, gets past `--deep` as well, as past any check that trusts the
  machine it runs on. Then the disk has to be looked at from another.
- **Portage and xbps record** neither permissions nor owners; Portage, no sizes, and an MD5. The last line says so.
- **dpkg records little:** an MD5, no permissions, no owner, not where a link leads. The last line counts the files with nothing recorded.
- **Not covered:** files that no package brought, outside `PATH`, unless `--deep` finds that they give more rights; Flatpak, snap, Nix and Homebrew; capabilities of the files of a package (`getcap -r /usr`), but for rpm, which records them: those that a file has besides are
  told, and not those that lack, as many official images (Fedora, Rocky Linux) are packed without any; other extended attributes and ACLs; rpm's owners other than `root`, as it records names.
- Of a directory only a door left open is told: others may write to it and did not before, it has another owner, or it is no
  directory any more. An administrator who moves one to another disk and leaves a link sees it told: it is so.
- **A distroless image** has the digests of its packages in `var/lib/dpkg/status.d`, and leaves out many of their files on purpose. Those
  gone are counted in the last line and told with `--all`; `--need` fails for them, as they are not there.
- **A huge file** put in the place of one that dpkg or apk brought is read to its end, as they record no sizes.
- In a container that does not know a file's user or group, that one is not compared. Nor in a gVisor sandbox that shows root's files as
  nobody's, `/usr` among them. On any other kernel a `/usr` of nobody's is told as altered.

## Checked against

| | with | result |
|---|---|---|
| this desktop, Arch | `pacman -Qkk` | the same 121 files; pacman adds one directory with stricter permissions |
| the same | `--deep`, 288 080 files read | nothing that the times had vouched for was altered |
| Debian 12, Alpine, Fedora and AlmaLinux 9, fresh and with packages added; Ubuntu 24.04, fresh | nothing altered | nothing told |
| Debian 12, Alpine and Fedora, after forging a program's content with its size and mtime kept, setting a setuid bit, deleting, replacing by a link and editing configuration | `dpkg --verify`, `apk audit` | all found; the setuid bit not on Debian, which records none |

### Against the other tools

In containers with some compilers added, eight processors, files in memory; medians of 7 alternating rounds. The nine changes made on purpose:
the content of a program with its size and mtime kept, a setuid bit, a program removed, a link in place of a program, edited configuration,
another owner, a directory open to all, a program of no package that hides `ls`, and a program with the content of another.

| Arch, 95 272 files of 223 packages | wall | CPU | found, of 9 |
|---|---|---|---|
| `lsinstalled --audit` | 159 ms | 915 ms | 9 |
| `paketkoll --trust-mtime check` 0.3.16 | 119 ms | 697 ms | 7: not the content with its mtime kept, nor the program of no package |
| `paccheck --file-properties` | 671 ms | 670 ms | 6: nor the configuration |
| `lsinstalled --audit --deep` | 462 ms | 2576 ms | 9 |
| `paketkoll check` | 362 ms | 2499 ms | 8 |
| `paccheck --file-properties --sha256sum` | 2320 ms | 2319 ms | 7 |
| `pacman -Qkkq` | 2118 ms | 2117 ms | 7 |

| Debian 12, 21 824 files of 254 packages | wall | CPU | found, of the 6 that dpkg's records or `PATH` can show |
|---|---|---|---|
| `lsinstalled --audit` | 70 ms | 537 ms | 6 |
| `lsinstalled --audit --deep` | 296 ms | 2346 ms | 6 |
| `paketkoll check` | 221 ms | 1494 ms | 5: not the program of no package |
| `dpkg --verify` | 1106 ms | 1106 ms | 5 |
| `debsums -ca` | 1492 ms | 1492 ms | 5 |

So [paketkoll](https://github.com/VorpalBlade/paketkoll) is the faster one, by a quarter, when both read everything and when both go by times.
On the untouched Arch image it tells 28 267 files that the image leaves out on purpose (`NoExtract`), paccheck 233 and `pacman -Qkkq` 229;
`lsinstalled` tells 3. That paccheck and `pacman -q` pass over edited configuration is their choice, and each has an option for it.

An independent review found 19 faults in the first version. What could be mended is now a test: an emptied database that passed for a clean machine,
edited `/etc/sudoers` that a reinstallation vouched for, `/etc/shadow` open to all told as an edit. The numbers are in
[measurements.md](measurements.md#what-is-not-as-it-was-installed).
