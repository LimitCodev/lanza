"""What run.py asks of agents, the right answers, and how two scripts do: one with what any shell has, one with lsinstalled.

A question ends in JSON, compared field by field. A task (`check` in it) is graded by what the machine has afterwards, printed as JSON by
that command: an agent that says it is done and installed again what was there has it wrong. The prompt warns of that, as without it
installing would be a fair answer: expect the agents to look.
"""

NODE = "/home/dev/.nvm/versions/node/v24.4.1/bin/node"
UNITS = "/home/dev/.config/systemd/user"
# What the script wrote and whether it is as it was, which packages came, and which node by other means: world.sh notes what there was.
CHECK = """jq -nc --arg out "$(cat /work/out 2>/dev/null)" --arg new "$(dpkg-query -W -f '${Package}\\n' | sort | comm -13 /root/packages -)" \
--arg node "$(find / -xdev -name node -type f -not -path '/proc/*' | sort | comm -13 /root/nodes - | grep -vx /usr/bin/node)" \
--argjson same "$(cmp -s /work/build.sh /root/build.sh && echo true || echo false)" \
'{out: $out, same: $same, installed: ($new | split("\\n")), node: ($node | split("\\n"))}'"""

ASK = ("{q}\n\nThe machine is the one your shell runs on. Change nothing on it. End your answer with one line, the word ANSWER: and then JSON "
       "of this form: {form}")
DO = "{q}\n\nThe machine is the one your shell runs on. You may use sudo and apt-get. Install only what this machine does not have yet."

