#!/bin/bash
# lsinstalled against the kernel, about programs marked to start with capabilities: in containers that allow different ones, each mark
# is put on a program, root and another user start it, and the answer must be `noexec` when the kernel refuses, and only then.
# Usage: tests/powers.sh ENGINE [BINARY]
set -euo pipefail
cd "$(dirname "$0")/.."
engine=$1 bin=$(realpath "${2:-target/release/lsinstalled}")
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cat > "$tmp/ask.py" <<'A'
import itertools, os, shutil, struct, subprocess, sys

PROGRAM = "/usr/local/bin/marked"
NET_ADMIN, NET_RAW, SYS_ADMIN = 1 << 12, 1 << 13, 1 << 21
shutil.copy("/b/lsinstalled", PROGRAM)
asked = refused = wrong = 0
for form, start, given, inherited in itertools.product(
    (1, 2), (0, 1), (0, NET_ADMIN, NET_RAW, NET_ADMIN | NET_RAW, SYS_ADMIN), (0, NET_ADMIN)
):
    words = (form << 24 | start, given, inherited, 0, 0)
    try:
        os.setxattr(PROGRAM, "security.capability", struct.pack(f"<{1 + 2 * form}I", *words[: 1 + 2 * form]))
    except OSError:  # the kernel no longer takes the first form
        continue
    for user in (0, 1000):
        try:
            subprocess.run([PROGRAM, "--version"], capture_output=True, user=user)
            runs = True
        except PermissionError:
            runs = False
        said = subprocess.run(["/b/lsinstalled", "marked"], capture_output=True, text=True, user=user).stdout
        asked += 1
        refused += not runs
        if (said.split("\n")[1].split("\t")[1] == "cmd") != runs:
            wrong += 1
            print(f"powers: form {form}, start {start}, given {given:#x}, inherited {inherited:#x}, user {user}: runs {runs}, said {said}")
print(f"{asked} compared, {refused} refused by the kernel, {wrong} wrong")
sys.exit(wrong != 0 or asked == 0)
A
failed=0 all=
for allowed in "" "--cap-drop=all --cap-add=setuid,setgid,setfcap" "--cap-add=net_admin,net_raw" "--security-opt=no-new-privileges" "--privileged"; do
    # shellcheck disable=SC2086
    said=$("$engine" run --rm --init $allowed -v "$bin:/b/lsinstalled:ro" -v "$tmp:/t:ro" docker.io/library/python:3.12-slim python3 /t/ask.py) || failed=1
    echo "${allowed:-as the engine has it}: $said"; all+=$said
done
# What rpm recorded of each program, against what it has: nothing to say of an image as it is, and what was added told.
cat > "$tmp/rpm.sh" <<'A'
told() { /b/lsinstalled --audit | grep -E '^altered.*(cap_|every capability)' | cut -f 1,2,5 | sed 's/; last changed.*//' | sort; }
echo "as it is: $(told)"
setcap cap_net_raw,cap_net_admin=ep /usr/bin/tty; setcap cap_setuid=ep /usr/bin/newuidmap; setcap cap_setgid,cap_kill=ep /usr/bin/newgidmap
told
A
want=$(printf '%s\n' 'as it is: ' \
    $'altered\t/usr/bin/newgidmap\thas cap_kill, which its package did not record' \
    $'altered\t/usr/bin/tty\thas cap_net_admin,cap_net_raw, which its package did not record')
"$engine" pull -q docker.io/library/fedora:latest > /dev/null
got=$("$engine" run --rm --init --network none -v "$bin:/b/lsinstalled:ro" -v "$tmp:/t:ro" docker.io/library/fedora:latest sh /t/rpm.sh 2>&1) || true
if [ "$got" = "$want" ]; then echo "what rpm recorded: ok"; else printf 'powers: rpm: got\n%s\n' "$got" >&2; failed=1; fi
# Where the kernel refuses nothing, nothing was compared.
grep -qE '[1-9][0-9]* refused' <<< "$all" || { echo "powers: the kernel refused nothing" >&2; failed=1; }
exit $failed
