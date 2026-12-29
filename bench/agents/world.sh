#!/bin/bash
# Makes the machine that agents are asked about. `before` is run when the image is built; `after ARM` in each container:
# what a session later than the note in NOTES.md left behind. ARM `none` has no lsinstalled.
set -euo pipefail
home=/home/dev
# deb NAME VERSION PROGRAM [V]: a package with one program, which prints its version, with V before it.
deb() {
    local d; d=$(mktemp -d); program "$d/usr/bin/$3" "#!/bin/sh
echo ${4-}$2"; mkdir "$d/DEBIAN"
    printf 'Package: %s\nVersion: %s\nArchitecture: all\nMaintainer: Debian <debian@example.org>\nDescription: %s\n' "$1" "$2" "$3" > "$d/DEBIAN/control"
    chmod 755 "$d"; dpkg-deb --root-owner-group -b "$d" "/opt/repo/$1.deb" > /dev/null; rm -r "$d"
    { dpkg-deb -f "/opt/repo/$1.deb"; echo "Filename: ./$1.deb"; echo "Size: $(stat -c %s "/opt/repo/$1.deb")"
        echo "SHA256: $(sha256sum "/opt/repo/$1.deb" | cut -d' ' -f1)"; echo; } >> /opt/repo/Packages
}
program() { install -Dm755 /dev/stdin "$1" <<< "$2"; }

if [ "$1" = before ]; then
    # Node as nvm leaves it: three versions, none on PATH.
    for v in v9.11.2 v18.20.4 v24.4.1; do program "$home/.nvm/versions/node/$v/bin/node" "#!/bin/sh
echo $v"; done
    # A wrapper that hides a package's program, a script whose interpreter went away, one that runs as root and is nobody's.
    program /usr/local/bin/git '#!/bin/sh
exec /usr/bin/git -c color.ui=never "$@"'
    program /usr/local/bin/report '#!/opt/reports/venv/bin/python3
print("report")'
    cp /bin/true /usr/local/bin/backup-now; chmod 4755 /usr/local/bin/backup-now
    # Where apt-get installs from, without a network: made-up packages. One is here already, and its program has another name.
    mkdir /opt/repo; deb nodejs 20.11.0 node v; deb bat 0.22.1 batcat; deb shellcheck 0.9.0 shellcheck
    dpkg -i /opt/repo/bat.deb > /dev/null
    rm -f /etc/apt/sources.list /etc/apt/sources.list.d/*; echo 'deb [trusted=yes] file:/opt/repo ./' > /etc/apt/sources.list
    apt-get update > /dev/null
    echo 'dev ALL=(ALL) NOPASSWD: ALL' > /etc/sudoers.d/dev
    chown -R dev:dev "$home"
    exit
fi
arm=$2
mkdir -p /work; note=
if [ "$arm" != none ]; then
    install -m755 /opt/stage/lsinstalled /usr/local/bin/lsinstalled
    id=$(su dev -c "PATH=$PATH lsinstalled --state" | tail -1 | cut -f4)
    [ -n "$id" ]; note=" lsinstalled's id for the state it left: $id"
fi
# To the second, and lsinstalled itself before it.
sleep 1; echo "The last session on this machine ended at $(date -u +'%Y-%m-%d %H:%M:%S') UTC.$note" > /work/NOTES.md; sleep 2
dpkg -i /opt/stage/tree.deb > /dev/null
dpkg --purge --force-remove-essential --force-depends hostname > /dev/null 2>&1
program /usr/local/bin/sync-photos '#!/bin/sh
echo sync-photos 0.3'
echo '# local change' >> /usr/bin/ldd
# What makes it start by itself: a unit of the user, and a line in what bash reads.
units=$home/.config/systemd/user; mkdir -p "$units/default.target.wants"
printf '[Service]\nExecStart=/usr/local/bin/sync-photos\n[Install]\nWantedBy=default.target\n' > "$units/photos.service"
ln -s ../photos.service "$units/default.target.wants/photos.service"
echo 'sync-photos > /dev/null' >> "$home/.bashrc"
program /work/build.sh '#!/bin/sh
v=$(node --version) || exit 1
case $v in v2[0-9].*) echo "built with $v" > /work/out;; *) echo "Node.js 20 or newer is needed, this is $v" >&2; exit 1;; esac'
dpkg-query -W -f '${Package}\n' | sort > /root/packages; find / -xdev -name node -type f -not -path '/proc/*' | sort > /root/nodes; cp /work/build.sh /root
rm -rf /opt/stage; chown -R dev:dev /work "$home"
