# Taking part

The most useful thing you can send is **an answer that is wrong on your machine**. `lsinstalled` is read by programs that believe it, so a
wrong line comes before any new option.

## An answer that is wrong

[Open an issue](https://github.com/LimitCodev/lsinstalled/issues/new?template=wrong-answer.yml) with what you asked, what it said and what is
true, as the package manager or `ls -l` tells it. If you can show it in a container image, it is half fixed:

```sh
podman run --rm -v "$(command -v lsinstalled):/l:ro" docker.io/library/debian:13 /l git
```

Paths and names can say more about you than you want: change them, and say that you did. A way to make it run a program, open the network or
hide a line is for [SECURITY.md](SECURITY.md), not for an issue.

## A change

1. For anything larger than a fix, open an issue first. [docs/roadmap.md](docs/roadmap.md) has what is open and what was decided against, with the
   reasons.
2. Read [AGENTS.md](AGENTS.md): it is short, and the same for people and for agents. In a few words: right first and fast second, no new
   dependency for what a few lines do, and no "faster" without numbers.
3. Write the test, and see it fail once without your change.
4. `scripts/check.sh` has to end with `all checks passed`. It takes some minutes. What your system lacks (Xvfb, shellcheck) runs in a container with
   podman, and a step that says `skipped` has not passed; CI runs all of them.

| to change | look at | and test with |
|---|---|---|
| what is said of a name | `src/lookup.rs` | `tests/cli.sh` |
| how a package manager is read | `src/pkg/` | `tests/distro.sh`, in that distribution's image |
| `--audit` | `src/audit/` | `tests/audit.sh` |
| the page | `site/page.html`, then `node site/build.mjs` | `node --test site/test/*.test.mjs` |

A package manager that is not read yet is welcome when it keeps its database in files: it is read, and never run.

You keep the copyright of what you write, and it is published under the [MIT license](LICENSE). Commits are in the name of the person who sends
them, who answers for every line, whatever tools helped to write it.
