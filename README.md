# lanza

<p align="center"><img src="assets/logo.svg" width="96" alt="lanza logo: a spear"></p>

An application launcher for X11 that is on screen in under 3 ms and answers "is this installed?" for scripts and
agents in about 2 ms. No GPU, no toolkit, no fontconfig; three dependencies. *Lanza* is Spanish for both "launch" and "spear".

**Status:** open source under the MIT license. This is the first release, 0.1.0: it works and is tested, and it is
still being improved. What comes next is in [docs/roadmap.md](docs/roadmap.md); issues and pull requests are welcome.

```sh
lanza                 # apps (.desktop files)
lanza commands        # programs on PATH
lanza windows         # open windows
lanza dmenu -p run    # dmenu: lines on stdin, the one picked on stdout
lanza query firefox   # no window: is it installed, where, which package and version
```

## Why lanza

Measured on a Ryzen 7 5825U laptop under i3 and picom; the method and every other number are in
[docs/measurements.md](docs/measurements.md). What is left: [docs/roadmap.md](docs/roadmap.md).

| | lanza | rofi 2.1 | alacritty + bash |
|---|---|---|---|
| keypress to a drawn, usable window | **2.6 ms** (apps), 4.5 ms (commands) | 94 ms | 124-138 ms |
| Return to the picked program running | **1.13 ms** | | 1.58 ms |
| memory while open | **3.1 MB** | 36 MB | 103 MB |
| threads | 1 (2 while the list loads) | 24 | |
| CPU at rest | 0 | 0 | |

Against typing a command in a terminal you already have open, lanza starts the program 0.45 ms sooner and takes fewer
keys: it matches anywhere in the name, ignores case and accents, and ranks what you pick often first.

What makes it fast, each step measured on its own ([docs/research.md](docs/research.md)):

- the font file is mapped, not read, and glyphs come from a cache;
- glibc is linked statically: no dynamic loader before `main`;
- the `.desktop` files and `PATH` are cached, and the caches can't go stale ([docs/caches.md](docs/caches.md));
- each key redraws only the rows that changed, through XRender (plain PutImage on a server without it).

## For agents and scripts: `lanza query`

```sh
$ lanza query brave
exact	kind	name	path	package	version	id
1	app	Brave	/usr/bin/brave	brave-bin	1:1.96.61-1	brave-browser.desktop
1	cmd	brave	/usr/bin/brave	brave-bin	1:1.96.61-1	-
```

One call, 2 ms, answers what `which`, the package manager and `ls /usr/share/applications` answer between them: GUI
apps by their display, generic or keyword names, programs on `PATH`, only what this user can run, every path checked
on the spot, with the package and version that own it (pacman or dpkg). A package name works too (`ripgrep` finds
`rg`), and it says when a name is shadowed by an earlier `PATH` entry (`shadowed`) or there but not runnable by this
user (`noexec`). When something has the exact name, only those lines are printed; otherwise the output is capped at
20 lines, tab-separated, the fewest tokens for an agent to read; `--json` gives every field, `-a` every match. It
needs no display, so it works over ssh and in sandboxes. Exit 0 when something runnable matched, 1 when nothing did.
`lanza query --help` for the rest; fields and recipes: [docs/query.md](docs/query.md).

## Install

Needs Rust 1.85 or newer and an X server; lanza itself links no X or font library.

```sh
cargo build --release
install -Dm755 target/release/lanza ~/.local/bin/lanza
```

i3:

```
bindsym $mod+d exec --no-startup-id lanza
```

picom: keep its fade off lanza's window, or the window takes about 0.36 s to reach full opacity:

```
fade-exclude = [ "class_g = 'lanza'" ];
```

## Use

| key | does |
|---|---|
| type | filter: every word must appear; case and accents ignored |
| ↑ ↓, Ctrl+k/j, Ctrl+p/n | move |
| Ctrl+w, Ctrl+u | delete a word, clear the query |
| Enter | open |
| Ctrl+Enter | open in a terminal (`i3-sensible-terminal`) |
| Shift+Enter | run what was typed (commands, dmenu) |
| Tab | next mode |
| Esc, Ctrl+c, a click outside | close |

| environment | |
|---|---|
| `LANZA_FONT=/path/font.ttf` | the font; by default the first of JetBrains Mono, DejaVu Sans Mono, Noto Sans Mono, Liberation Mono found. `--font PATH` does the same |
| `LANZA_SCALE=1.5` | the scale, 0.5 to 4; by default `Xft.dpi / 96`, else 1 |
| `LANZA_BACKEND=xrender\|cpu` | how to draw; xrender by default, cpu when the server has no RENDER |
| `LANG`, `LC_MESSAGES`, `LC_ALL` | `es_*` shows lanza in Spanish; app names follow the locale too |

## Development

```sh
scripts/check.sh      # format, clippy (pedantic), tests, cargo-deny, the app list against GLib, e2e on Xvfb
lab/run.sh            # the e2e tests in a container (Xvfb, xdotool, ImageMagick, shellcheck)
bench/startup.sh target/release/lanza       # against rofi
bench/vs-terminal.sh target/release/lanza   # against a terminal
```

Rules for changes, by people or agents: [AGENTS.md](AGENTS.md). Benchmarks: [bench/README.md](bench/README.md).

## License

MIT. See [LICENSE](LICENSE).
