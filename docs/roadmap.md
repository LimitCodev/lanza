# Roadmap: what is left, in order

Measured state and the reasons behind each number are in [measurements.md](measurements.md) and
[query.md](query.md). Items here are open; each is done only when measured or tested as the rest.

## `lanza query`, from the agent tests

The agents in [query.md](query.md#tested-with-agents) answered everything right; these are the extra commands they
still ran.

1. **Why `noexec`.** Say why a file does not run for this user: its mode, owner and group (`0700 root`,
   `0750 root:wireshark`) and file capabilities. Asked for in rounds 2, 3 and 4.
2. **What a wrapper runs.** `~/.local/bin/docker` is a shell script that `exec`s podman; agents read the file to
   find out. A cheap answer: the `#!` interpreter, and the target of a one-line `exec`.
3. **Categories.** `browser` also finds Thunar (a file browser). The `.desktop` `Categories` (`WebBrowser`) in the
   output, or as a filter, would separate them.
4. **Owners outside pacman and dpkg.** Flatpak (`exports/bin/<app id>`: the app id and its version from the
   deploy), Nix, rpm (its database is sqlite). `package` is `-` there today.

## Launcher

5. **Per-key costs again.** `bench/keys.sh` with the incremental filter and the startup changes. It types on the
   real screen for about 5 minutes: nobody may use the keyboard meanwhile.
6. **Other launchers.** rlaunch and gmenu, named in the plan, are not reviewed yet ([research.md](research.md)).

## Decisions for the maintainer

7. A public remote, and merging `escala-dibujo` into `main`.
8. The weekly update routine (dependencies, `cargo deny`, the agent test of `query.md` run again).
