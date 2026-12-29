# Caches

`lsinstalled` keeps four caches under `$XDG_CACHE_HOME/lsinstalled` (`~/.cache/lsinstalled`), which the `lanza` launcher
shares, and `lanza` one more, `glyphs`, in its own directory. They exist only to skip work at startup. The rule for all: **a cache is used only when nothing it was built from changed**. Any doubt means scanning
again, never showing something stale. Deleting them is always safe.
`states/`, beside them, is no cache but what [`--state`](state.md) was asked to remember: deleted, `--since` does not know the old names.

They are written to a temporary file and renamed into place, so one process starting while another writes reads
the old file or the new one, never half of one. Each ends with a marker line, or tells its size, so a file cut short is never used.

A stamp is `inode.ctime_seconds.ctime_nanoseconds.size` of a file or directory, or `-` when it does not exist. ctime, not
mtime: it moves with every change mtime sees and with `chmod`, and no program can set it back, while `tar`, `rsync -t`
and `cp -p` put mtime back. Five rules keep a stamp from vouching for something it did not see:

1. It is taken **before** reading what it stands for, so a change during the read moves it.
2. When the change it saw is less than 20 ms old (2 s on a file system that keeps whole seconds), another change could
   leave the same stamp: the answer is given and nothing is saved.
3. When a directory or a database is there and cannot be read (a sandbox, mode 0711), or only in part (a disk or a network
   mount that fails halfway), or a package manager is at work, what was read is an answer and not a cache.
4. The package databases are stamped again **after** reading: one that changed meanwhile is read again, twice at most, and a name
   not found in one that never stood still says that it may be installed.
5. The device is not part of it: it changes with every container of one image, and the cache would never serve twice.

Not covered: two disk images built whole, with every ctime set to the same second, that share one cache directory.

## `apps`: the parsed `.desktop` files

Saves reading and parsing about 80 files (1.1-1.6 ms). Key: the locale, `XDG_CURRENT_DESKTOP` (it decides
`OnlyShowIn`) and the list of data directories (`XDG_DATA_HOME`, `XDG_DATA_DIRS`).

Stamped: every directory walked, subdirectories included (an entry added, removed or renamed moves its directory's
stamp), and every `.desktop` file read (an edit in place moves its own). A missing directory is stamped too, so creating
it shows. When a directory cannot be listed nothing is saved.

`TryExec` is tested on every start, not cached: installing or removing the program it names changes no `.desktop`
file. Only the apps that can match what is asked are taken out of the cache and tested; the stamps are all checked.

tofi's cache, the closest prior art, checks only the top-level directories, compares whole seconds and writes in
place; each of those misses a change. See [research.md](research.md).

## `cmds`: the programs on `PATH`

Saves a `stat` of every entry of every `PATH` directory (3400 on a desktop Arch: 11.2 ms to a drawn window in the
commands mode, 4.5 ms with the cache). One list per directory, each with
its stamp, and none for `PATH` as a whole: a terminal, the window manager and an agent have different ones, mostly of the
same directories, and with one list for all of `PATH` each threw out the other's.

Stamped: each directory. Installing, removing or upgrading a package renames files in it, which moves its stamp, and
that directory alone is read again. Two names of one directory (`/bin` on a merged `/usr`) share a list. A directory that
is there and cannot be listed gets none, so each start tries it again: a list written inside a sandbox hides nothing
outside. When a list is added, those of directories outside this `PATH` stay while their stamp holds, up to 64 in all.

What a directory stamp cannot see is a file changing mode in place (`chmod +x`) or a symlink's target appearing. So
the entries that failed the test (not runnable, dangling links) are stored apart and tested again on every start;
there are about 20. The opposite, a program losing its x bit in place, is caught where it matters: `lsinstalled`
checks every path it prints.

"Runnable" means this user can run it: a file executable by owner, group and others passes in one `stat`; anything else is asked of
the kernel with `access(X_OK)`, as `command -v` does. The list equals `find -L $PATH -maxdepth 1 -type f -executable`
and Python's `shutil.which` for every program.

Each list is stored sorted by name, so loading merges runs already in order; of two programs of one name, the one in the
first directory of `PATH` stays.

A query does not go through the names one by one. It looks in the text, 32 bytes at a time, for the first and last byte of
the longest word asked, and reads only the lines where both are; a name that is not ASCII is always read, as its accents
have to be folded first. See `src/needle.rs`.

## `pkgs`: which package owns each program

Used by `lsinstalled` only. Saves reading every package's file list: 1345 packages and 380 000 lines on a desktop
Arch, 42 ms; `pacman -Qo` would cost 15 ms per program. Stored: the files in a `bin` or `sbin` directory, in a
`PATH` directory named otherwise (`/usr/bin/core_perl`), or in the directory of an app binary a query printed
(`/usr/lib/firefox`), each with its directory resolved through symlinks (`/bin/ls` on a merged `/usr` is
`/usr/bin/ls`), and the package and version that own it; then each installed package by its name in lower case, with its version and
its programs, if any (`zlib` has none).

