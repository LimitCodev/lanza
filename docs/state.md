# `lsinstalled --state` and `--since`: what changed

```sh
lsinstalled --state [--json]
lsinstalled --since ID [--all] [--need] [--json]
```

`--state` gives all that is installed a name of 16 digits. `--since` with that name tells what was installed, upgraded or removed
after it. An agent notes the name before it installs something, or at the end of a session, and later reads the difference
instead of the whole inventory again: about 100 bytes when nothing changed, against the 184 KB of `--all` on a desktop.

```text
$ lsinstalled --state
kind	path	package	version	note
state	-	-	26588b108e01d478	88 packages, 1 programs and 5 links of no package, 41 files that start something
$ apt-get install -y jq; dpkg -r hostname; install -m755 mine /usr/local/bin/
$ lsinstalled --since 26588b108e01d478
kind	path	package	version	note
added	/usr/local/bin/mine	-	-	last changed 2026-12-25T20:08:30Z
added	-	jq	1.6-2.1+deb12u3	-
added	-	libjq1	1.6-2.1+deb12u3	-
added	-	libonig5	6.9.8-1	-
removed	-	hostname	3.23+nmu1	-
state	-	-	543e76cde36937ca	90 packages, 2 programs and 5 links of no package, 41 files that start something
```

| kind | meaning |
|---|---|
| `added` | a package installed since, or a program on `PATH` that no package brought. A program's note says when it last changed, and what [`--audit`](audit.md) says of one: if it runs as another user, if anyone can write to it, what it hides, and where it leads if it is a link |
| `changed` | a package with another version, `was` the old one; a program of no package that is another file, or the same one written to, or with other permissions, or a link that leads elsewhere; a directory of `PATH` that this user could list and now cannot, or the other way round |
| `removed` | gone since. The note says when the program is still there and a package has it now, or this user cannot run it any more |
| `state` | always the last line. `version` is the name of what is installed now, which can be asked for next time; the note begins with `same` when nothing changed. Without this line the output was cut |

At most 100 lines of a kind are printed, unless `--all`; the last line says how many are left. `--need` exits with 1 unless nothing
changed. A name that is not kept here is an error, exit status 2, unless it is the one of what is installed now.

## What a state is

- Every package of pacman, dpkg, apk, rpm, Portage and xbps with its version, or versions.
- Every program in the directories of `PATH` that none of those packages has, with the stamp of its file: inode, ctime and size.
  The kernel moves the ctime with every change and no program sets it back ([caches.md](caches.md)). Those of Flatpak, Nix, snap and
  Homebrew are here, with the version these give them.
- Every link there that none of them has, and where it ends: `/usr/bin/awk` on Debian, or one that somebody put before the real
  program. When it ends at a package's program, in a `bin`, an `sbin` or a directory of `PATH`, that one is not looked at:
  it changes with its package.
