#!/bin/bash
# Runs a command in the lab container with the repository mounted at /lanza (read-write, for target/).
# Usage: lab/run.sh [command...]   default: lanza/tests/e2e.sh target/release/lanza
# The image is built on first use; LAB_REBUILD=1 builds it again.
set -eu
cd "$(dirname "$0")/.."
img=localhost/lanza-lab:1
if [ -n "${LAB_REBUILD:-}" ] || ! podman image exists "$img"; then
    podman build -t "$img" -f lab/Containerfile lab
fi
[ $# -gt 0 ] || set -- lanza/tests/e2e.sh target/release/lanza
exec podman run --rm --init --cpuset-cpus 0-3 --memory 2g --network none \
    -v "$PWD:/lanza:Z" -e HOME=/tmp -e XDG_CACHE_HOME=/tmp/cache "$img" "$@"
