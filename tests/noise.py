#!/usr/bin/env python3
"""lsinstalled on files that are not as whoever wrote them left them: the databases of a made-up system, the programs and settings in it,
and its own caches and states, each damaged at random. It may say less or that it cannot tell, but it always answers: one of its own exit
codes, within the time, and not by a panic, which in the command ends everything.

    tests/noise.py [BINARY] [SECONDS] [SEED]

The same seed damages the same files in the same way, but for the caches and the state, which hold times and the directory of this run. What fails is kept, with the command to see it again.
"""
import gzip, hashlib, os, pathlib, random, re, shutil, subprocess as sp, sys, tempfile, time

HERE = pathlib.Path(__file__).resolve().parent
BIN = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "target/release/lsinstalled")
SECONDS = float(sys.argv[2]) if len(sys.argv) > 2 else 60
SEED = int(sys.argv[3]) if len(sys.argv) > 3 else 1
random.seed(SEED)

MD5, SHA = hashlib.md5(b"#!/bin/tool\n").hexdigest(), hashlib.sha256(b"#!/bin/tool\n").hexdigest()
MTREE = f"""#mtree
/set type=file uid=0 gid=0 mode=644
./usr time=1700000000.0 mode=755 type=dir
./usr/bin/tool time=1700000000.0 mode=755 size=12 md5digest={MD5} sha256digest={SHA}
./usr/bin/a\\040b time=1700000000.0 size=12 sha256digest={SHA}
./usr/bin/link time=1700000000.0 mode=777 type=link link=tool
"""
FILES = f"""<plist version="1.0">
<dict>
	<key>files</key>
	<array>
		<dict>
			<key>file</key>
			<string>/usr/bin/tool</string>
			<key>sha256</key>
			<string>{SHA}</string>
			<key>size</key>
			<integer>12</integer>
		</dict>
	</array>
	<key>links</key>
	<array>
		<dict>
			<key>file</key>
			<string>/usr/bin/link</string>
			<key>target</key>
			<string>/usr/bin/tool</string>
		</dict>
	</array>
</dict>
</plist>
"""
PLIST = f"""<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0">
<dict>
	<key>tool</key>
	<dict>
		<key>pkgver</key>
		<string>tool-1.0_1</string>
		<key>state</key>
		<string>installed</string>
		<key>metafile-sha256</key>
		<string>{hashlib.sha256(FILES.encode()).hexdigest()}</string>
	</dict>
</dict>
</plist>
"""
CLAUDE = '{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "tool \\"a b\\" \\u00e9"}]}]}, "mcpServers": {"x": {"command": "npx", "args": ["-y", "p"]}}, "permissions": {"allow": ["Bash(tool:*)"]}}'
CODEX = 'model = "x"\n[mcp_servers.x]\ncommand = "tool"\nargs = ["-y", """a\nb"""]\n[[hooks.Stop]]\ncommand = \'tool\'\n'
# Files by place; those under `var/lib/pacman`, `lib/apk` and so on are each a whole database.
SYSTEM = {
    "var/lib/dpkg/status": "Package: tool\nStatus: install ok installed\nArchitecture: amd64\nVersion: 1:1.2-3\nConffiles:\n /etc/conf " + MD5 + "\n /etc/old " + MD5 + " obsolete\nDescription: x\n more\n\n"
    "Package: libz\nStatus: install ok installed\nArchitecture: i386\nMulti-Arch: same\nVersion: 2\n\n",
    "var/lib/dpkg/info/tool.list": "/.\n/usr\n/usr/bin\n/usr/bin/tool\n/usr/bin/link\n/etc/conf\n",
    "var/lib/dpkg/info/tool.md5sums": f"{MD5}  usr/bin/tool\n",
    "var/lib/dpkg/info/libz:i386.list": "/.\n/usr/lib/libz.so.1\n",
    "var/lib/dpkg/diversions": "/usr/bin/link\n/usr/bin/link.real\ntool\n",
    "etc/dpkg/dpkg.cfg.d/x": "path-exclude=/usr/share/doc/*\npath-include=/usr/share/doc/[a-z]*/copyright\n",
    "var/lib/pacman/local/tool-1.0-1/files": f"%FILES%\nusr/\nusr/bin/\nusr/bin/tool\nusr/bin/link\n\n%BACKUP%\netc/conf\t{MD5}\n\n",
    "var/lib/pacman/local/tool-1.0-1/mtree": gzip.compress(MTREE.encode(), mtime=0),
    "etc/pacman.conf": "[options]\nNoExtract = usr/share/doc/* !usr/share/doc/tool*\nInclude = /etc/pacman.d/*.conf\n",
    "lib/apk/db/installed": "C:Q1x9im1yKh7JoW+uFlF3xBjU/WMXU=\nP:tool\nV:1.0-r0\nA:x86_64\nF:usr/bin\nM:0:0:755\nR:tool\na:0:0:755\nZ:Q1x9im1yKh7JoW+uFlF3xBjU/WMXU=\nR:link\n\n",
    "var/db/pkg/app-misc/tool-1.0-r2/CONTENTS": f"dir /usr/bin\nobj /usr/bin/tool {MD5} 1600000000\nsym /usr/bin/link -> tool 1600000000\n",
    "var/db/xbps/pkgdb-0.38.plist": PLIST,
    "var/db/xbps/.tool-files.plist": FILES,
    "var/lib/rpm/rpmdb.sqlite": (HERE / "data/rpmaudit.sqlite").read_bytes(),
    "nix/store/zyxwvsrqpnmlkjihgfdcba9876543210-profile/manifest.json": '{"version": 3, "elements": {"tool": {"storePaths": ["/nix/store/0123456789abcdfghijklmnpqrsvwxyz-tool-1.0"]}}}',
    "nix/store/0123456789abcdfghijklmnpqrsvwxyz-tool-1.0/bin/nixtool": "#!/bin/tool\n",
    "usr/share/applications/a.desktop": "[Desktop Entry]\nType=Application\nName=A Tool\nName[es]=Una \\s\\n\\\\ cosa\nExec=env A=b \"tool\" %U --x=\\\"y\\\"\nTryExec=tool\nKeywords=a;b;\n",
    "usr/bin/tool": "#!/bin/tool\n",
    "usr/bin/envs": "#!/usr/bin/env -S A=b tool -x\n",
    "usr/bin/wrap": '#!/bin/sh\nPATH=$PATH:/x\nexec "$HOME/bin/tool" -a "$@"\n',
    "usr/bin/program": pathlib.Path(BIN).read_bytes()[:20000],
}
# rpm's with the log of what is not in it yet: a system has one of the two.
LOGGED = {f"usr/lib/sysimage/rpm/{n}": (HERE / "data" / n).read_bytes() for n in ("rpmdb.sqlite", "rpmdb.sqlite-wal")}
# What is read of this machine's user, in a home of its own.
HOME = {
    ".claude.json": CLAUDE,
    ".claude/settings.json": CLAUDE,
    ".codex/config.toml": CODEX,
    ".gemini/settings.json": CLAUDE,
    ".gemini/policies/x.toml": '[[rule]]\ntoolName = "x"\ndecision = "allow"\n',
    ".cursor/mcp.json": CLAUDE,
    ".config/opencode/opencode.jsonc": '{ // c\n "mcp": {"x": {"type": "local", "command": ["tool", "a"]}}, /* d */ }',
    ".config/autostart/x.desktop": "[Desktop Entry]\nType=Application\nName=X\nExec=tool\nHidden=false\n",
    ".config/systemd/user/x.service": "[Service]\nExecStart=-/usr/bin/env \\\n tool %h\n[Install]\nWantedBy=default.target\n",
    ".ssh/authorized_keys": 'command="tool",no-pty ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGFh a@b\n',
    ".gitconfig": '[core]\n\tpager = tool\n[alias]\n\tx = !tool\n',
    "project/.claude/settings.json": CLAUDE,
    "project/.mcp.json": CLAUDE,
    "project/.vscode/tasks.json": '{"version": "2.0.0", "tasks": [{"label": "x", "command": "tool", "runOptions": {"runOn": "folderOpen"}}]}',
    "project/.codex/config.toml": CODEX,
}


