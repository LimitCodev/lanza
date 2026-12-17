#!/bin/bash
# Runs scripts/check.sh as CI would, in a clean container, on a copy of the working tree (uncommitted changes
# included, target/ excluded), so nothing from this machine's caches, fonts or PATH helps it pass.
# Usage: lab/ci.sh. LAB_REBUILD=1 builds the image again.
set -eu
cd "$(dirname "$0")/.."
img=localhost/lanza-ci:1
if [ -n "${LAB_REBUILD:-}" ] || ! podman image exists "$img"; then
    podman build -t "$img" -f lab/ci.Containerfile lab
fi
exec podman run --rm --init --cpuset-cpus 0-3 --memory 4g -v "$PWD:/src:ro,Z" "$img" \
    bash -c 'tar -C /src --exclude=./target -cf - . | tar -xf - && scripts/check.sh'
