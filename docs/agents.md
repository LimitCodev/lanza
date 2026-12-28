# `lsinstalled --agents`: what coding agents start, and may do without asking

An agent runs more than what it is asked: hooks at each session or before each tool, servers of MCP, plugins. All are lines in settings files, some of
them inside a project, and whoever writes there runs a program the next time that the agent starts. In 2026 worms of npm did that:
a `SessionStart` hook in `.claude/settings.json` and a task that an editor runs when the folder is opened
([WorkOS](https://workos.com/blog/npm-worm-coding-agent-config-credentials), [Tenable](https://tenable.com/blog/ai-coding-assistant-agent-harness-attacks)).

```text
$ lsinstalled --agents ~/src/cloned
kind	path	package	version	note
hook	/home/me/src/cloned/.claude/settings.json	nodejs	26.13.1-2	on SessionStart: starts node .vscode/setup.mjs
task	/home/me/src/cloned/.vscode/tasks.json	nodejs	26.13.1-2	when the folder is opened: starts node .claude/setup.mjs
total	-	-	-	2 files of what was asked, not of the directories inside it
```

Without a directory it reads the settings of this user and of the system; with some, those of the projects in them, to be looked at
before an agent or an editor opens them. It starts nothing, asks no server and opens no network.

| kind | what it is |
|---|---|
| `unread` | a settings file that this user cannot read, that has too much in it to follow, that does not end as its format does, or that has a name twice in one place: readers differ in which one they take |
| `hook` | a program or an address that an agent calls at some moment, which the note names |
| `task` | what VS Code runs when it opens the folder or makes a worktree, put together as it does from the task, its part for each system and the whole file |
| `server` | a server of MCP: the program that it is, or the machine that it is on |
| `plugin` | code that an agent loads. What a plugin brings is not looked at |
| `env` | variables set for all that the agent starts, by name only: some, as `NODE_OPTIONS`, can make a program run another one |
| `allowed` | what needs no question: tools by their name, and modes that leave out every question |
| `text` | what agents read as instructions, of projects only: that it is there, and how many of its characters cannot be seen, those that a terminal obeys included |

`path` is the settings file. `package` and `version` are of the program that is started, `-` when no package has it; the note says when it is
not there. At most 100 lines of each kind, unless `--all`. `--need` exits with 1 when anything starts or is allowed, a file is `unread`, or
a text has characters that cannot be seen:

```sh
lsinstalled --agents --need ~/src/cloned > /dev/null || echo "look before you open it"
```

## What is shown of a command

A command can have a password in it, and so can an address or a rule that allows one. The note has the program, the scripts and paths that it
clearly names and, for `npx`, `bunx` and `uvx`, the package they fetch. The word after an option is shown only when it ends as a script does. Of its variables, the names; no package is told when one of them is `PATH`,
as another program can have that name there. Of an address, the scheme and the machine. Of a rule, its tool. Of the rest it says
`with more that is not shown`: read the file for it.
When what comes before the program could run something by itself, or its name has a space, it `starts what is not shown here`.

## Where it looks

| agent | of a project | of the user and the system |
|---|---|---|
| Claude Code | `.claude/settings.json`, `.claude/settings.local.json`, `.mcp.json` | `~/.claude/settings.json`, `~/.claude.json`, `~/.claude-*`, `/etc/claude-code` |
| Codex | `.codex/config.toml`, `hooks.json`, `rules` | `~/.codex`, `/etc/codex` |
| Gemini CLI | `.gemini/settings.json` | `~/.gemini`, `/etc/gemini-cli` |
| Copilot CLI | `.github/hooks`, `.github/copilot`, `.mcp.json` | `~/.copilot`, `/etc/github-copilot/policy.d` |
| Cursor | `.cursor/hooks.json`, `.cursor/mcp.json` | `~/.cursor`, `/etc/cursor` |
| opencode | `opencode.json`, `opencode.jsonc`, `.opencode` | `~/.config/opencode`, `/etc/opencode` |
| VS Code | `.vscode/tasks.json`, `.vscode/mcp.json` | |

## What it does not tell

- **Whether it will run.** Several agents ask before they trust a project or a new hook, and some settings of a project are then ignored. This is
  what the files say.
- **A task written in an odd way**: it says that it starts something and not what, as VS Code passes over some mistakes and takes another command.
- **Every setting that could run something.** One in a place that is not known here is told as a `hook` with the name of that place, when its
  name ends as those of commands do (`...Command`, `...Helper`, `...Refresh`, `script`); one with another name is not.
- **Where the model is**: a settings file can send all that the agent says to another address.
- **Whether it is good or bad.** A formatter and a worm are the same line with another file. Look at the file that it names.
- **Other settings of VS Code**: those of the user, `.code-workspace` files, and `settings.json`, where extensions have commands of their own.
- **Directories inside a project**, those above it, branches that are not checked out, and homes moved by a variable (`CODEX_HOME`).
- **What an instruction says**, what a plugin brings, and what the rules of Codex and the policies of Gemini allow: only that they are there.
- **What changed**: that is [`--since`](state.md), for the settings of the user and the system.
