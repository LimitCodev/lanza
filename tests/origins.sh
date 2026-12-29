#!/bin/bash
# lsinstalled against npm, pnpm, bun, pip, pipx, uv, conda, mise and cargo: each installs programs in a container, and the note must name the
# package and the version that the manager itself says. It downloads images and packages.
# Usage: tests/origins.sh ENGINE [BINARY]
set -euo pipefail
cd "$(dirname "$0")/.."
engine=$1 bin=$(realpath "${2:-target/release/lsinstalled}")
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
# In each script, `is PROGRAM NOTE` once PATH leads to it.
cat > "$tmp/is" <<'A'
set -euo pipefail
is() {
    # Without the other copies, which are the image's.
    got=$(/b/lsinstalled "$1" | tail -n 1 | cut -f 4- | sed 's/\talso [^;]*; /\t/')
    [ "$got" = "-	-	$2" ] || { echo "origins: $1: want '$2', got '$got'" >&2; exit 1; }
    echo "$1: $2"
}
A
cat > "$tmp/node" <<'A'
. /t/is
npm install --global --silent typescript @biomejs/biome pnpm bun --allow-scripts=bun
version() { npm ls --global --json | node -p "JSON.parse(require('fs').readFileSync(0)).dependencies['$1'].version"; }
for p in tsc=typescript biome=@biomejs/biome pnpm=pnpm; do is "${p%=*}" "npm package ${p#*=} $(version "${p#*=}")"; done
export PNPM_HOME=/root/pnpm PATH=/root/pnpm:/root/pnpm/bin:/root/.bun/bin:$PATH
pnpm add --global cowsay@1.6.0 > /dev/null; is cowsay "npm package cowsay 1.6.0"
bun add --global semver@7.7.2 > /dev/null 2>&1; is semver "npm package semver 7.7.2"
# The one before writes its scripts in another way.
npm install --global --silent pnpm@9
mkdir /root/old; export PNPM_HOME=/root/old PATH=/root/old:$PATH
pnpm add --global rimraf@6.0.1 > /dev/null; is rimraf "npm package rimraf 6.0.1"
A
cat > "$tmp/python" <<'A'
. /t/is
pip install --quiet --root-user-action ignore pipx uv 2> /dev/null
export PATH=/root/.local/bin:$PATH
pipx install --quiet black > /dev/null 2>&1; pipx install --quiet --suffix=@old black==24.10.0 > /dev/null 2>&1
is black "pipx package $(pipx list --short | grep '^black ' | sort -V | tail -n 1)"
is black@old "pipx package black 24.10.0"
uv tool install --quiet ruff; uv tool install --quiet pre-commit
for t in ruff pre-commit; do is $t "uv tool $(uv tool list | grep "^$t " | sed 's/ v/ /')"; done
# Into the image's own Python, into the user's directory, and into an environment.
shown() { "$@" show "$p" 2> /dev/null | sed -n 's/^Name: //p; s/^Version: //p' | paste -sd ' '; }
p=pipx; is $p "Python package $(shown pip)"
pip install --quiet --root-user-action ignore --user httpie 2> /dev/null; p=httpie; is http "Python package $(shown pip)"
python -m venv /root/env; /root/env/bin/pip install --quiet black 2> /dev/null
p=black; PATH=/root/env/bin:$PATH is black "Python package $(shown /root/env/bin/pip)"
A
cat > "$tmp/conda" <<'A'
. /t/is
for p in python3=python conda=conda openssl=openssl; do
    is "${p%=*}" "conda package $(conda list --name base "^${p#*=}\$" | tail -n 1 | awk '{ print $1, $2 }')"
done
A
cat > "$tmp/mise" <<'A'
. /t/is
apt-get -qq update; apt-get -qq install -y curl ca-certificates xz-utils > /dev/null 2>&1
curl -fsSL https://mise.run | sh > /dev/null 2>&1
data=/root/.local/share/mise; export PATH=/root/.local/bin:$data/shims:$PATH
mise use --global --yes node@22 npm:cowsay@1.6.0 > /dev/null 2>&1; mise reshim
is node "shim of mise: the version depends on the directory it is run in"
PATH=$data/installs/node/22/bin:$PATH is node "mise tool node $(mise current node)"
PATH=$(dirname "$(mise which cowsay)"):$PATH is cowsay "npm package cowsay 1.6.0"
A
cat > "$tmp/cargo" <<'A'
. /t/is
cargo install --quiet --locked hexyl > /dev/null 2>&1
is hexyl "cargo package $(cargo install --list | sed -n 's/^\(hexyl\) v\(.*\):$/\1 \2/p')"
A
# They wait for the network more than for the processor: all at once, each with its own output.
one() {
    timeout 600 "$engine" run --rm --init --cpus 2 -v "$bin:/b/lsinstalled:ro" -v "$tmp:/t:ro" --entrypoint /bin/bash "docker.io/$2" \
        "/t/$1" > "$tmp/$1.out" 2>&1
}
jobs=()
for j in cargo=library/rust:1-slim-bookworm node=library/node:24-slim python=library/python:3.12-slim conda=condaforge/miniforge3:latest mise=library/debian:13-slim; do
    one "${j%%=*}" "${j#*=}" & jobs+=("$!:${j%%=*}")
done
failed=0
for j in "${jobs[@]}"; do
    wait "${j%%:*}" || { failed=1; echo "origins: ${j#*:} failed" >&2; }
    cat "$tmp/${j#*:}.out"
done
exit $failed
