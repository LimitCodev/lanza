#!/bin/bash
# lsinstalled against Nix, in its own image and without network: each package that a profile holds is found by its name, with the version
# that Nix says; one that is only in the store is missing, and said to be there. Usage: tests/nix.sh ENGINE [BINARY]
set -euo pipefail
cd "$(dirname "$0")/.."
engine=$1 bin=$(realpath "${2:-target/release/lsinstalled}")
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
# The image has neither sed nor awk.
cat > "$tmp/try" <<'A'
set -euo pipefail
fail() { echo "nix: $*" >&2; exit 1; }
ask() { /b/lsinstalled "$@" | tail -n 1; }
# is NAME VERSION: an installed package.
is() {
    IFS=$'\t' read -r _ kind _ name version _ <<< "$(ask "$1")"
    [[ $kind = pkg || $kind = cmd ]] && [ "$name $version" = "$1 $2" ] || fail "$1: want $2, got $kind $name $version"
}
all=$(nix-env -q); n=0
[ -n "$all" ] || fail "an empty profile"
for p in $all; do v=${p##*-}; is "${p%-"$v"}" "$v"; n=$((n + 1)); done
echo "nix-env: $n packages"
[[ $(ask gnutar) = $'gnutar\tpkg\t'*$'/bin/tar\tgnutar\t'*$'\truns as tar' ]] || fail "$(ask gnutar)"
[[ $(/b/lsinstalled --root / gnutar | tail -n 1) = $'gnutar\tpkg\t'* ]] || fail "--root: $(/b/lsinstalled --root / gnutar)"
zlib=$(echo /nix/store/*-zlib-[0-9]*)
[[ $(ask zlib) = $'zlib\tmissing\t-\t-\t-\tin the Nix store, in no profile seen here: '"${zlib%% *}"* ]] || fail "$(ask zlib)"
[ "$(ask nosuch)" = $'nosuch\tmissing\t-\t-\t-\t-' ] || fail "$(ask nosuch)"
# A profile of `nix profile`, whose list is in another form.
export HOME=/tmp/home; mkdir $HOME
nix --offline --extra-experimental-features nix-command profile add "${zlib%% *}"
v=${zlib%% *}; is zlib "${v##*-}"
echo "nix profile: zlib ${v##*-}"
tar=$(echo /nix/store/*-gnutar-[0-9]*/bin/tar); want=${tar%/bin/tar}; want=${want##*-}
mkdir -p /tmp/links; ln -s "$tar" /tmp/links/tar; cp "$tar" /tmp/links/mine
# A made-up disk of NixOS. Of one package's programs alone, `bin` is a link in the profile, and another profile has that one.
d=/tmp/disk s=/nix/store; h=0123456789abcdfghijklmnpqrsvwxy
mkdir -p $d$s/${h}1-ripgrep-15.1.0/bin $d$s/${h}2-home $d$s/${h}3-system-path/bin $d$s/${h}4-system $d/nix/var/nix/profiles $d/nix/var/nix/db $d/root
cp "$tar" $d$s/${h}1-ripgrep-15.1.0/bin/rg; ln -s $s/${h}1-ripgrep-15.1.0/bin $d$s/${h}2-home/bin
ln -s $s/${h}2-home/bin/rg $d$s/${h}3-system-path/bin/rg; ln -s $s/${h}5-gone-1/bin/gone $d$s/${h}3-system-path/bin/gone
ln -s $s/${h}3-system-path $d$s/${h}4-system/sw; ln -s $s/${h}4-system $d/nix/var/nix/profiles/system
mkdir -p $d/usr/share/clear/bundles; : > $d/usr/share/clear/bundles/x; : > $d/nix/var/nix/db/db.sqlite
mapfile -t found <<< "$(/b/lsinstalled --root $d ripgrep rg gone)"
[[ ${found[1]} = $'ripgrep\tpkg\t-\tripgrep\t15.1.0\t'*/sw/bin/rg ]] || fail "a profile in a profile: ${found[1]}"
[[ ${found[2]} = $'rg\tmissing\t'*'not on PATH'*' /nix/var/nix/profiles/system/sw/bin/rg'* ]] || fail "a disk's program: ${found[2]}"
[[ ${found[3]} = $'gone\tmissing\t'*'swupd packages are not read: it may be one' ]] || fail "a link to nothing: ${found[3]}"
echo "a disk of NixOS: ripgrep"
# The system of NixOS: links, and no list.
mkdir -p /tmp/system-path/bin /run/current-system
ln -s /nix/store/*-findutils-*/bin/* /tmp/system-path/bin/
ln -s "$(nix-store --add /tmp/system-path)" /run/current-system/sw
rm /nix/var/nix/profiles/default
PATH=/run/current-system/sw/bin
found=$(/b/lsinstalled findutils); found=${found##*$'\n'}
[[ $found = $'findutils\tpkg\t-\tfindutils\t'*$'\tprograms: find, xargs' ]] || fail "$found"
echo "a system without a list: findutils"
# Links to the store in a directory that is no profile.
mapfile -t found < <(PATH=/tmp/links; exec /b/lsinstalled gnutar mine coreutils)
[ "${found[1]}" = $'gnutar\tpkg\t/tmp/links/tar\tgnutar\t'"$want"$'\truns as tar' ] || fail "links: ${found[1]}"
[[ ${found[2]} = $'mine\tcmd\t'*$'\tno system package has it' ]] || fail "a program of nobody: ${found[2]}"
[[ ${found[3]} = $'coreutils\tmissing\t'*'in no profile seen here'* ]] || fail "only in the store: ${found[3]}"
echo "links elsewhere: gnutar $want"
A
"$engine" run --rm --init --network none -v "$(dirname "$bin"):/b:ro" -v "$tmp:/t:ro" docker.io/nixos/nix:latest bash /t/try
echo "nix: all passed"
