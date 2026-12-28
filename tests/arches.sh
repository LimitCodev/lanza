#!/bin/bash
# lsinstalled built for one processor against the build for another: prints what `--root` says of the same images, but for when a file
# changed, which is when the image was put there. What one machine prints is then compared with what the other does, byte by byte. CI does it with an x86_64 and an aarch64 machine.
# Usage: tests/arches.sh ENGINE [BINARY [IMAGE EMULATOR]] > answers
#   ENGINE must mount images, as podman does. The last two are for a build that this machine cannot run: an image that has EMULATOR.
set -euo pipefail
cd "$(dirname "$0")/.."
engine=$1 bin=$(realpath "${2:-target/release/lsinstalled}") runs=${3:-docker.io/library/alpine:latest} with=${4:-}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
# For x86_64 all of them, whatever this machine is, and by their sums: a tag may lead to other files a minute later. The packages are
# of pacman, dpkg, apk, and rpm in SQLite and in Berkeley DB.
images=(
    archlinux@sha256:4d20337386fe97f8da4f9815250ea19adbb813db31a8e2cf47d9c8dceefd6c7b
    debian@sha256:44d3090379a2b9c3035efbb6c4176fcd8f10c4ee8cb929b545126f6dc320b02f
    alpine@sha256:4982316723c1242097cdb63f1362899011d8f95168da8a619a774453b7d9e1c1
    fedora@sha256:53d138f25f6738257c78553d51369b662efc0e0eb1cd1556a2fe0ad5a115be88
    rockylinux@sha256:d4eb7e54a7d6ca9b6409975c94fea6f03b351f9da7806808601f548b2a881d5b
    amazonlinux@sha256:b0840917eb9ab21f8f3b5311504886d1ff49f8e0d66ff27d4ef09c36fba2b019
)
cat > "$tmp/ask" <<'A'
ask() { echo "== $*"; $WITH /b/lsinstalled --root /img "$@" 2>&1 || echo "exit $?"; }
ask --all; ask --all --json; ask --search --all e; ask --audit --deep --all
# Every name of the lists, as a name: programs, packages and what is not there.
for column in 2 4; do
    $WITH /b/lsinstalled --root /img --all | tail -n +2 | cut -f$column | sort -u | grep -v '^[-#]' | xargs -n 200 $WITH /b/lsinstalled --root /img nosuch || true
done
A
for image in "${images[@]}"; do
    echo "== $image"
    # What is only mounted is not fetched.
    "$engine" image exists "docker.io/library/$image" || "$engine" pull -q "docker.io/library/$image" > /dev/null
    "$engine" run --rm --init --network none -e LC_ALL=C -e WITH="$with" -v "$bin:/b/lsinstalled:ro" -v "$tmp/ask:/ask:ro" \
        --mount "type=image,source=docker.io/library/$image,destination=/img" --entrypoint /bin/sh "$runs" /ask |
        sed -E 's/(last changed) [0-9TZ:-]+/\1/' > "$tmp/said"
    # An answer that is the same because there is none would prove nothing.
    [ "$(wc -l < "$tmp/said")" -gt 100 ] || { echo "arches: $image: too little was said" >&2; head -5 "$tmp/said" >&2; exit 1; }
    echo "$image: $(wc -l < "$tmp/said") lines" >&2
    cat "$tmp/said"
done