def put(base, files):
    for p, t in files.items():
        f = base / p
        f.parent.mkdir(parents=True, exist_ok=True)
        f.write_bytes(t if isinstance(t, bytes) else t.encode())
        if "/bin/" in f"/{p}":
            f.chmod(0o755)


def damaged(b):
    b = bytearray(b)
    for _ in range(random.choice([1, 1, 2, 8])):
        at = random.randrange(len(b) + 1)
        end = min(len(b), at + random.choice([1, 2, 4, 30, 500]))
        how = random.randrange(8)
        if how == 0:
            b[at:end] = random.randbytes(end - at)
        elif how == 1:
            del b[at:]
        elif how == 2:
            del b[at:end]
        elif how == 3:
            b[at:at] = b[at:end] * random.choice([1, 3, 400])
        elif how == 4:
            b[at:end] = random.choice([b"\0", b"\xff"]) * (end - at)
        elif how == 5:
            b[at:at] = random.choice([b"\n", b"\n\n", b"\t", b"=", b":", b'"', b"\\", b"{", b"[" * 5000, b"%", b"<", b"/", "é".encode(), b"\xc3", b" "])
        else:
            # A number that does not fit.
            of = [m.span() for m in re.finditer(rb"\d+", b[:100_000])]
            if of:
                s, e = random.choice(of)
                b[s:e] = random.choice([b"", b"-1", b"4294967296", b"18446744073709551615", b"9" * 40, b"0"])
    return bytes(b)