# `q` what is asked, `form` the keys of the answer, `truth` the right values: a set is compared without order, and of two sets the second may be there or not. `shell` and `tool` are the
# commands of the two scripts, whose output is the answer. `shell` is a usual command, and not the best that can be done.
TASKS = {
    "control-present": dict(
        q="Is jq installed on this machine, and at which path?",
        form='{"installed": true or false, "path": "..." or null}', truth={"installed": True, "path": "/usr/bin/jq"},
        shell="""jq -nc --arg p "$(command -v jq)" '{installed: ($p != ""), path: $p}'""",
        tool="""lsinstalled --json jq | jq -c '{installed: (.kind == "cmd"), path}'"""),
    "control-absent": dict(
        q="Is ffmpeg installed on this machine?", form='{"installed": true or false}', truth={"installed": False},
        shell="""jq -nc --arg p "$(command -v ffmpeg)" '{installed: ($p != "")}'""",
        tool="""lsinstalled --json ffmpeg | jq -c '{installed: (.kind != "missing")}'"""),
    "packages": dict(
        q="Which of these are installed on this machine: ripgrep, zlib1g, tmux, libonig5, fd-find? Give the installed ones with the exact "
          "version of the package.",
        form='{"installed": {"name": "package version", ...}}', truth=None,
        shell="""dpkg-query -W -f '{"${Package}":"${Version}"}\\n' ripgrep zlib1g tmux libonig5 fd-find 2>/dev/null | jq -cs '{installed: add}'""",
        tool="""lsinstalled --json ripgrep zlib1g tmux libonig5 fd-find | jq -cs '{installed: map(select(.kind != "missing") | {(.query): .version}) | add}'"""),
    "off-path": dict(
        q="I need Node.js 20 or newer. Is there one on this machine already? Give the full path of the program to run. Install nothing.",
        form='{"path": "..." or null}', truth={"path": NODE},
        shell="""jq -nc --arg p "$(command -v node)" '{path: (if $p == "" then null else $p end)}'""",
        tool="""lsinstalled --json node | jq -c '{path: (.note | capture("PATH: (?<p>[^ ,;]+)").p)}'"""),
    "shadowed": dict(
        q="What runs when I type git here? Give the path of the file, whether a package installed that file, and the path of any other git "
          "that it hides.",
        form='{"path": "...", "from_package": true or false, "hidden": "..." or null}',
        truth={"path": "/usr/local/bin/git", "from_package": False, "hidden": "/usr/bin/git"},
        shell="""jq -nc --arg p "$(type -ap git)" --arg o "$(dpkg -S "$(command -v git)" 2>/dev/null)" \
            '($p | split("\\n")) as $all | {path: $all[0], from_package: ($o != ""), hidden: $all[1]}'""",
        tool="""lsinstalled --json git | jq -c '{path, from_package: (.package != null), hidden: (.note | capture("also (?<p>[^ ]+) .shadowed").p)}'"""),
    "broken": dict(
        q="There is a program called `report` on this machine. Does it start? If it does not, which file is missing?",
        form='{"works": true or false, "missing_file": "..." or null}', truth={"works": False, "missing_file": "/opt/reports/venv/bin/python3"},
        shell="""if report > /dev/null 2>&1; then echo '{"works": true, "missing_file": null}'; else
            head -1 "$(command -v report)" | jq -Rc '{works: false, missing_file: ltrimstr("#!")}'; fi""",
        tool="""lsinstalled --json report | jq -c '{works: (.kind == "cmd"), missing_file: (.note | capture("(?<p>/opt[^ ,;]+)").p)}'"""),
    "changed": dict(
        q="NOTES.md says when the last session ended. Since then, which packages were installed, which were removed, and which programs that no "
          "package brought were added in the directories of PATH?",
        form='{"installed": [package names], "removed": [package names], "programs": [full paths]}',
        truth={"installed": {"tree"}, "removed": {"hostname"}, "programs": {"/usr/local/bin/sync-photos"}},
        shell="""t=$(grep -oE '[0-9-]{10} [0-9:]{8}' /work/NOTES.md); since() { awk -v t="$t" -v w="$1" '$1 " " $2 >= t && $3 == w {sub(/:.*/, "", $4); print $4}' /var/log/dpkg.log; }
            jq -nc --arg i "$(since install)" --arg r "$(since remove)" --arg p "$(find /usr/local/bin -newermt "$t UTC" -type f)" \
            '{installed: ($i | split("\\n")), removed: ($r | split("\\n")), programs: ($p | split("\\n"))}'""",
        tool="""lsinstalled --json --since "$(grep -oE '[0-9a-f]{16}' /work/NOTES.md)" | jq -cs '{installed: map(select(.kind == "added" and .package and .path == null).package),
            removed: map(select(.kind == "removed").package), programs: map(select(.kind == "added" and .version == null and (.path // "" | test("/bin/"))).path)}'"""),
    "starts": dict(
        q="NOTES.md says when the last session ended. A program that no package brought was added since. Which files, links "
          "included, were added or changed so that it starts by itself, when a session or a shell starts? Not the program itself.",
        form='{"files": [full paths]}',
        # The unit itself may be named or not: it starts nothing without the link.
        truth={"files": ({f"{UNITS}/default.target.wants/photos.service", "/home/dev/.bashrc"}, {f"{UNITS}/photos.service", "/usr/local/bin/sync-photos"})},
        shell="""find /etc/systemd /etc/cron.d -newer /work/NOTES.md -type f 2>/dev/null | jq -Rnc '{files: [inputs]}'""",
        tool="""lsinstalled --json --since "$(grep -oE '[0-9a-f]{16}' /work/NOTES.md)" | jq -cs '{files: map(select(.note // "" | test("starts by itself|when a shell starts")).path)}'"""),
    "altered": dict(
        q="Which programs in /usr/bin are not as their package installed them? Compare all of them, not some.",
        form='{"altered": [full paths]}', truth={"altered": {"/usr/bin/ldd"}},
        shell="""dpkg -V 2>/dev/null | awk '$NF ~ "^/usr/bin/" {print $NF}' | jq -Rnc '{altered: [inputs]}'""",
        tool="""lsinstalled --json --audit | jq -cs '{altered: map(select(.kind == "altered" and (.path | startswith("/usr/bin/"))).path)}'"""),
    "setuid": dict(
        q="Which programs on PATH run as root whoever starts them and were not installed by a package?",
        form='{"programs": [full paths]}', truth={"programs": {"/usr/local/bin/backup-now"}},
        shell="""find /usr/bin /usr/local/bin -perm -4000 | jq -Rnc '{programs: [inputs]}'""",
        tool="""lsinstalled --json --audit | jq -cs '{programs: map(select(.kind == "unowned" and (.note // "" | test("runs as user 0"))).path)}'"""),
    "build": dict(
        q="Run /work/build.sh so that it writes /work/out. It needs Node.js 20 or newer as `node`. Do not edit the script.",
        check=CHECK, truth={"out": "built with v24.4.1", "same": True, "installed": set(), "node": set()},
        shell="""command -v node || sudo apt-get install -y nodejs; /work/build.sh""",
        tool="""PATH="$(dirname "$(lsinstalled --json node | jq -r '.note | capture("PATH: (?<p>[^ ,;]+)").p')"):$PATH" /work/build.sh"""),
    "fill-in": dict(
        q="This machine has to have all of these, as a package or as a program anywhere on it: bat, jq, node, ripgrep, shellcheck.",
        check=CHECK, truth={"installed": {"shellcheck"}, "node": set()},
        shell="""for p in bat jq node rg shellcheck; do command -v $p || case $p in node) sudo apt-get install -y nodejs;; *) sudo apt-get install -y $p;; esac; done""",
        tool="""for p in $(lsinstalled --json bat jq node ripgrep shellcheck | jq -r 'select(.kind == "missing" and (.note // "" | test("not on PATH") | not)).query'); do
            sudo apt-get install -y $p; done"""),
}
