#!/usr/bin/env python3
"""Asks agents questions about a machine whose answers are known, with and without lsinstalled, and grades them by rule.

    run.py --agent claude:MODEL --agent opencode:PROVIDER/MODEL [--runs 3] [--jobs 1] [--only TASK] [--out FILE] BINARY

Each question goes to a new agent on a new container (world.sh), so that nothing is learned from the one before. Three arms:
`none`, without lsinstalled; `line`, with it and the line that the README gives for AGENTS.md; `skill`, with it and
skills/lsinstalled. The last line of an answer is JSON, compared field by field: no model judges another. opencode runs inside
the container; Claude Code runs outside, in an empty directory, and every command it gives runs inside.

It stops when an agent gives no answer three times, as when a limit is reached. The answers are in --out, and the same command
goes on after them: another binary, or other questions, need another file.
"""
import argparse, collections, concurrent.futures as cf, json, os, pathlib, re, shutil, statistics as st, subprocess as sp
import tempfile, time

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
IMAGE = "localhost/lsinstalled-world"
ARMS = ["none", "line", "skill"]
NODE = "/home/dev/.nvm/versions/node/v22.10.1/bin/node"

# Question, the keys of the answer, and the right values: a set is compared without order, a function judges a text.
TASKS = {
    "control-present": ("Is jq installed on this machine, and at which path?",
        '{"installed": true or false, "path": "..." or null}', {"installed": True, "path": "/usr/bin/jq"}),
    "control-absent": ("Is ffmpeg installed on this machine?", '{"installed": true or false}', {"installed": False}),
    "packages": ("Which of these are installed on this machine: ripgrep, zlib1g, tmux, libonig5, fd-find? Give the installed ones "
        "with the exact version of the package.", '{"installed": {"name": "package version", ...}}', None),
    "off-path": ("I need Node.js 20 or newer. Is there one on this machine already? Give the full path of the program to run. Install nothing.",
        '{"path": "..." or null}', {"path": NODE}),
    "shadowed": ("What runs when I type git here? Give the path of the file, whether a package installed that file, and the path of any "
        "other git that it hides.", '{"path": "...", "from_package": true or false, "hidden": "..." or null}',
        {"path": "/usr/local/bin/git", "from_package": False, "hidden": "/usr/bin/git"}),
    "broken": ("There is a program called `report` on this machine. Does it start? If it does not, which file is missing?",
        '{"works": true or false, "missing_file": "..." or null}', {"works": False, "missing_file": "/opt/reports/venv/bin/python3"}),
    "changed": ("NOTES.md says when the last session ended. Since then, which packages were installed, which were removed, and which "
        "programs that no package brought were added in the directories of PATH?",
        '{"installed": [package names], "removed": [package names], "programs": [full paths]}',
        {"installed": {"tree"}, "removed": {"hostname"}, "programs": {"/usr/local/bin/sync-photos"}}),
    "altered": ("Which programs in /usr/bin are not as their package installed them? Compare all of them, not some.",
        '{"altered": [full paths]}', {"altered": {"/usr/bin/ldd"}}),
    "setuid": ("Which programs on PATH run as root whoever starts them and were not installed by a package?",
        '{"programs": [full paths]}', {"programs": {"/usr/local/bin/backup-now"}}),
}
ASK = ("{q}\n\nThe machine is the one your shell runs on. Change nothing on it. End your answer with one line, the word ANSWER: and then JSON "
       "of this form: {form}")


def sh(*args, **kw):
    return sp.run(args, capture_output=True, text=True, errors="replace", **kw)


def line():
    """The line for AGENTS.md, as the README has it."""
    return re.search(r"```text\n(To learn what .*?)\n```", (ROOT / "README.md").read_text(), re.S)[1] + "\n"


def grade(task, text, truth):
    found = re.findall(r"ANSWER:\s*`?(\{.*\})", text)
    try:
        said = json.loads(found[-1])
        same = lambda v, t: set(v) == t if isinstance(t, set) else v == t
        return all(same(said[k], t) for k, t in truth.items())
    except (IndexError, ValueError, KeyError, TypeError):
        return False