The file is not loaded. It has 260 KB, and each 4 KB of them brought into a new process costs a page fault, more than
finding the line does. So the lines are in order, in blocks of 4 KB, and the fourth line of the file is a guide: the size
of each block and the first key in it. A name takes two small reads: the head with the guide, and its block. More than 32
programs are found in one pass over every block with programs. A block that cannot be read, or that holds zeros after a
power cut, makes the cache count as none: a line not seen would say that no package owns the program. See
`src/pkg/index.rs`.

After an upgrade, agents may ask many things at once. The first call takes a lock (`pkgs.lock`, an empty file that stays)
and makes the cache; the others wait and use it. The kernel frees the lock when its holder dies, and nobody waits more
than 1 s: who has waited that long, or cannot write there, answers on its own.

The third line lists the directories indexed besides `bin` and `sbin`. A query that prints a path in a directory not
listed rebuilds the cache with that directory added to the ones already there: the few
directories apps keep their binaries in and those of files asked for by path. At 64 it starts over with those asked for, since every file of
every package is compared with the list, and a call that asks for more than 64 is answered and not kept: the first `lsinstalled firefox` costs 45 ms, every later one 2 ms.

Only directories a package can fill are added (`/usr`, `/opt`, `/etc`, not `/usr/local`, a home or `/tmp`): agents bring
a new `PATH` directory per session, and each would rebuild the cache. One that no longer exists is dropped.

Stamped: pacman's `var/lib/pacman/local` (one directory per installed package, named with its version: installing,
removing or upgrading adds or removes one), dpkg's `var/lib/dpkg/info` (a `.list` file per package),
`var/lib/dpkg/status`, `var/lib/dpkg/updates` (its journal), `var/lib/dpkg/diversions` and `var/lib/dpkg/status.d` (of a distroless image), apk's `lib/apk/db/installed` (`usr/lib/apk` too), and
rpm's `rpmdb.sqlite` with its log, `Packages.db` or `Packages`. xbps's directory and its `pkgdb-0.38.plist`; Portage's `var/db/pkg`, which it touches at every change, and
the directory of each category, for programs that write there and do not.
Nothing is written on a machine without any of them, while pacman's `db.lck` exists, while dpkg's journal holds a file, while
rpm's log holds changes,
or when a database cannot be read to its end or, with pacman, a file list is missing. In that last case a name not found says so in its note. A lock or a journal left by a killed package manager means
a scan on every call until it is repaired; the answers stay right.

## `libs`: where the loader finds libraries

To say whether a program lacks a library, its libraries are looked for where glibc's loader does, and that is mostly in `/etc/ld.so.cache`.
A desktop's has 170 KB and 3100 libraries, and reading it costs a tenth of a millisecond, nearly all of it page faults. All but 34 names lead
to a file of that name in `/usr/lib`. So what is stored is that directory and the lines of the other names, 3 KB.

Stamped: `/etc/ld.so.cache`, which ldconfig replaces by a new file. Only what the list says is kept, not what is in the directories: every library is
opened and read each time. A list of less than 32 KB, as a container has, is read whole and nothing is stored; so is one with more than 256
libraries out of the one directory.

## `glyphs`: rasterized glyphs

Saves rasterizing the glyphs of the first frame (about 0.6 ms). Key: the font file's path and stamp. Stored: the
coverage of every glyph drawn at the current sizes, written at exit (after the picked program is already running) and
only when the run drew new glyphs. A character that the font lacks is not stored: what it is drawn from depends on the other
fonts installed, which the key does not say.

## Who may write them

A cache is believed when its stamps match, and anyone can read a stamp. So it matters who wrote the file:

- It is read only when this user or root owns it and nobody else can write it. Otherwise it is ignored and made again.
- It is created readable by this user alone (0600, in a 0700 directory): it tells what is installed.
- The temporary file must not exist before, so a link planted under its name is not followed. In a directory of another
  user nothing is written: root running with a user's `HOME` scans on every call instead.
- A temporary file whose writer was killed goes when the same cache is next written, once it is a minute old.
- Only regular files are read, up to 64 MB, and `.desktop` files up to 1 MB: a FIFO would never answer, `/dev/zero` never
  end.

This cannot tell apart two programs of the same user. **Do not let a sandbox write to the cache directory of the user
outside it**: it could change what `lsinstalled` answers there and, through the `Exec` lines in `apps`, what the launcher
starts. Mount it read-only, or point `XDG_CACHE_HOME` elsewhere inside; without a cache every answer is the same, later.

## Checks

- Unit tests in `src/appcache.rs`, `src/cmds/lists.rs`, `src/pkg/tests.rs` and `lanza/src/glyphcache.rs`: round trip, every kind of
  invalidation, a file cut short.
- The owners were compared with `pacman -Qo` for all 3302 programs on the development machine and with `dpkg -S` for
  all 486 in the Ubuntu lab container: all equal.
- `tests/cli.sh` puts a FIFO, `/dev/zero` and a forged list others can write where a cache or a `.desktop` file goes;
  `tests/contract.sh` checks with `strace` that nothing else is written, that of 12 calls at once one makes the package
  cache, and that a stopped one holds nobody.
- `scripts/apps-vs-glib.sh` passes with an empty and with a full cache.
- The command list was compared with `find` and `shutil.which` with an empty and with a full cache, and eight changes
  were made live (add, add non-executable, `chmod +x`, new `PATH` directory, remove, dangling link, link fixed,
  a program shadowing another): each showed on the next start.
