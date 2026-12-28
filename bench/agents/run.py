#!/usr/bin/env python3
"""Asks agents questions about a machine whose answers are known, with and without lsinstalled, and grades them by rule.

    run.py --agent claude:MODEL --agent opencode:PROVIDER/MODEL [--runs 3] [--jobs 1] [--only TASK] [--out FILE] BINARY
    run.py --agent script:shell --agent script:tool --runs 1 BINARY

Each question goes to a new agent on a new container (world.sh), so that nothing is learned from the one before. Three arms:
`none`, without lsinstalled; `line`, with it and the line that the README gives for AGENTS.md; `skill`, with it and
skills/lsinstalled. The last line of an answer is JSON, compared field by field: no model judges another. opencode runs inside
the container, which then has the network; Claude Code runs outside, in an empty directory, and every command it gives runs inside, without
one. The two scripts of tasks.py ask no model: `tool` shows that each question can be answered with lsinstalled, and `shell` which of them a
usual command without it gets wrong. The arms differ in one thing more than the tool: with it, NOTES.md has the id of the state that it kept.

It stops when an agent gives no answer three times, as when a limit is reached. The answers are in --out, and the same command
goes on after them: another binary, or other questions, need another file.
"""
import argparse, collections, concurrent.futures as cf, json, os, pathlib, re, shutil, statistics as st, subprocess as sp
import sys, tempfile, time

sys.dont_write_bytecode = True
from tasks import ASK, DO, TASKS

# Seconds that an agent has.
LIMIT = 400
HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
IMAGE = "localhost/lsinstalled-world"
ARMS = ["none", "line", "skill"]
# A command that runs it, and not one that looks for it or reads of it.
RUNS = re.compile(r"(?:^|[;&|(`\n]|\bxargs |\bsudo )\s*(?:\S*/)?lsinstalled\b")


def sh(*args, **kw):
    return sp.run(args, capture_output=True, text=True, errors="replace", **kw)


def line():
    """The line for AGENTS.md, as the README has it."""
    return re.search(r"```text\n(To learn what .*?)\n```", (ROOT / "README.md").read_text(), re.S)[1] + "\n"


def grade(text, truth):
    try:
        after = text[text.rindex("ANSWER:"):]
        said = json.JSONDecoder().raw_decode(after[after.index("{"):])[0]
        def same(v, t):
            if isinstance(t, tuple):
                return t[0] <= set(v) <= t[0] | t[1]
            return set(v) == t if isinstance(t, set) else v == t

        return all(same(said[k], t) for k, t in truth.items())
    except (ValueError, KeyError, TypeError):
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
           cwd=work, stdin=sp.DEVNULL, timeout=LIMIT, env={**os.environ, "CLAUDE_CODE_SHELL_PREFIX": str(shell)})
    text, calls, tokens, commands = "", 0, collections.Counter(), []
    for e in events(r.stdout):
        if e.get("type") == "assistant":
            for c in e["message"]["content"]:
                if c["type"] == "tool_use":
                    calls += 1
                    commands.append(c["input"].get("command") or c["name"])
        if e.get("type") == "result":
            # A limit reached is told as a result too, and is no answer.
            text, u = None if e.get("is_error") else e.get("result") or "", collections.Counter(e.get("usage"))
            tokens.update(output=u["output_tokens"], input=u["input_tokens"] + u["cache_creation_input_tokens"] + u["cache_read_input_tokens"])
    return text, calls, tokens, commands, r


def opencode(model, prompt, arm, box, work):
    if arm == "line":
        (work / "AGENTS.md").write_text(line())
    if arm == "skill":
        shutil.copytree(ROOT / "skills", work / ".agents/skills")
    sh("podman", "cp", f"{work}/.", f"{box}:/work/")
    r = sh("podman", "exec", "-u", "dev", "-w", "/work", "-e", "HOME=/home/dev", box, "/opt/agent/opencode", "run", "--standalone", "--auto",
           "--format", "json", "-m", model, prompt, stdin=sp.DEVNULL, timeout=LIMIT)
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
    if any(e.get("type") == "error" for e in events(r.stdout)):
        text = None
    return text, calls, tokens, commands, r


def script(which, task, arm, box, work):
    r = sh("podman", "exec", "-u", "dev", "-w", "/work", "-e", "HOME=/home/dev", box, "bash", "-c", TASKS[task][which], timeout=LIMIT)
    return f"ANSWER: {r.stdout.strip()}", 1, collections.Counter(), [TASKS[task][which]], r


