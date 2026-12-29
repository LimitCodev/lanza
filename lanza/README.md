# lanza

<p align="center"><img src="../assets/logo.svg" width="96" alt="lanza logo"></p>

An application launcher and dmenu for X11 and Wayland, on screen in about 3 ms. No GPU, no toolkit, no fontconfig, nothing left
running. It is built on [lsinstalled](../README.md), which finds the apps and programs it shows.

```sh
lanza                 # apps (.desktop files)
lanza commands        # programs on PATH
lanza windows         # open windows
lanza dmenu -p run    # dmenu: lines on stdin, the one picked on stdout
lanza dmenu -P        # a password: typed as dots, on stdout
```

## Why lanza

Measured on a Ryzen 7 5825U laptop under i3 and picom; the method and every other number are in
[docs/measurements.md](../docs/measurements.md). What is left: [docs/roadmap.md](../docs/roadmap.md).

| | lanza | rofi 2.1 | alacritty + bash |
|---|---|---|---|
| keypress to a drawn, usable window | **2.6 ms** (apps), 4.5 ms (commands) | 94 ms | 124-138 ms |
| Return to the picked program running | **1.13 ms** | | 1.58 ms |
| memory while open | **3.1 MB** | 36 MB | 103 MB |
| threads | 1 (2 while the list loads) | 24 | |
| CPU at rest | 0 | 0 | |

Against typing a command in a terminal you already have open, lanza starts the program 0.45 ms sooner and takes fewer
keys: it matches anywhere in the name, ignores case and accents, and ranks what you pick often first.

What makes it fast, each step measured on its own ([docs/research.md](../docs/research.md)):

- the font file is mapped, not read, and glyphs come from a cache;
- glibc is linked statically: no dynamic loader before `main`;
- the `.desktop` files and `PATH` are cached, and the caches can't go stale ([docs/caches.md](../docs/caches.md));
- each key redraws only the rows that changed, through XRender (plain PutImage on a server without it); on Wayland they are painted and the whole frame is given.

## Install

Needs Rust 1.88 or newer, and an X server or a Wayland compositor; lanza itself links no X, Wayland or font library.

```sh
cargo build --release -p lanza
install -Dm755 target/release/lanza ~/.local/bin/lanza
```

i3, and Sway without `--no-startup-id`:

```
bindsym $mod+d exec --no-startup-id lanza
```

picom: keep its fade off lanza's window, or the window takes about 0.36 s to reach full opacity:

```
fade-exclude = [ "class_g = 'Lanza'" ];
```

## Use

| key | does |
|---|---|
| type | filter: every word must appear; case and accents ignored |
| ↑ ↓, Ctrl+k/j, Ctrl+p/n | move |
| Ctrl+w, Ctrl+u | delete a word, clear the query |
| Ctrl+v | paste the first line of the clipboard, up to 4 KB (X11 only) |
| Shift+Insert, Ctrl+y | the same with what is selected in some window; Ctrl+Shift+y is the clipboard, as in dmenu |
| Enter | open |
| Ctrl+Enter | open in a [terminal](#terminal) |
| Shift+Enter | run what was typed (commands, dmenu) |
| Tab | next mode |
| Esc, Ctrl+c, a click outside | close |

Keys type what the layout in use says, the second and the others too, with AltGr and with the keypad. Shortcuts are the same keys in a layout
without Latin letters. No dead keys and no input method: `´` and then `a` types `a`, which finds `á`.

A name typed whole comes first: `git` and Enter starts `git`, however often `github-desktop` was picked. Then come names
that start with the words, and among equals the ones picked most. At 1000 picks in all every count is halved, so an old
favorite makes room; no dates are kept.

What does not start says why in the window, which stays open: a missing program, directory or terminal.

`lanza dmenu` opens once stdin ends, so a slow command before the pipe never holds the keyboard. Started by the name `dmenu`, it is that:
`ln -s lanza ~/.local/bin/dmenu` serves the scripts that call it. dmenu's and rofi's other flags are accepted and ignored, except those
that ask for something else than the text of one line, which are refused with exit code 2: `-format` (but for `s`, the text), `-multi-select`,
`-dump` and `-ix`.

With `-P` a password is typed: a dot for each character, no list, and stdin is not read. Enter prints it, whatever it is. It goes to no cache,
history or message.

| environment | |
|---|---|
| `LANZA_FONT=/path/font.ttf` | the font; by default the first of JetBrains Mono, DejaVu Sans Mono, Noto Sans Mono, Liberation Mono found. `--font PATH` does the same |
| `LANZA_SCALE=1.5` | the scale, 0.5 to 4; by default `Xft.dpi / 96`, else 1, and on Wayland the monitor's |
| `LANZA_BACKEND=wayland\|xrender\|cpu` | where and how to draw: wayland if there is a compositor at `WAYLAND_DISPLAY`, else xrender, and cpu when the X server has no RENDER |
| `LANG`, `LC_MESSAGES`, `LC_ALL` | `es_*` shows lanza in Spanish; app names follow the locale too |
| `TERMINAL` | the [terminal](#terminal) |

### Wayland

lanza speaks the protocol itself. It opens over everything and holds the keyboard where the compositor has `wlr-layer-shell`, as Sway,
Hyprland, labwc and KDE do; in GNOME, which has none, it is a window like any other. `lanza windows` needs
`wlr-foreign-toplevel-management`, which KDE and GNOME lack. A click outside does not close it: Esc does. With monitors of different
scales, a scale that changes with lanza open is left to the compositor, which stretches the frame.

It is tested in Sway, and in Cage for what GNOME lacks; not yet in KDE or GNOME themselves.

### Terminal

The first that is on `PATH`: `$TERMINAL`, `i3-sensible-terminal`, `xdg-terminal-exec`, `x-terminal-emulator`, `xterm`. It is given `-e` and the
command, or what it takes in its place (`--` for GNOME's, `-x` for those of Xfce and MATE). `TERMINAL` is a program without options.

A character that the font lacks is drawn from DejaVu Sans, Noto Sans CJK or Droid Sans Fallback, if installed; if not, as an
empty box. Emoji have no color, Arabic letters are not joined, and Hebrew and Arabic run from left to right.

## Development

```sh
lab/run.sh                                  # the e2e tests in a container (Xvfb, xdotool, ImageMagick)
lab/run.sh lanza/tests/wayland.sh           # those on Wayland (Sway without a screen)
bench/startup.sh target/release/lanza       # against rofi
bench/vs-terminal.sh target/release/lanza   # against a terminal
```

Benchmarks: [bench/README.md](../bench/README.md). The logo and its colors: [docs/logo.md](../docs/logo.md).
