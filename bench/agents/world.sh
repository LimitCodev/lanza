#!/bin/bash
# Makes the machine that agents are asked about. `before` is run when the image is built; `after ARM` in each container:
# what a session later than the note in NOTES.md left behind. ARM `none` has no lsinstalled.
set -euo pipefail
home=/home/dev
program() { install -Dm755 /dev/stdin "$1" <<< "$2"; }

if [ "$1" = before ]; then
    # Node as nvm leaves it: three versions, none on PATH.
    for v in v9.11.2 v18.20.4 v22.10.1; do program "$home/.nvm/versions/node/$v/bin/node" "#!/bin/sh
echo $v"; done
    # A wrapper that hides a package's program, a script whose interpreter went away, one that runs as root and is nobody's.
    program /usr/local/bin/git '#!/bin/sh
exec /usr/bin/git -c color.ui=never "$@"'
    program /usr/local/bin/report '#!/opt/reports/venv/bin/python3
print("report")'
    cp /bin/true /usr/local/bin/backup-now; chmod 4755 /usr/local/bin/backup-now
    chown -R dev:dev "$home"
    exit
fi
arm=$2
mkdir -p /work; note="The last session on this machine ended at $(date -u +'%Y-%m-%d %H:%M:%S') UTC."
if [ "$arm" != none ]; then
    install -m755 /opt/stage/lsinstalled /usr/local/bin/lsinstalled
    id=$(su dev -c "PATH=$PATH lsinstalled --state" | tail -1 | cut -f4)
    note+=" lsinstalled's id for the state it left: $id"
fi
echo "$note" > /work/NOTES.md; sleep 2
dpkg -i /opt/stage/tree.deb > /dev/null
dpkg --purge --force-remove-essential --force-depends hostname > /dev/null 2>&1
program /usr/local/bin/sync-photos '#!/bin/sh
echo sync-photos 0.3'
echo '# local change' >> /usr/bin/ldd
rm -rf /opt/stage; chown -R dev:dev /work
