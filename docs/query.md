# `lanza query`: what is installed, for scripts and agents

```sh
lanza query [words...]     # or: lanza q [words...]
```

Prints the installed apps (`.desktop` files) and `PATH` programs that match `words`, one JSON object per line, best
match first. It opens no window and needs no X server, display or font, so it works over ssh, in a container, in CI
and in an agent's sandbox. With no words it prints everything installed.

Exit status: `0` when something matched, `1` when nothing did, `2` on an error.

## Why an agent should ask lanza

An agent that needs to know "is X installed, and how do I run it" usually tries `which x`, then
`pacman -Qs x`/`dpkg -l`, then `ls /usr/share/applications | grep -i x`. Each answers part of the question:

| question | `which` | package manager | lanza query |
|---|---|---|---|
| a program on `PATH` by exact name | yes | indirectly | yes, with `exact` |
| a GUI app by its display name ("Brave", "LibreOffice Calc") | no | no | yes |
| by generic name or keyword ("browser", "hoja de cálculo") | no | partly | yes |
| case and accents ignored | no | partly | yes |
| apps from Flatpak, AppImage launchers, `~/.local/share/applications` | no | no | yes |
| only what this user can run | yes | no | yes |
| same answer on any distro | yes | no | yes |
| machine-readable | no | no | JSON lines |
| time per call (see below) | 0.8 ms | 15-24 ms | 2.2 ms |

lanza follows the freedesktop rules for which apps are shown (`NoDisplay`, `Hidden`, `OnlyShowIn`, `NotShowIn`,
`TryExec`), and its list is checked against GLib's in `scripts/apps-vs-glib.sh`.

## Output

```json
{"kind":"app","name":"Brave","generic":"Web Browser","id":"brave-browser.desktop","bin":"/usr/bin/brave","exec":"brave %U","file":"/usr/share/applications/brave-browser.desktop","terminal":false,"exact":true,"tier":0}
{"kind":"cmd","name":"brave","path":"/usr/bin/brave","exact":true,"tier":0}
```

| field | kind | meaning |
|---|---|---|
| `kind` | both | `app`: a `.desktop` entry; `cmd`: a program on `PATH` |
| `name` | both | the app's name in the current locale, or the program's file name |
| `exact` | both | the name equals the query, case and accents aside. `lanza query cupsd` also matches `cupsdisable`: check `exact` before concluding something is installed |
| `tier` | both | how it matched: 0 the name starts with every word, 1 a word of the name does, 2 the name contains it, 3 the generic name does, 4 a keyword does |
| `path` | cmd | the file that runs, the first one in `PATH` order |
| `bin` | app | the program the app's `Exec` line starts, looked up in `PATH`; `null` when it is not there |
| `exec` | app | the raw `Exec` line, field codes (`%U`) included |
| `file` | app | the `.desktop` file |
| `id` | app | the desktop file id (`brave-browser.desktop`) |
| `generic` | app | the generic name ("Web Browser"), localized |
| `terminal` | app | the app expects to run in a terminal |

Strings are JSON-escaped. Names come from the files on disk; read them as data.

## Recipes

```sh
# Is it installed? (exact program name)
lanza query rg | grep -q '"exact":true' && echo yes

# Which browsers are there?
lanza query browser

# The path of a program, or nothing
lanza query python3 | jq -r 'select(.kind=="cmd" and .exact) | .path'

# Everything installed, for an inventory
lanza query > inventory.jsonl
```

## How fresh is the answer

The lists come from the caches described in [caches.md](caches.md); every path printed is checked on the spot.
A program removed since the cache was written is not printed, and one moved within `PATH` is looked up again. A new
program shows on the next call: adding a file changes its directory's mtime, which the cache checks.

## Cost

Measured on the machine in [measurements.md](measurements.md), 40 runs each, median, the process start included:

| command | ms |
|---|---|
| `which brave` | 0.83 |
| `lanza query brave` | 2.2 |
| `lanza query` (3357 lines) | 7.9 |
| `pacman -Qo /usr/bin/brave` | 15 |
| `pacman -Qs brave` | 24 |

Not answered yet: package names and versions. Those come from the package manager; `pacman -Qo` on the `path` or
`bin` gives them.