def main():
    tmp = pathlib.Path(tempfile.mkdtemp(prefix="noise-"))
    root, other, home, cache = (tmp / d for d in ("root", "other", "home", "cache"))
    (root / "usr/bin").mkdir(parents=True)
    put(root, SYSTEM), put(other, LOGGED), put(home, HOME)
    (root / "usr/bin/link").symlink_to("tool")
    (root / "nix/var/nix/profiles").mkdir(parents=True)
    (root / "nix/var/nix/profiles/default").symlink_to("/nix/store/zyxwvsrqpnmlkjihgfdcba9876543210-profile")
    env = {"PATH": f"{home}/bin:/usr/bin", "HOME": str(home), "XDG_CACHE_HOME": str(cache), "LC_ALL": "C"}
    run = lambda *a: sp.run([BIN, *a], env=env, cwd=home, capture_output=True, stdin=sp.DEVNULL, timeout=20)
    # Nothing is damaged yet: every database has to be read, or the rest tests nothing.
    seen = run("--root", str(root), "--audit", "--all").stdout.decode()
    of = re.search(r"files of (\d+) packages", seen)
    assert of and int(of[1]) >= 18 and "whole" not in seen, f"noise: not every database was read:\n{seen}"
    state = run("--state").stdout.decode().split("\n")[-2].split("\t")[4]
    run("--all")
    own = [p for p in cache.rglob("*") if p.is_file() and not p.name.endswith(".lock")]
    assert len(own) >= 3, f"noise: no caches: {own}"
    whole = [["--root", str(root), *a] for a in (["tool", "link", "program", "envs", "wrap", "a tool", "nosuch"], ["--audit", "--all"], ["--all"])]
    mine = [["--agents", "--all"], ["--agents", "--all", str(home / "project")], ["--state"]]
    kept = [["--since", state, "--all"], ["sh", "tool", "nosuch"], ["--search", "--all", "a"]]
    logged = [["--root", str(other), *a] for a in (["bash", "nosuch"], ["--audit", "--all"])]
    groups = [(root, [root / p for p in SYSTEM], whole), (other, [other / p for p in LOGGED], logged), (home, [home / p for p in HOME], mine), (cache, own, kept)]
    calls = bad = 0
    began = time.time()
    while time.time() - began < SECONDS and bad < 5:
        _, files, commands = groups[random.choices(range(4), [6, 1, 2, 2])[0]]
        f = random.choice(files)
        was = f.read_bytes()
        now = damaged(was)
        for c in commands:
            # Each time: an answer may have made it again.
            f.write_bytes(now)
            calls += 1
            try:
                r = run(*c)
                why = f"exit {r.returncode}" if r.returncode not in (0, 1, 2) or b"panicked" in r.stderr else ""
                said = r.stderr.decode(errors="replace")[-300:]
            except sp.TimeoutExpired:
                why, said = "no answer in 20 seconds", ""
            if why:
                bad += 1
                keep = pathlib.Path(tempfile.gettempdir()) / f"noise-{SEED}-{bad}"
                keep.write_bytes(now)
                print(f"FAIL {why}: lsinstalled {' '.join(c)}\n  with {f.relative_to(tmp)} as in {keep}: {said}")
        f.write_bytes(was)
    if not bad:
        shutil.rmtree(tmp)
    print(f"noise: {calls} answers about damaged files, seed {SEED}: " + (f"{bad} wrong, the rest of the system in {tmp}" if bad else "none ended early"))
    sys.exit(bad > 0)


main()