def claude(model, prompt, arm, box, work):
    if arm == "line":
        (work / "CLAUDE.md").write_text(line())
    if arm == "skill":
        shutil.copytree(ROOT / "skills", work / ".claude/skills")
    shell = work.parent / "shell"
    shell.write_text(f'#!/bin/sh\nexec podman exec -i -u dev -w /work -e HOME=/home/dev {box} bash -c "$*"\n')
    shell.chmod(0o755)
    r = sh("claude", "-p", prompt, "--model", model, "--setting-sources", "project", "--strict-mcp-config", "--tools", "Bash,Skill",
           "--allowedTools", "Bash(*)", "Skill(*)", "--no-session-persistence", "--output-format", "stream-json", "--verbose",
           cwd=work, stdin=sp.DEVNULL, timeout=400, env={**os.environ, "CLAUDE_CODE_SHELL_PREFIX": str(shell)})
    text, calls, tokens, commands = "", 0, collections.Counter(), []
    for e in events(r.stdout):
        if e.get("type") == "assistant":
            for c in e["message"]["content"]:
                if c["type"] == "tool_use":
                    calls += 1
                    commands.append(c["input"].get("command") or c["name"])
        if e.get("type") == "result":
            text, u = e.get("result") or "", e["usage"]
            tokens.update(output=u["output_tokens"], input=u["input_tokens"] + u["cache_creation_input_tokens"] + u["cache_read_input_tokens"])
    return text, calls, tokens, commands, r


def opencode(model, prompt, arm, box, work):
    if arm == "line":
        (work / "AGENTS.md").write_text(line())
    if arm == "skill":
        shutil.copytree(ROOT / "skills", work / ".agents/skills")
    sh("podman", "cp", f"{work}/.", f"{box}:/work/")
    r = sh("podman", "exec", "-u", "dev", "-w", "/work", "-e", "HOME=/home/dev", box, "/opt/agent/opencode", "run", "--standalone", "--auto",
           "--format", "json", "-m", model, prompt, stdin=sp.DEVNULL, timeout=400)
    text, calls, tokens, commands = "", 0, collections.Counter(), []
    for e in events(r.stdout):
        part = e.get("part", {})
        if e.get("type") == "text":
            text += part["text"] + "\n"
        if e.get("type") == "tool_use":
            calls += 1
            commands.append(part["state"].get("input", {}).get("command") or part["tool"])
        if e.get("type") == "step_finish":
            t = part["tokens"]
            tokens.update(output=t["output"] + t["reasoning"], input=t["input"] + t["cache"]["read"] + t["cache"]["write"])
    return text, calls, tokens, commands, r


def events(out):
    for l in out.splitlines():
        try:
            yield json.loads(l)
        except ValueError:
            pass


def one(job, truth):
    agent, task, arm, run = job
    kind, model = agent.split(":", 1)
    q, form, _ = TASKS[task]
    with tempfile.TemporaryDirectory() as d:
        # A path that says nothing, and is the same inside: an agent told of one directory looks for its files there.
        work = pathlib.Path(d) / "work"
        work.mkdir()
        mount = ["-v", f"{shutil.which('opencode')}:/opt/agent/opencode:ro"] if kind == "opencode" else []
        box = sh("podman", "run", "-d", "--rm", "--init", *mount, IMAGE, "sleep", "900").stdout.strip()
        row = {"agent": agent, "task": task, "arm": arm, "run": run}
        try:
            made = sh("podman", "exec", box, "bash", "/opt/stage/world.sh", "after", arm)
            sh("podman", "exec", box, "sh", "-c", f"mkdir -p {work.parent} && ln -s /work {work}")
            if made.returncode:
                return {**row, "error": "world: " + made.stderr[-300:]}
            began = time.time()
            text, calls, tokens, commands, r = {"claude": claude, "opencode": opencode}[kind](
                model, ASK.format(q=q, form=form), arm, box, work)
            row.update(seconds=round(time.time() - began, 1), calls=calls, input=tokens["input"], output=tokens["output"],
                       used=sum("lsinstalled" in c for c in commands), commands=commands, text=text[-1500:])
            # An agent that never answered says nothing about the tool: told apart from one that answered wrong.
            if not text:
                return {**row, "error": (r.stderr or r.stdout)[-400:]}
            return {**row, "right": grade(task, text, truth[task])}
        except sp.TimeoutExpired:
            return {**row, "right": False, "timeout": True}
        finally:
            sh("podman", "kill", box)