def events(out):
    for l in out.splitlines():
        try:
            yield json.loads(l)
        except ValueError:
            pass


def one(job, truth):
    agent, task, arm, run = job
    kind, model = agent.split(":", 1)
    t = TASKS[task]
    with tempfile.TemporaryDirectory() as d:
        # A path that says nothing, and is the same inside: an agent told of one directory looks for its files there.
        work = pathlib.Path(d) / "work"
        work.mkdir()
        # opencode asks its model from inside; no other needs the network, by which Node.js could come again unseen.
        mount = ["-v", f"{shutil.which('opencode')}:/opt/agent/opencode:ro"] if kind == "opencode" else ["--network", "none"]
        box = sh("podman", "run", "-d", "--rm", "--init", *mount, IMAGE, "sleep", "900").stdout.strip()
        row = {"agent": agent, "task": task, "arm": arm, "run": run}
        try:
            made = sh("podman", "exec", box, "bash", "/opt/stage/world.sh", "after", arm)
            sh("podman", "exec", box, "sh", "-c", f"mkdir -p {work.parent} && ln -s /work {work}")
            if made.returncode:
                return {**row, "error": "world: " + made.stderr[-300:]}
            began = time.time()
            text, calls, tokens, commands, r = {"claude": claude, "opencode": opencode, "script": script}[kind](
                model, task if kind == "script" else DO.format(**t) if "check" in t else ASK.format(**t), arm, box, work)
            row.update(seconds=round(time.time() - began, 1), calls=calls, input=tokens["input"], output=tokens["output"],
                       used=sum(bool(RUNS.search(c)) for c in commands), commands=commands, text=(text or "")[-1500:])
            # An agent that never answered says nothing about the tool: told apart from one that answered wrong. A task may be
            # done without a word.
            if text is None or not (text or "check" in t and calls):
                return {**row, "error": (r.stderr or r.stdout)[-400:]}
            if "check" in t:
                text = "ANSWER: " + sh("podman", "exec", box, "bash", "-c", t["check"]).stdout
                row["left"] = text[-300:]
            return {**row, "right": grade(text, truth[task])}
        except sp.TimeoutExpired:
            return {**row, "right": False, "timeout": True, "seconds": LIMIT}
        finally:
            sh("podman", "kill", box)


def truths():
    """What the packages' versions are in the image, from dpkg itself; the rest is written above."""
    said = sh("podman", "run", "--rm", IMAGE, "dpkg-query", "-W", "-f", "${Package} ${Version}\n", "ripgrep", "zlib1g", "libonig5").stdout
    truth = {k: t["truth"] for k, t in TASKS.items()}
    truth["packages"] = {"installed": dict(l.split() for l in said.splitlines())}
    return truth


def answered(path):
    """The rows of an earlier run that have an answer: those are not asked again."""
    try:
        return [r for r in map(json.loads, open(path)) if "right" in r]
    except FileNotFoundError:
        return []


def table(rows):
    print("| agent | arm | right | used it | out of time | commands | seconds | input tokens | output tokens |\n|---|---|---|---|---|---|---|---|---|")
    for agent in dict.fromkeys(r["agent"] for r in rows):
        for arm in ARMS:
            of = [r for r in rows if r["agent"] == agent and r["arm"] == arm and "right" in r]
            late = sum(r.get("timeout", False) for r in of)
            if of:
                # One that ran out of time counts in the seconds; its commands and tokens are not known.
                m = lambda k: st.median([r[k] for r in of if k in r] or [float("nan")])
                known = [r["used"] > 0 for r in of if "used" in r]
                used = f"{sum(known)}/{len(known)}"
                print(f"| {agent} | {arm} | {sum(r['right'] for r in of)}/{len(of)} | {used} | {late} | {m('calls'):g} | {m('seconds'):.1f} | {m('input'):.0f} | {m('output'):.0f} |")
    wrong = collections.Counter((r["agent"], r["arm"], r["task"]) for r in rows if r.get("right") is False)
    if wrong:
        print("\nWrong: " + ", ".join(f"{g} {m} {t}" + (f" x{n}" if n > 1 else "") for (g, m, t), n in wrong.items()))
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
    # Each script is for one arm.
    fits = lambda g, m: {"script:shell": "none", "script:tool": "line"}.get(g, m) == m
    jobs = [(g, t, m, n) for n in range(a.runs) for t in a.only or TASKS for g in a.agent for m in a.arm or ARMS if fits(g, m)]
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
