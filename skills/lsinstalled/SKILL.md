---
name: lsinstalled
description: Tells what is installed on this Linux machine, in one call. Use before installing anything, when a command is not found or runs the wrong version, to ask for a program's path, package or version, to learn what was installed or removed since an earlier moment, to find files that are not as their package installed them, and to see which hooks, MCP servers and permissions a cloned project brings before it is opened.
license: MIT
compatibility: Linux, with the lsinstalled command on PATH
---

# lsinstalled

It writes nothing but its own cache, needs no root, and answers in milliseconds. One line per name, fields separated by tabs.

| To learn | Run |
|---|---|
| whether programs, apps or packages are there | `lsinstalled NAME...` (all the names in one call) |
| what matches a word | `lsinstalled --search WORD` |
| what changed since some moment | `lsinstalled --state` before, then `lsinstalled --since ID` |
| what is not as it was installed, and programs of no package | `lsinstalled --audit` |
| what agents start and may do unasked, here or in a project | `lsinstalled --agents`, `lsinstalled --agents DIR` |
| what a container image or a mounted disk holds, without starting it (not in 0.1.0) | `lsinstalled --root DIR NAME...`, also with `--search`, `--all`, `--audit` |

```text
query	kind	path	package	version	note
rg	cmd	/usr/bin/rg	ripgrep	14.1.1-1	-
zlib	pkg	-	zlib	1:1.3.1-2	no programs
node	missing	-	-	-	there, but not on PATH: /home/me/.nvm/versions/node/v22.10.1/bin/node
```

- `kind`: `cmd` runs by that name, `app` is a desktop app, `pkg` an installed package, `noexec` is there and does not run (the note says
  why), `missing` starts nothing by that name.
- Read the note. A `missing` one may be there, but not on `PATH`: run it by the path given, do not install it again. `also ... (shadowed)`
  is another copy, hidden behind the first. `no package database was found` means that packages cannot be seen from here.
- `a library it needs is not there: libX.so.1` (not in 0.1.0): install the package that brings that library, not the program again. `it needs GLIBC_2.38, which ...
  does not have`: the program was built for a newer system; get another build.
- `a script that ends in exec PROGRAM` (not in 0.1.0): the name is a wrapper, and PROGRAM is what it starts. Ask for that one too.
- `package` is `-` for what no system package has. The note says so, or what brought it: `npm package typescript 7.1.2`, `pipx package ...`,
  `uv tool ...`, `conda package ...`, `mise tool ...`. Update or remove it with that manager.
- `version` is the package's. When the exact version of the program matters, run it with `--version`.
- Libraries that a project uses (`pandas`, `react`) are not looked for: `missing` says nothing about them. Ask that project's tool.
- `lsinstalled --help` has the rest.

Before you change a machine, note the id that `--state` gives; when you finish, tell what `--since ID` prints.
