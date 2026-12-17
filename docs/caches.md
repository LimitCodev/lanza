# Caches

lanza keeps three files under `$XDG_CACHE_HOME/lanza` (`~/.cache/lanza`). They exist only to skip work at startup.
The rule for all three: **a cache is used only when nothing it was built from changed**. Any doubt means scanning
again, never showing something stale. Deleting the directory is always safe.

All three are written to a temporary file and renamed into place, so a lanza starting while another writes reads
the old file or the new one, never half of one. Each ends with a marker line, so a file cut short is never used.

A stamp is `inode.mtime_seconds.mtime_nanoseconds.size` of a file or directory, or `-` when it does not exist.
Nanoseconds matter: a file edited in the same second the cache was written still shows.

## `apps`: the parsed `.desktop` files

Saves reading and parsing about 80 files (1.1-1.6 ms). Key: the locale, `XDG_CURRENT_DESKTOP` (it decides
`OnlyShowIn`) and the list of data directories (`XDG_DATA_HOME`, `XDG_DATA_DIRS`).

Stamped: every directory walked, subdirectories included (an entry added, removed or renamed moves its directory's
mtime), and every `.desktop` file read (an edit in place moves its own mtime). A missing directory is stamped too, so
creating it shows.

`TryExec` is tested on every start, not cached: installing or removing the program it names changes no `.desktop`
file.

tofi's cache, the closest prior art, checks only the top-level directories, compares whole seconds and writes in
place; each of those misses a change. See [research.md](research.md).

## `cmds`: the programs on `PATH`

Saves a `stat` of every entry of every `PATH` directory (3400 on a desktop Arch: 11.2 ms to a drawn window in the
commands mode, 4.5 ms with the cache). Key: the `PATH` directories in order, each once.

Stamped: each `PATH` directory. Installing, removing or upgrading a package renames files in it, which moves its mtime.

What a directory stamp cannot see is a file changing mode in place (`chmod +x`) or a symlink's target appearing. So
the entries that failed the test (not runnable, dangling links) are stored apart and tested again on every start;
there are about 20. The opposite, a program losing its x bit in place, is caught where it matters: `lanza query`
checks every path it prints.

"Runnable" means this user can run it: a file executable by everyone passes in one `stat`; anything else is asked of
the kernel with `access(X_OK)`, as `command -v` does. The list equals `find -L $PATH -maxdepth 1 -type f -executable`
and Python's `shutil.which` for every program.

## `glyphs`: rasterized glyphs

Saves rasterizing the glyphs of the first frame (about 0.6 ms). Key: the font file's path and stamp. Stored: the
coverage of every glyph drawn at the current sizes, written at exit (after the picked program is already running) and
only when the run drew new glyphs.

## Checks

- Unit tests in `src/appcache.rs`, `src/cmds.rs` and `src/glyphcache.rs`: round trip, every kind of invalidation, a
  file cut short.
- `scripts/apps-vs-glib.sh` passes with an empty and with a full cache.
- The command list was compared with `find` and `shutil.which` with an empty and with a full cache, and eight changes
  were made live (add, add non-executable, `chmod +x`, new `PATH` directory, remove, dangling link, link fixed,
  a program shadowing another): each showed on the next start.