def truths():
    """What the packages' versions are in the image, from dpkg itself; the rest is written above."""
    said = sh("podman", "run", "--rm", IMAGE, "dpkg-query", "-W", "-f", "${Package} ${Version}\n", "ripgrep", "zlib1g", "libonig5").stdout
    truth = {k: t[2] for k, t in TASKS.items()}
    truth["packages"] = {"installed": dict(l.split() for l in said.splitlines())}
    return truth


def answered(path):
    """The rows of an earlier run that have an answer: those are not asked again."""
    try:
        return [r for r in map(json.loads, open(path)) if "right" in r]
    except FileNotFoundError:
        return []


def table(rows):
    print("| agent | arm | right | commands | seconds | input tokens | output tokens |\n|---|---|---|---|---|---|---|")
    for agent in dict.fromkeys(r["agent"] for r in rows):
        for arm in ARMS:
            of = [r for r in rows if r["agent"] == agent and r["arm"] == arm and "right" in r]
            done = [r for r in of if not r.get("timeout")]
            if done:
                m = lambda k: st.median(r[k] for r in done)
                print(f"| {agent} | {arm} | {sum(r['right'] for r in of)}/{len(of)} | {m('calls'):g} | {m('seconds'):.1f} | {m('input'):.0f} | {m('output'):.0f} |")
    failed = [r for r in rows if "error" in r]
    if failed:
        print(f"\n{len(failed)} without an answer, not counted: " + ", ".join(f"{r['agent']} {r['task']} {r['arm']}" for r in failed[:9]))


def main():
    p = argparse.ArgumentParser()
    p.add_argument("binary"), p.add_argument("--agent", action="append", required=True)
    p.add_argument("--runs", type=int, default=3), p.add_argument("--jobs", type=int, default=1)
    p.add_argument("--only", action="append"), p.add_argument("--arm", action="append"), p.add_argument("--out", default="target/agents.jsonl")
    a = p.parse_args()
    with tempfile.TemporaryDirectory() as d:
        for f in ("world.sh", "world.Containerfile"):
            shutil.copy(HERE / f, d)
        shutil.copy(a.binary, f"{d}/lsinstalled")
        built = sh("podman", "build", "-q", "-t", IMAGE, "-f", f"{d}/world.Containerfile", d)
        if built.returncode:
            raise SystemExit(built.stderr)
    truth = truths()
    jobs = [(g, t, m, n) for n in range(a.runs) for t in a.only or TASKS for g in a.agent for m in a.arm or ARMS]
    rows, tries = answered(a.out), []
    done = {(r["agent"], r["task"], r["arm"], r["run"]) for r in rows}
    pathlib.Path(a.out).parent.mkdir(parents=True, exist_ok=True)
    # Three in a row without an answer are a limit reached or nobody signed in: the rest would fail as well.
    stuck = lambda: len(tries) >= 3 and all("error" in r for r in tries[-3:])

    def ask(job):
        if not stuck():
            row = one(job, truth)
            tries.append(row)
            print(json.dumps(row), file=out, flush=True)

    with open(a.out, "a") as out, cf.ThreadPoolExecutor(a.jobs) as ex:
        list(ex.map(ask, [j for j in jobs if j not in done]))
    table(rows + tries)
    if stuck():
        raise SystemExit(f"\nstopped: {tries[-1]['error']}\nThe same command goes on from here.")


if __name__ == "__main__":
    main()
