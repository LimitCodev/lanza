<a href="https://limitcodev.github.io/lsinstalled/">
<picture>
  <source media="(max-width: 700px)" srcset="site/readme/cover-narrow.svg">
  <img src="site/readme/cover.svg" width="100%" alt="lsinstalled. It's installed. But which one runs? A beam of light goes along PATH: the docker in ~/.local/bin takes it, and the one in /usr/bin stays in its shadow.">
</picture></a>

# lsinstalled

[![ci](https://github.com/LimitCodev/lsinstalled/actions/workflows/ci.yml/badge.svg)](https://github.com/LimitCodev/lsinstalled/actions/workflows/ci.yml)

**[Try a simulation in the browser](https://limitcodev.github.io/lsinstalled/#demo)** &nbsp;·&nbsp; [Install](#install) &nbsp;·&nbsp; [The page](https://limitcodev.github.io/lsinstalled/)

Tells AI agents and scripts what is installed on a Linux machine: packages, programs, desktop apps and files, with path,
package and version, what changed since, and which files are not as their package installed them.

```sh
$ lsinstalled git rg zlib docker nosuch
query	kind	path	package	version	note
git	cmd	/usr/bin/git	git	2.56.1-1	-
rg	cmd	/usr/bin/rg	ripgrep	16.0.0-1	-
zlib	pkg	-	zlib	1:1.4-1	no programs
docker	cmd	/home/me/.local/bin/docker	-	-	also /usr/bin/docker (shadowed); no system package has it
nosuch	missing	-	-	-	-
```

One call answers what `which`, the package manager and `ls /usr/share/applications` answer between them, one line per
name, in the order asked. A name can be a program, a desktop app, a package or a file. It tells apart what is missing
from what is there but cannot run, and says when another copy hides behind the first in `PATH`.

It writes nothing but its own cache, in `~/.cache/lsinstalled`, runs none of the programs it describes, never opens the network
and leaves nothing running: `tests/contract.sh` checks it with `strace` on every commit. It is about the machine, not about a
project's dependencies (`npm ls`, `pip list`).

**Status:** open source under the MIT license. Version 0.1.0, the first one: [how to install it](#install). What is
next: [docs/roadmap.md](docs/roadmap.md). Issues and pull requests are welcome.

<picture>
  <source media="(max-width: 700px)" srcset="site/readme/steps-narrow.svg">
  <img src="site/readme/steps.svg" width="100%" alt="Three beams of light along PATH. Two copies of docker: the first one runs. A broken black that hides the good one. A node that is installed, outside of the light.">
</picture>

## Use

```sh
lsinstalled NAME...               # is each one installed: path, package, version
lsinstalled --need git jq         # the same, and exit 1 unless all are there and usable
lsinstalled --search browser      # apps and programs matching a word
lsinstalled --all                 # everything, for an inventory
lsinstalled --state               # a short id of all that is installed
lsinstalled --since ID            # what was installed, removed or set to start after that id
lsinstalled --audit               # files that are not as installed, and programs of no package
lsinstalled --root DIR NAME...    # the same of a container image or a disk, without starting it
lsinstalled --agents DIR          # hooks, MCP servers and permissions that a project brings
lsinstalled --json NAME...        # one JSON object per line
```

Every mode is an option, never a bare word, so no program name can be taken for one. Columns, exit codes and recipes:
[docs/lsinstalled.md](docs/lsinstalled.md).

| question | `which` | package manager | lsinstalled |
|---|---|---|---|
| several programs in one call | yes | yes | yes |
| which package owns it, which version | no | one more call each | same line |
| by package name (`ripgrep` for `rg`) | no | yes | yes |
| a package with no program (`zlib`) | no | yes | yes |
| a desktop app by its name ("LibreOffice Calc") | no | no | yes |
| a copy hidden by an earlier `PATH` entry | `which -a` | no | yes |
| there, but this user cannot run it | no | does not say so | yes |
| there, but not on `PATH` (nvm, rustup, conda, `/usr/sbin`) | no | no | yes |
| what was installed or removed since last time | no | in its log, if at all | one short id: [how](docs/state.md) |
| what an installer left to start by itself, or let in | no | no | same answer |
| what a cloned project makes an agent start, before it is opened | no | no | yes, starting nothing: [how](docs/agents.md) |
| which files changed since they were installed | no | yes, reading every file | yes, reading those that may have changed: [how, how fast and what it cannot see](docs/audit.md) |

Packages come from pacman's, dpkg's (also in distroless images), apk's, rpm's, Portage's and xbps's own databases. Those of Flatpak, Nix, snap
and Homebrew are told by their paths. On other systems (Clear Linux) programs and apps are found, and `package` is `-`.

### When to use something else

| for | use |
|---|---|
| a list of all that an image or a directory brings, to look for known vulnerabilities | [syft](https://github.com/anchore/syft) and a scanner that reads it |
| questions in SQL, also over many machines and all the time | [osquery](https://github.com/osquery/osquery) |
| whether an MCP server or a skill is dangerous | [agent-scan](https://github.com/snyk/agent-scan), which starts the servers to ask them, once you agree, and needs a token of Snyk |
| packages of npm, PyPI and others known to be compromised, on a developer's machine | [bumblebee](https://github.com/perplexityai/bumblebee) |

`lsinstalled` is about one machine, needs no account and answers for a name in about a millisecond. It says what there is, and judges nothing.

## For AI agents

Add this line to `AGENTS.md`, or to `~/.claude/CLAUDE.md` for Claude Code, which does not read the first where a project has a `CLAUDE.md`:

```text
To learn what this machine has, run `lsinstalled`: `lsinstalled NAME...` tells whether programs, apps or packages are installed, with path, package and version; `lsinstalled --audit`, which files are not as their package installed them and which programs no package brought; `lsinstalled --state` gives an id, and `lsinstalled --since ID` what changed after it. The version is the package's: run a program with `--version` when the exact one matters.
```

[skills/lsinstalled](skills/lsinstalled/SKILL.md) says the same as a skill, with how to read an answer: copy the directory to
`~/.claude/skills/`, or wherever your agent looks for them.

Since it changes nothing but its cache, the whole command can be allowed without a prompt, in Claude Code with
`"allow": ["Bash(lsinstalled *)"]`.

## Install

Linux only. One file for `x86_64` and one for `aarch64`, which need no library, from the
[releases](https://github.com/LimitCodev/lsinstalled/releases):

```sh
file=lsinstalled-$(uname -m)-linux
curl -fL --remote-name-all "https://github.com/LimitCodev/lsinstalled/releases/latest/download/{$file,SHA256SUMS}"
grep "$file" SHA256SUMS | sha256sum -c && install -Dm755 "$file" ~/.local/bin/lsinstalled
```

`gh attestation verify "$file" --owner LimitCodev` tells that this project's workflow built it (0.1.0 did so when the repository
was still called `lanza`). To build it, Rust 1.88 or newer:

```sh
cargo build --release -p lsinstalled
install -Dm755 target/release/lsinstalled ~/.local/bin/lsinstalled
```

## In this repository

| | |
|---|---|
| `src/` | `lsinstalled`: the command and its library, one dependency |
| [`lanza/`](lanza/README.md) | an application launcher for X11 and Wayland built on the library, on screen in about 3 ms |

```sh
scripts/check.sh      # format, clippy (pedantic), tests, cargo-deny, the app list against GLib, e2e on Xvfb
```

Rules for changes, by people or agents: [AGENTS.md](AGENTS.md). Caches: [docs/caches.md](docs/caches.md).
How answers are checked: [docs/testing.md](docs/testing.md).
Why there is no std or C library in `lsinstalled`: [docs/no-libc.md](docs/no-libc.md).

## License

MIT. See [LICENSE](LICENSE).
