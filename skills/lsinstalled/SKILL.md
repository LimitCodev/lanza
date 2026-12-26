---
name: lsinstalled
description: Tells what is installed on this Linux machine, in one call. Use before installing anything, when a command is not found or runs the wrong version, to ask for a program's path, package or version, to learn what was installed or removed since an earlier moment, and to find files that are not as their package installed them.
license: MIT
compatibility: Linux, with the lsinstalled command on PATH
---

# lsinstalled

It only reads files, needs no root, and answers in milliseconds. One line per name, fields separated by tabs.

| To learn | Run |
|---|---|
| whether programs, apps or packages are there | `lsinstalled NAME...` (all the names in one call) |
| what matches a word | `lsinstalled --search WORD` |
| what changed since some moment | `lsinstalled --state` before, then `lsinstalled --since ID` |
| what is not as it was installed, and programs of no package | `lsinstalled --audit` |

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
- `version` is the package's. When the exact version of the program matters, run it with `--version`.
- An answer is complete: nothing has to be checked again with `which` or the package manager.
- `lsinstalled --help` has the rest.

Before you change a machine, note the id that `--state` gives; when you finish, tell what `--since ID` prints.
