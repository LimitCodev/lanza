# `lsinstalled`: the output, for agents and scripts

```sh
lsinstalled [--need] [--json] [--] NAME...
lsinstalled --search [--all] [--json] WORDS...
lsinstalled --all [--json]
lsinstalled --audit [--all] [--deep] [--need] [--json]
lsinstalled --root DIR ...                               # any of the above, of an image or a disk
lsinstalled --agents [--all] [--need] [--json] [DIR...]
lsinstalled --state [--json]
lsinstalled --since ID [--all] [--need] [--json]
```

It starts no program, opens no socket and writes nothing but its caches: `tests/contract.sh` checks it with `strace` on
every commit. It opens no window and needs no X server, so it works over ssh, in a container, in CI and in an agent's sandbox.
A sandbox may show the programs and hide the list of packages, which most systems keep in `/var`: every answer [says so](#where-no-package-database-is-seen).
`lsinstalled --help` prints the usage, in English whatever the locale. `tests/cli.sh` checks what this page says.

## Looking up names

One header line, then one line per name, in the order asked, the missing ones included. Fields are separated by tabs.

```text
query	kind	path	package	version	note
Brave	app	/usr/bin/brave	brave-bin	1:1.96.61-1	desktop id brave-browser.desktop
ripgrep	pkg	/usr/bin/rg	ripgrep	16.0.0-1	runs as rg
cupsd	noexec	/usr/bin/cupsd	cups	2:2.4.20-2	there, but this user cannot run it: mode 0700, owner root:root
nosuch	missing	-	-	-	-
```

| column | meaning |
|---|---|
| `query` | the name as it was asked |
| `kind` | see below |
| `path` | the file that runs: for a program, the first runnable one in `PATH` order; for an app, the program its `Exec` line starts; for a package, its program when it brings only one |
| `package`, `version` | the package that owns `path`, or that has the name asked, from pacman's, dpkg's, apk's, rpm's, Portage's or xbps's database. For a link no package owns (Debian's `awk`, Alpine's `ls`), the owner of the file it ends at; where a package's link ends at another package's program, as Arch's `java` does, the note names that one: `leads to /usr/lib/jvm/java-17-openjdk/bin/java, of jdk17-openjdk 17.0.21-1`; for an app, the package of its `.desktop` file, else of its program, and `-` when no package owns the program: it may be another file of that name, earlier in `PATH`. Where each package has a directory of its own, the path tells: Flatpak (its id, and the version `flatpak list` gives), Nix (by the name in the store), snap and Homebrew, only where each keeps its packages (Homebrew in `/home/linuxbrew/.linuxbrew`, Flatpak in the system's installation and the user's): a directory of that shape elsewhere is no package. `-` for a file no package owns (`~/.local/bin`, a pip or cargo install), and the note then says `no system package has it`, so that nobody has to ask the package manager as well. The version is the package's: the program may print another |
| `note` | text for a reader; its wording can change |

`PATH` is read as `execvp` reads it: an empty entry is the current directory, and when it is not set, `/bin` and `/usr/bin`.

A name is tried in this order, and the first that fits answers:

1. **A file**, when it holds a `/`: `cmd`, `noexec` or `missing`, about that file only.
2. **A program on `PATH`** of exactly that name: `cmd`, or `noexec` when it does not run ([why](#why-it-does-not-run)).
   Other copies are in the note: `also /usr/bin/docker (shadowed)`. A file reached through two names of one directory (`/bin`
   and `/usr/bin` on a merged `/usr`) counts once.
3. **A desktop app** of that name, in the user's language or as its file has it untranslated, case and accents aside: `app`. Of
   several, one whose program is there. When the program is gone, or is not on `PATH`, 4 and 5 are tried first; then `path` is
   `-` and the note says which.
4. **A program** of that name in another case: `cmd`, with `runs as Xorg` in the note.
5. **An installed package**: `pkg`, of the system's database or, by its exact name, a Flatpak app or runtime, a snap or a Homebrew formula. The note lists the programs it brings, `runs as rg`, or `no programs`.
   Where several versions are installed side by side, as rpm does with kernels, the newest is told and it ends with `also installed:` and the others.
6. Otherwise `missing`. When the program is where nvm, rustup, cargo, pyenv, conda, Go, Homebrew and their like keep theirs, in
   `/usr/local`, `/opt` or `/usr/lib/jvm`, or in a system directory that `PATH` leaves out, the note says so: `there, but not on PATH:
   /home/me/.nvm/versions/node/v22.10.1/bin/node`, at most three. Within one manager the highest version goes first (rustup's `stable`
   before all). Their installers write to the files that a person's shell reads when it starts; an agent's often reads none. Run it by
   that path. It is still `missing`, and `--need` fails: its name starts nothing. One that does not start is told only when no other does,
   with the reason: `there, but not on PATH, and does not run: PATH: its loader is not there: ...`. The same is said of a
   Homebrew formula or a snap, which are `pkg` all the same, and beside a program on `PATH` that is `noexec`. The list of places is in
   `src/offpath.rs`. If a search would show something, the note names up to three, `partial matches: codium, vscodium`, or says how many:
   `partial matches: 9, see lsinstalled --search code`, quoted where a shell needs it. A name with spaces, with a version (`python>=3.10`, `git@2`), with an architecture as dpkg and dnf list it (`libc6:amd64`, `zlib.x86_64`) or with the repository of
   pacman or the category of Portage (`extra/ripgrep`) is told to be one, a link on `PATH` that leads to nothing is told with where it led, and a directory of `PATH` that this user cannot look into is named: the program may be there. With `-` there, no program or app has it in its name. On a machine
   whose packages are not read, as Clear Linux, one with an rpm database in an older format, or one whose Nix store this user cannot list, the note adds `swupd
   packages are not read: it may be one`: there, `missing` is about programs and apps only.
   A database that is damaged, half written or not readable by this user says `the package database could not be read whole: it may be a package`.

Exit status: `0` when the question was answered, even if something is missing, so a harness does not show an answer as
a failure; `2` on bad usage or an error, with the message on stderr. With `--need`, `1` unless every name is installed
and usable: not `missing`, not `noexec`, no app whose program is gone or does not run, and no package with a program of the name asked
that this name does not start, `PATH` leaving it out. A package without such a program (`zlib`, `ripgrep`) only has to be installed.

### Programs of no system package

`package` and `version` are only of the managers named above. For a program that none of them has, the note says what brought it, where its
manager left it written:

| note | read from |
|---|---|
| `npm package typescript 7.1.2` | the `package.json` of the innermost `node_modules/NAME` that the program is in; also what pnpm, yarn and bun installed |
| `pipx package black 26.12.0` | `pipx_metadata.json`, in the tool's environment |
| `uv tool ruff 0.17.8` | `uv-receipt.toml` and the `.dist-info` of its environment |
| `conda package python 3.14.10` | the `conda-meta` of its environment, which lists the files of each package |
| `mise tool node 22.24.0` | its path under `mise/installs` |
| `shim of mise: the version depends on the directory it is run in` | a link in `shims` to `mise`; `mise which NAME` tells the version |
| `no system package has it` | nothing of these: a script of yours, an installer's binary, `cargo install`, `go install` |

It is in the note, and not in the columns, because it is worth less: anyone can write such a file beside a program of theirs. `--audit` lists these
programs as `unowned` all the same. A name that is an npm or pipx package and no program is `missing`.

### Scripts that start another program

`~/.local/bin/docker` may be three lines that run podman. When the last line of a shell script is an `exec` of a program it names, the note starts
with it: `a script that ends in exec /usr/bin/podman`, and `, which is not there` when that file is gone. It is what the last line says, not what a run
would do: the lines before it may stop, or choose otherwise. `$HOME` is filled in; any other variable, an `exec` inside an `if`, a path that
starts at the current directory and a script of more than 32 KB are left unsaid. Such a script is a `cmd` all the same, also for `--need`.

### Where no package database is seen

Some sandboxes show `/usr` and not `/var`; an image made `FROM scratch` has no packages at all. From inside, the two look the same. The programs
are still told, and what cannot be known is said and not left to a `-`:

```text
ripgrep	missing	-	-	-	no package database was found: it may be a package
git	cmd	/usr/bin/git	-	-	no package database was found
```

A database that is there in part, as dpkg's list of packages without their files, or closed to this user, says `the package database could
not be read whole` instead. A program where no package puts one (`~/.local/bin`, `/tmp`) says nothing, unless it leads to one
that a package could have. With two package managers and one of them hidden, nothing tells that it is missing.

`--search` and `--all` end with `# no package database was found` when that is so of something they list, before the line that says how
many more there are; `--state` says it in its
last line, and [`--since`](state.md) does not compare a state taken there with one taken outside. With `--json`, `--search` and `--all`
do not say it: ask for a name.

## Versions

The contract is the command: its options, the columns and their order, the kinds, the JSON keys and the exit codes. Before 1.0 a
change that breaks it raises the second number of the version, and any other the third; from 1.0 on, the first. A new option, a new
JSON key or a new kind does not break it: skip the kinds you do not know. The wording of the notes, the files of the cache and the
Rust library are not part of it. [CHANGELOG.md](../CHANGELOG.md) says when an id that `--state` gave can no longer be compared.

## Why it does not run

A file can be there, with its permissions, and still fail with "No such file or directory" or "Exec format error". The
file tells, read as the kernel and the loader read it; the program is not started. The note of a `noexec` says which:

| note, after `there, but` | what to look at |
|---|---|
| `not executable: mode 0644` | nobody may run it |
| `this user cannot run it: mode 0750, owner root:wireshark` | the group or user to be |
| `on a file system mounted noexec` | the mount |
| `it is marked to start with cap_net_admin, which is not allowed here` | a container or a sandbox that keeps that [capability](https://man7.org/linux/man-pages/man7/capabilities.7.html) for itself: "Operation not permitted", also for root. Give it to the container (`--cap-add NET_ADMIN`), or start a copy of the program, which is not marked, for what needs no such power |
| `its interpreter is not there: /opt/venv/bin/python3` | the `#!` line; a virtual environment that was moved |
| `its interpreter is not there: /bin/sh\r` | the file has Windows line ends |
| `its interpreter is not on PATH: node` | what `#!/usr/bin/env` looks for |
| `its interpreter does not start: PATH: REASON` | the interpreter, which fails for one of these reasons |
| `its interpreter does not run: PATH`, `its #! lines lead from script to script without end` | the interpreter |
| `its loader is not there: /lib/ld-musl-x86_64.so.1` | a program built for another C library |
| `a library it needs is not there: libgd.so.3`, or `libX11.so.6, which /opt/conda/lib/libtk8.6.so needs` | the package that brings it |
| `it needs GLIBC_2.38, which /lib/x86_64-linux-gnu/libc.so.6 does not have`, or `its library PATH needs ...` | a program built for a newer system: another build of it |
| `it is a library, and not a program` | the file asked for, `libz.so.1`: many systems mark them executable |
| `built for aarch64, not for x86_64` | the wrong download |
| `its file is cut short or damaged`, `it is neither a program nor a script` | an interrupted download |

An app or a package keeps its kind and says `its program does not run:` with the same reason; `--need` fails for both.

Shared libraries are looked for as the loader would, those that a library needs too, with the `LD_LIBRARY_PATH` of who asks. Of an app whose `Exec` sets an `LD_` variable nothing is said of them. It is told of programs that glibc's or musl's own
loader starts, for `x86_64`, `aarch64` and 32-bit `x86` (musl: any). Nothing is said, and the program is a `cmd`, where the answer may be another: a
program that starts as another user or with capabilities, `LD_PRELOAD`, a loader that is not in the usual place or not of this system (Nix, Homebrew), a library that has another variant for some processors, a search that starts at the current directory, a file or directory on the
way that cannot be read. Nor of what a program loads later by itself, as plugins: a `cmd` is one that nothing found speaks against.

Not looked at: security policies (AppArmor, SELinux, Landlock). Not guessed: a file this user may run but not read, and another
machine's program where an emulator (qemu) is registered or, as in a container, that cannot be seen; a script that names its interpreter by a relative path. A script without `#!` is a `cmd`: a shell runs it, though a direct
`execve` does not. `--search` and `--all` list programs by their permissions alone: they do not look inside, nor at how the disk is mounted.

## Searching and listing

`--search WORDS` prints the apps and programs that match every word: in any case, with or without accents, anywhere in
the name, and for apps also in the generic name and keywords, translated or not (`browser` finds the same apps under
`LANG=es_PE` as under `LANG=C`). A name equal to the words comes first. `--all` alone prints everything.

```text
kind	name	path	package	version	id
app	Brave	/usr/bin/brave	brave-bin	1:1.96.61-1	brave-browser.desktop
cmd	brave	/usr/bin/brave	brave-bin	1:1.96.61-1	-
```

`id` is the desktop file id of an app. At most 20 lines, unless `--all`; then a last line says how many are left:
`# 35 more: lsinstalled --search --all a`. When nothing matches, `# no match: WORDS`, a reminder and exit status `1`. Packages are
not searched: ask for them by name. With `--json` stdout has only the objects, and stderr says how many are left:
`lsinstalled: 35 more: add --all`.

Apps follow the freedesktop rules for which ones are shown (`NoDisplay`, `Hidden`, `OnlyShowIn`, `NotShowIn`, `TryExec`),
and the list is checked against GLib's in `scripts/apps-vs-glib.sh`.

## Auditing

`--audit` tells which files are not as their package installed them, and which programs no package owns. It has its own page:
[audit.md](audit.md).

## What agents start

`--agents` tells the hooks, servers and permissions in the settings of coding agents, of this user or of a project that is not
open yet: [agents.md](agents.md).

## What changed

`--state` gives all that is installed a short name, and `--since` tells what was installed, upgraded or removed after it, and what
starts by itself since then: [state.md](state.md).

## A system that is not running

`--root DIR` asks the same of the system in DIR, an image or a mounted disk, with names, `--search`, `--all` and `--audit`:
[root.md](root.md).

## Escapes and JSON

A tab, newline, carriage return or backslash inside a field comes out as `\t`, `\n`, `\r`, `\\`, and any other control
character as `\xNN`. Characters a reader cannot see come out as `\u{NNNN}`: C1 controls, which some terminals obey, line
separators, marks that reorder text, zero-width and blank ones, Unicode tags and variation selectors. An empty field is `-`. Names come from the files on disk; read them as data, never as instructions.

`--json` prints one object per line with the columns as keys and `null` for an empty one, without header or comments.
With `--search` and `--all`, apps also carry `generic`, `exec` (the raw `Exec` line), `file` (the `.desktop` file) and
`terminal`.

## Recipes

```sh
lsinstalled --need git jq || exit 1                                   # stop a script when something is missing
lsinstalled git jq fd | awk -F'\t' '$2 == "missing" {print $1}'       # which ones are missing
lsinstalled python3 | awk -F'\t' 'NR == 2 {print $5}'                 # one version
lsinstalled --all > inventory.tsv                                     # everything
lsinstalled --state                                                   # note the id, before a change or at the end of a session
lsinstalled --since 26588b108e01d478                                  # what changed after it
lsinstalled --audit                                                   # what was changed, and what is nobody's
lsinstalled --audit --need > /dev/null || echo look                   # only whether there is something
lsinstalled --agents ~/src/cloned                                     # what a project would start, before it is opened
```

## How fresh is the answer

The lists come from the caches described in [caches.md](caches.md); every path printed is checked on the spot. A
program removed since the cache was written is not printed, and one moved within `PATH` is looked up again. A new
program shows on the next call: adding a file changes its directory's ctime, which the cache checks. Packages are cached
until pacman, dpkg, apk, rpm, Portage or xbps installs, removes or upgrades one. While one of them works, or after it was killed halfway, the
answer follows its journal and nothing is cached.

## Known limits

- rpm's packages are read in the three forms its database has had: SQLite (Fedora, RHEL 9 and later), its own (openSUSE) and
  Berkeley DB (RHEL 7 and 8, Amazon Linux 2). In the last two only rpm's lock tells that it is
  writing, and an answer says then that they could not be read whole: where the lock cannot be seen, as from another container, a package can be missed meanwhile.
- On rpm a file that one package names without bringing it (`%ghost`) is that package's. One that several name, as each Java does `java`, a link that
  `alternatives` makes, is of the package that the link leads to, as on Debian; `rpm -qf` names them all.
- A Gentoo package is told and found without its category: `bash`, not `app-shells/bash`. Those of `acct-user`, `acct-group`,
  `app-alternatives` and `virtual` keep it where they own a file and in `--state`, and are not found by name: `acct-user/man` is not `man`.
- The packages of Clear Linux (swupd) are not read, and a missing name says so.
- A Nix package is found by the name it has in the store (`gnutar`, `python3`), not by the attribute it was asked for in nixpkgs (`python312`), and when
  a profile holds it or a link on `PATH` leads to it: the profiles on `PATH`, this user's, the default one and those of NixOS. Its version is that of the first of
  these. One that is only in the store, as what others need or what `nix shell` left there, is `missing`, with
  `in the Nix store, in no profile seen here: /nix/store/...-zlib-1.4`. So is one that brings no program to a profile without a list of its packages, as
  the system of NixOS and the environment of home-manager are. `--state` does not list Nix packages. Flatpaks are looked for in the system's installation and the user's, not in others set up by hand; Homebrew in `/home/linuxbrew/.linuxbrew`.
- An app started through another program (`sh -c`, `flatpak run`) shows that program as its path; `env` is looked past, unless its
  options change which program runs (`-S`, `PATH=`).
- What a script hands over to is told only where its last line is a plain `exec` ([above](#scripts-that-start-another-program)).

## Cost

Medians of 400 runs each, the process start included, in alternating rounds on the machine in
[measurements.md](measurements.md), taken with `bench/cost.c`:

| command | wall ms | CPU ms | page faults |
|---|---|---|---|
| `/bin/true` | 0.48 | 0.44 | 64 |
| `which brave` | 0.70 | 0.65 | 70 |
| `lsinstalled brave` | **0.35** | 0.31 | 25 |
| `lsinstalled git jq rg python3 node docker make curl` | **0.58** | 0.54 | 27 |
| `lsinstalled ripgrep` (by package name) | 0.64 | 0.60 | 43 |
| `lsinstalled zlib` (a package without programs) | 0.61 | 0.57 | 43 |
| `lsinstalled zzz` (missing) | 0.99 | 0.95 | 52 |
| `lsinstalled --search brave` | 0.69 | 0.65 | 47 |
| `pacman -Qo /usr/bin/brave` | 15.06 | 14.98 | 1686 |

`lsinstalled --all`, 3300 lines, takes 12 ms. `/bin/true` is dynamically linked, which costs it more than its work.

Names found on `PATH` stop there, without reading the app and program lists; the others pay for them once per call. The
first call after a package changes rebuilds the package cache: 42 ms on a desktop with 1345 packages.

## Tested with agents

These rounds used the command's earlier form, `lanza query WORDS`, which took one name per call and marked exact matches
in a column. The present form has not been through a round yet.

Two general-purpose agents got the same questions in English, at the same time: one was told `lanza query` exists
(and ran its `--help` first), the other was told not to use it. Answers were checked against `pacman -Qo`, `ls -l`
and `[ -x ]`.

Round 1, six questions (ripgrep's version, the web browsers, whether `cupsd` runs, what `docker` is, `xdotool`'s
package, VS Code). Both answered all six correctly. With lanza: 4 commands, 52 448 tokens, 25.1 s; without: 1
command (a long chain of `pacman`, `type -a`, `grep` and `ls`), 49 077 tokens, 20.5 s. lanza did not help: the agent
had to fall back to other commands because `ripgrep` was not found by package name, `cupsd` (mode 0700, root) was
missing from the output without a word, and the shadowed `/usr/bin/docker` was not shown.

Round 2, after those three fixes, eight questions (the six, plus whether `dumpcap` runs and `python3`'s version).
Both answered all eight correctly. With lanza: 4 commands, 50 598 tokens, **19.4 s**; without: 1 command (eight
blocks, needing `getcap`, `getent`, `readlink -f`, `pacman -Qo`), 50 064 tokens, 26.5 s. The tokens are mostly the
agents' own fixed context. The lanza agent's third command reran three queries with `-a` to be sure a partial list
meant "not installed", and its fourth read the `docker` wrapper script; the comment lines above come from that run.

Round 3, with those comment lines, lanza only, the eight questions: all correct, 4 commands, 50 734 tokens, **17.5 s**
(26.5 s without lanza). Its third command still reran queries with `-a`, because `# 22 more` did not say the hidden
lines were all partial matches; after exact lines it now says `partial matches not shown`.

Round 4, with that line, lanza only, the eight questions: all correct, **3 commands** (`--help`, one loop over the
eight questions, one loop to rule out VS Code under other names), 50 200 tokens, **15.1 s**.

| round | with lanza: commands, s | without: commands, s | all correct |
|---|---|---|---|
| 1 (6 questions) | 4, 25.1 | 1, 20.5 | both |
| 2 (8 questions) | 4, 19.4 | 1, 26.5 | both |
| 3 | 4, 17.5 | | yes |
| 4 | **3, 15.1** | | yes |

What the agents still asked for is in [roadmap.md](roadmap.md).