- What starts by itself, and who is let in: [below](#what-starts-by-itself).
- Those directories. Not their order, nor how they are spelled: a login shell and an agent often have the same ones in another
  order. `--since` looks in the directories of the state, and in the home directory of the state; when
  `PATH` or `HOME` lead elsewhere by then it says so and never `same`.

That is a state of the running machine. With `--root DIR`, of a system that is not running, it has what each program holds in place of the stamp of its
file, and can be compared with that of another one: [root.md](root.md#what-an-agent-left-in-its-container). Neither kind can be asked about with the id
of the other: exit status 2, and the command to use.

The name is the first 16 digits of the SHA-256 of that, as text. The text is kept in `states/` in this user's cache, the last 64 of
both kinds, about 40 KB each. Where the home directory cannot be written to, as in some sandboxes, the last line says that the state was not
kept: set `XDG_CACHE_HOME` to a directory that can, for this call and for the `--since` after it. No name is given (`-`), and the note says why, when something could not be read to its end, a package
manager is at work, or files go on changing: a package missing from a list cut short would be told as removed. An error that does
not say "there is nothing here", as a failing disk's, counts as not read wherever it is met (`told` in `src/cmds.rs`).

## What starts by itself

An installer leaves more than programs: a service that starts with the machine, a line in `~/.bashrc`, a member more in the group `docker`,
a key that can log in, a hook that an agent runs in its next session. No list of packages has these, so a state has them too:

```text
$ lsinstalled --since b8bb6654ba189971
kind	path	package	version	note
added	/etc/systemd/system/multi-user.target.wants/nginx.service	nginx-common	1.22.1-9	starts by itself, with multi-user.target
added	/home/me/.config/systemd/user/default.target.wants/bank.service	-	-	starts by itself, with default.target
added	/var/lib/systemd/linger/me	-	-	the services of this user start at boot, without a login
added	/etc/group	-	-	me is in group docker, which is as good as root
changed	/home/me/.bashrc	-	-	read when a shell starts: 118 lines, was 114
```

| what | where |
|---|---|
| units of systemd: the links that start them, other names, masked ones, changes to them | `/etc/systemd`, `~/.config/systemd`, `/usr/local/lib/systemd`, `/run/systemd`; linger; timers set by `systemd-run` |
| cron, OpenRC, runit, `rc.local` | `/etc/crontab`, `/etc/cron.*`, users' tables, `/etc/runlevels`, `/var/service` |
| the desktop and the session | `autostart`, `.xinitrc`, i3, sway, Hyprland, Openbox, KDE |
| shells | the startup files of bash, zsh and fish, `/etc/profile.d`, `environment.d` |
| who is let in | accounts that can log in or are root, groups that lead to root or read what others cannot, `sudoers`, `doas`, polkit, PAM, SSH keys and server |
| coding agents | hooks, MCP servers, plugins, rules and permissions of Claude Code, Codex, Gemini CLI, Copilot CLI, Cursor and opencode, the user's and the system's |
| the rest | `ld.so.preload`, `sysctl.d`, kernel modules, udev, NetworkManager's and networkd-dispatcher's scripts, containers of systemd, hooks of the package manager, where packages come from and whose signature is trusted, certificate authorities, git's configuration, `/etc/hosts` |

The whole list is in `src/state/starts/places.rs`. Each is known by what it says and not by the stamp of its file: `usermod` writes the same
`/etc/passwd` again, and systemd its links. Of `.claude.json` only the parts that run something count, as its counters change every minute; the other settings of agents count whole.
The note says which parts of an agent's settings are new, changed or gone, in JSON and TOML: `new in it: hooks.SessionStart; changed in it: model`.
A part has one name, or two where agents have what they run, trust or need no question for; a name that is not a plain word is `?`. That a part changed is told, and never what it says.
No text of these files is kept or shown, since a job or a unit can hold a password: a state has the start of a SHA-256, of each part of an agent's settings too, and only this user can read it. The package is the one of
the file, and for a link to a unit, the one of the unit.

What this user cannot read (`/etc/sudoers`, the tables of cron) is known by its stamp: `changed, and this user cannot read it`.

It tells what will start again and not what is running now, and it is a receipt of what an installer did, not a search for an intruder. Left out:
what other users have in their home; a file edited in place in a directory this user cannot list; what these files read in turn (`source`,
`Include`); units that nobody's package put in `/usr/lib`; which projects a coding agent trusts; a password that changed in `/etc/shadow`; the text of the scripts that OpenRC and runit start; programs with special permissions outside `PATH`; Docker's restart policies; the
start of the kernel; and what runs on request, as D-Bus services and browser extensions.

## What it does not tell

- **A file changed inside a package**, by hand or by someone: that is what [`--audit`](audit.md) is for. The two together cover
  the packages and what is beside them.
- **Programs outside `PATH`**, and Flatpak apps and runtimes, unless `PATH` has the directory where Flatpak exports them.
- **A second architecture** of a package in the same version, as `libc6:i386` beside `libc6:amd64`: both are one line.
- **Anything, between a state with packages and one without**: a sandbox that hides the package database, or a database that was
  emptied. Every package would be told as gone and every program as new. When only half
  of dpkg's database is seen, `--state` gives no name. The last line says `not compared: only one of the two has
  packages`, never `same`, and `--need` fails.
- **Packages it cannot read**, on Clear Linux or Nix: the last line says so.
- **A directory of `PATH` whose name is not UTF-8**: it is left out without a word. A program with such a name is told.
- **That a package manager is at work, when it cannot be seen**: pacman's and dpkg's own files say so, and the kernel's list of
  locks (`/proc/locks`) for apk, rpm and xbps. One in another container on the same files is not in that list.
- **Anything about another machine.** Stamps have inodes in them, so two equal machines have two names. For that there is
  [`--root / --state`](root.md#what-an-agent-left-in-its-container) on both.
- It is no proof against root, who can rewrite the package database and this cache.
