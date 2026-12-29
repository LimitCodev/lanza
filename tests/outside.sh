#!/bin/bash
# --root on an image against lsinstalled inside of it: the same names, lists and audit, but for the files that a running container has
# mounted over its own. And the state of the image against that of a container of it that has run, through a tar. Usage: tests/outside.sh ENGINE IMAGE...   ENGINE must mount images, as podman does.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
engine=$1 fails=0; shift
bin=$PWD/target/release tmp=$(mktemp -d); made=; trap 'rm -rf "$tmp"; [ -z "$made" ] || "$engine" rm -f "$made" > /dev/null' EXIT
cat > "$tmp/ask" <<'A'
for ask in "sh bash awk ls python3 perl nosuch zlib glibc musl openssl coreutils /usr/bin/env /etc/passwd" --all "--audit --deep --all"; do
    /b/lsinstalled $root $ask
    echo "exit $?"
done
A
# What the engine mounts, and the directories of that.
plain() { sed -E 's#--root /img ##; \#\t/(etc/(hostname|hosts|resolv.conf|mtab)|dev|proc|sys|run)\t#d; s/looked for in [0-9]+ dir/looked for in dir/; s/[0-9]+ files of ([0-9]+ packages): [0-9]+ compared/\1/'; }
run() { "$engine" run --rm --init --network none -v "$bin:/b:ro" -v "$tmp/ask:/ask:ro" "$@"; }
for image; do
    # shellcheck disable=SC2016
    run --entrypoint /bin/sh "$image" -c 'root="" HOME=/root XDG_CACHE_HOME=/nosuch LC_ALL=C \
        PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin exec /bin/sh /ask' 2>&1 | plain > "$tmp/in"
    run -e root="--root /img" -e LC_ALL=C --mount "type=image,source=$image,destination=/img" docker.io/library/alpine:latest \
        sh /ask 2>&1 | plain > "$tmp/out"
    if [ "$(wc -l < "$tmp/in")" -gt 100 ] && cmp -s "$tmp/in" "$tmp/out"; then echo "ok   $image: $(wc -l < "$tmp/in") lines"
    else echo "FAIL $image:"; diff "$tmp/in" "$tmp/out" | cut -c1-300 | head -20; fails=$((fails + 1)); fi
    want=$(run --mount "type=image,source=$image,destination=/img" docker.io/library/alpine:latest /b/lsinstalled --root /img --state | tail -1 | cut -f4,5)
    made=$("$engine" create --init --network none --entrypoint /bin/sh "$image" -c :) && "$engine" start -a "$made"
    got=$("$engine" export "$made" | run -i docker.io/library/alpine:latest \
        sh -c 'mkdir /img && tar -xp -C /img && /b/lsinstalled --root /img --state' | tail -1 | cut -f4,5)
    "$engine" rm -f "$made" > /dev/null; made=
    if [ "$want" = "$got" ] && [[ $want =~ ^[0-9a-f]{16} ]]; then echo "ok   $image: state $want"
    else echo "FAIL $image: state '$want', through a tar '$got'"; fails=$((fails + 1)); fi
done
# What is mounted there is looked at too: only what the kernel makes up is not.
# shellcheck disable=SC2016
found=$(run --mount "type=image,source=$image,destination=/img" --mount type=tmpfs,destination=/img/dev docker.io/library/alpine:latest \
    sh -c 'cp /bin/busybox /img/dev/door && chmod 4755 /img/dev/door && /b/lsinstalled --root /img --audit --deep' | grep -c '^unowned	/dev/door')
if [ "$found" = 1 ]; then echo "ok   mounted"; else echo "FAIL mounted: nothing told of /dev/door"; fails=$((fails + 1)); fi
exit $((fails > 0))
