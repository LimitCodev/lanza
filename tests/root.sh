#!/bin/bash
# --root: a made-up system whose links try to lead out of its directory, and this one seen as another. What the kernel is asked
# tells whether anything outside was looked at. Usage: tests/root.sh [binary]   Needs strace.
# `id` is the state asked about: some ask about another in a shell of their own.
# shellcheck disable=SC2030,SC2031
set -uo pipefail
bin=$(realpath "${1:-target/release/lsinstalled}") fails=0
check() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: got '$2', want '$3'"; fails=$((fails + 1)); fi; }
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export XDG_CACHE_HOME=$tmp/cache LC_ALL=C
r="$tmp/a disk"
mkdir -p "$r"/{usr/bin,usr/share/applications,etc,var/lib/dpkg/info,root/.cache/lsinstalled,root/.cargo/bin,proc}
ln -s usr/bin "$r/bin"
tool() { printf '#!/bin/tool\n' > "$1"; chmod 755 "$1"; }
cp "$bin" "$r/usr/bin/tool"; tool "$r/usr/bin/script"; tool "$r/root/.cargo/bin/apart"
printf 'secret' > "$tmp/outside"; chmod 755 "$tmp/outside"
ln -s /usr/bin/tool "$r/usr/bin/whole"; ln -s ../../../../../../../usr/bin/tool "$r/usr/bin/up"
ln -s "$tmp/outside" "$r/usr/bin/far"; ln -s ../../../outside "$r/usr/bin/near"; ln -s /proc/self/root/usr/bin/env "$r/usr/bin/magic"
ln -s round "$r/usr/bin/round"; mkfifo -m 755 "$r/usr/bin/pipe"; ln -s "$tmp" "$r/usr/bin/dir"
# Only whoever is root there may run it, which nobody has to be here.
cp "$bin" "$r/usr/bin/roots"; chmod 700 "$r/usr/bin/roots"; cp "$bin" "$r/usr/bin/plain"; chmod 644 "$r/usr/bin/plain"
printf 'Package: tool\nStatus: install ok installed\nVersion: 1.2-3\nArchitecture: all\n\n' > "$r/var/lib/dpkg/status"
printf '/.\n/usr\n/usr/bin\n/usr/bin/tool\n' > "$r/var/lib/dpkg/info/tool.list"
printf '[Desktop Entry]\nType=Application\nName=A Tool\nExec=tool\n' > "$r/usr/share/applications/a.desktop"
for i in $(seq 30); do ln -s tool "$r/usr/bin/many$i"; done

kinds() { "$bin" --root "$r" "$@" | tail -n +2 | cut -f1-5 | tr '\t\n' ' ;'; }
check found "$(kinds tool whole up script roots)" \
    "tool cmd /usr/bin/tool tool 1.2-3;whole cmd /usr/bin/whole tool 1.2-3;up cmd /usr/bin/up tool 1.2-3;script cmd /usr/bin/script - -;roots cmd /usr/bin/roots - -;"
check leads_out "$(kinds far near magic round pipe dir ../../outside "$tmp/outside" sh | grep -o ' [a-z]* [^ ]* - -;' | sort -u)" " missing - - -;"
check app_and_package "$(kinds "a tool" plain)" "a tool app /usr/bin/tool tool 1.2-3;plain noexec /usr/bin/plain - -;"
check home "$("$bin" --root "$r" apart | tail -1 | cut -f6)" "there, but not on PATH: /root/.cargo/bin/apart"
more=$("$bin" --root "$r" --search many | tail -1)
check offered "$more" "# 10 more: lsinstalled --root '$r' --search --all many"
check offered_works "$(eval "\"\$bin\" ${more#*: lsinstalled }" | tail -n +2 | wc -l)" 30
check need "$("$bin" --root "$r" --need tool > /dev/null; echo $?)$("$bin" --root "$r" --need sh > /dev/null; echo $?)" 01
says() { { "$bin" "$@" > /dev/null; } 2>&1; echo $?; }
check no_directory "$(says --root /nope sh)" "$(printf 'lsinstalled: no such directory: /nope\n2')"
check is_a_file "$(says --root /etc/passwd sh)" "$(printf 'lsinstalled: no such directory: /etc/passwd\n2')"
check needs_one "$(says --root)" "$(printf 'lsinstalled: --root needs a directory (see --help)\n2')"
check not_with_agents "$(says --root / --agents)" "$(printf 'lsinstalled: --root goes with names, --search, --all, --audit, --state and --since (see --help)\n2')"

# By a path: only the directory itself, where the output may go, and what the kernel says of this process and its processors.
outside() {
    strace -f -qq -s 300 -o "$tmp/trace" "$bin" --root "$r" "$@" > /dev/null 2>&1
    # A cache of the other system could say anything.
    grep -F '/.cache/lsinstalled/' "$tmp/trace"
    grep -E '^[0-9]+ +[a-z0-9_]+\(' "$tmp/trace" | grep -E '"' |
        grep -vE '^[0-9]+ +(execve|write|read|pread64|getdents64|fstat)\(|openat2\([0-9]+, .*RESOLVE_IN_ROOT|readlinkat\([0-9]+, ""' |
        grep -vF -e "openat(AT_FDCWD, \"$r\", O_RDONLY|O_PATH|O_DIRECTORY)" -e '"/dev/null"' -e '"/proc/self/fd/' -e '"/proc/self/uid_map"' -e '"/proc/self/cgroup"' -e '"/proc/sys/kernel/osrelease"' \
            -e '"/proc/locks"' -e '"/sys/fs/cgroup'
}
check names_stay_in "$(outside tool far near magic round sh /etc/passwd)" ""
check lists_stay_in "$(outside --all; outside --search a)" ""
check audit_stays_in "$(outside --audit; outside --audit --deep --all)" ""
check trace_sees_it "$(grep -c RESOLVE_IN_ROOT "$tmp/trace" | grep -vc '^0$')" 1
check no_cache "$(find "$tmp/cache" "$r/root/.cache/lsinstalled" -mindepth 1 2> /dev/null)" ""
check root_of_audit "$("$bin" --root "$r" --audit --deep | tail -1 | grep -c 'looked for in 1[0-9] directories')" 1

# A pipe that nobody writes to, or more than there is memory for, in the place of what is read: an answer that says so, and soon.
for odd in pipe huge; do
    for f in var/lib/dpkg/status var/lib/dpkg/info/tool.list var/lib/dpkg/info/tool.md5sums usr/share/applications/a.desktop; do
        s="$tmp/$odd"; rm -rf "$s"; cp -a "$r" "$s"; rm -f "$s/$f"
        if [ $odd = pipe ]; then mkfifo "$s/$f"; else truncate -s 1T "$s/$f"; fi
        for ask in "tool nosuch" --audit --all; do
            # shellcheck disable=SC2086
            (ulimit -v 2000000; timeout 5 "$bin" --root "$s" $ask > "$tmp/said" 2>&1) || check "$odd $f $ask" "exit $?" 0
        done
        [ $f != var/lib/dpkg/status ] ||
            check "${odd}_told" "$("$bin" --root "$s" nosuch | grep -c 'could not be read whole')$("$bin" --root "$s" --need --audit > /dev/null; echo $?)" 11
    done
done
# Settings that name the same file over and over.
s="$tmp/again"; mkdir -p "$s"/{etc,var/lib/pacman/local/x-1-1}; printf '%%NAME%%\nx\n\n%%VERSION%%\n1-1\n' > "$s/var/lib/pacman/local/x-1-1/desc"
head -c 900000 /dev/zero | tr '\0' '#' > "$s/etc/more"; yes 'Include = /etc/more' | head -20000 > "$s/etc/pacman.conf"
check settings_end "$( (ulimit -v 2000000; timeout 5 "$bin" --root "$s" --audit > /dev/null 2>&1); echo $?)" 0

# Less on the disk than what it grows to: gzip, holes, links to the same file. Told in place of an answer, before the machine suffers.
s="$tmp/grows"; p="$s/var/lib/pacman/local"; mkdir -p "$p/x-1-1"; cp "$tmp/again/var/lib/pacman/local/x-1-1/desc" "$p/x-1-1/"
{ echo '#mtree'; yes ./a | head -c 60000000; } | gzip -1 > "$p/x-1-1/mtree"
over() { "$bin" --root "$@" 2>&1; echo $?; }
check too_much_memory "$(over "$s" --audit)" \
    "$(printf 'lsinstalled: reading what is in the directory of --root takes more than 512 MB of memory: no answer\n2')"
rm "$p/x-1-1/mtree"; truncate -s 255M "$s/big"
for i in $(seq 200); do mkdir "$p/y$i-1-1"; ln -s /big "$p/y$i-1-1/files"; cp "$p/x-1-1/desc" "$p/y$i-1-1/"; done
check too_much_time "$(over "$s" tool)" \
    "$(printf 'lsinstalled: reading what is in the directory of --root takes more than 10 seconds: no answer\n2')"

# A package's file that was altered, with times that say it was not; and one of nothing but holes.
s="$tmp/altered"; cp -a "$r" "$s"; printf '%s  usr/bin/tool\n' 0123456789abcdef0123456789abcdef > "$s/var/lib/dpkg/info/tool.md5sums"
chmod 755 "$s/usr/bin/tool"; touch "$s/var/lib/dpkg/info/tool.list"
row() { "$bin" --root "$s" --audit | grep -P '\ttool\t' | cut -f1,2,5 | sed 's/; last.*//'; }
check times_are_not_believed "$(row)" "altered	/usr/bin/tool	its content differs"
truncate -s 1T "$s/usr/bin/tool"
check holes "$(timeout 10 bash -c "$(declare -f row); bin='$bin' s='$s'; row")" "unread	/usr/bin/tool	reading it failed"

# Names that look like more of the note, and a command in it.
s="$tmp/forged"; cp -a "$r" "$s"; bad="x; see lsinstalled \$(id)"; cp "$bin" "$s/usr/bin/$bad"; chmod 4755 "$s/usr/bin/$bad"
printf '/usr/bin/%s\n' "$bad" >> "$s/var/lib/dpkg/info/tool.list"
printf '[Desktop Entry]\nType=Application\nName=nosuch%s\nExec=tool\n' "$bad" > "$s/usr/share/applications/b.desktop"
check forged_in_total "$("$bin" --root "$s" --audit --deep | tail -1 | grep -oF "whether they should: '/usr/bin/$bad'")" "whether they should: '/usr/bin/$bad'"
check forged_name "$("$bin" --root "$s" nosuch | tail -1 | cut -f6)" "partial matches: 'nosuch$bad'"
mkdir "$tmp/back\\slash"; cp -a "$r/." "$tmp/back\\slash/"
check backslash "$("$bin" --root "$tmp/back\\slash" --search many | tail -1)" "# 10 more: lsinstalled --root DIR --search --all many"

# States by content. What somebody did in a copy: a program, a version, a line for the shell, a unit and the link that starts it.
old="$tmp/an old" new=$tmp/new npm=usr/lib/node_modules/npm; cp -a "$r" "$old"; mkdir -p "$old/$npm/bin" "$old/etc/systemd/system" "$old/usr/local/bin"
printf 'alias a=b\n' > "$old/root/.bashrc"; printf 'hunter2 one' > "$old/usr/local/bin/mine"; chmod 755 "$old/usr/local/bin/mine"
echo '{"name":"npm","version":"10.9.7"}' > "$old/$npm/package.json"; tool "$old/$npm/bin/npm-cli.js"; ln -s ../lib/node_modules/npm/bin/npm-cli.js "$old/usr/bin/npm"
state() { "$bin" --root "$1" --state | tail -1 | cut -f"${2:-4}"; }
since() { "$bin" --root "$1" --since "$id" | sed '1d;$d' | cut -f1,2,4,5 | tr '\t' ' '; }
last() { "$bin" --root "$1" --since "$id" | tail -1 | cut -f5; }
need() { "$bin" --root "$1" --need --since "$id" > /dev/null 2>&1; echo $?; }
again() { rm -rf "$new"; cp -a "$old" "$new"; }
id=$(state "$old"); again
check state_id "$(grep -cE '^[0-9a-f]{16}$' <<< "$id")" 1
check copy_is_the_same "$(state "$new") $(last "$new" | grep -o '^same;') $(need "$new")" "$id same; 0"
# Podman's place to mount its own on. One that says something is told.
install -m 700 /dev/null "$new/etc/hosts"; check empty_hosts "$(state "$new")" "$id"
echo '127.0.0.1 a' > "$new/etc/hosts"; check hosts "$(since "$new")" "added /etc/hosts - says where names of machines lead: 1 lines"
again; cp "$bin" "$new/usr/local/bin/mytool"; echo 'export FOO=hunter2' >> "$new/root/.bashrc"; sed -i 's/^Version: .*/Version: 9.99/' "$new/var/lib/dpkg/status"
mkdir "$new/etc/systemd/system/multi-user.target.wants"; printf '[Service]\nExecStart=/usr/local/bin/mytool --key hunter2\n' > "$new/etc/systemd/system/agent.service"
ln -s /etc/systemd/system/agent.service "$new/etc/systemd/system/multi-user.target.wants/"
five="added /etc/systemd/system/agent.service - a unit: a link to it in a .wants directory says whether it starts by itself
added /etc/systemd/system/multi-user.target.wants/agent.service - starts by itself, with multi-user.target
added /usr/local/bin/mytool - -
changed - 9.99 was 1.2-3
changed /root/.bashrc - read when a shell starts: 2 lines, was 1"
check five_changes "$(since "$new" | LC_ALL=C sort)" "$five"
check changes_need "$(need "$new")" 1
check no_text_kept "$(grep -rl hunter2 "$tmp/cache" | wc -l)" 0
# The other way round, from the one to the other, with the state of the second.
check backwards "$(id=$(state "$new"); since "$old" | cut -d' ' -f1 | sort | uniq -c | tr -s ' \n' ' ')" " 2 changed 3 removed "
again; f=usr/local/bin/mine; printf 'hunter2 two' > "$new/$f"; touch -r "$old/$f" "$new/$f"
check same_size_and_date "$(since "$new")" "changed /$f - its content differs"
chmod 4755 "$new/$f"; check mode "$(since "$new" | grep -o 'its.*0755')" "its content differs; mode 4755, was 0755"
again; sed -i 's/10.9.7/11.21.3/' "$new/$npm/package.json"
check upgraded_by_npm "$(since "$new")" "changed /usr/bin/npm - a link to /$npm/bin/npm-cli.js; npm package npm 11.21.3, was npm package npm 10.9.7"
# Nothing there is written, and nothing beside the states kept for whoever asks.
seen() { find "$old" -printf '%p %C@\n' | sort | cksum; }
r=$old; before=$(seen); touch "$tmp/mark"; asked="$(outside --state; outside --since "$id")"
check states_stay_in "$(grep -vF "\"$tmp/cache/" <<< "$asked") $(grep -c RESOLVE_IN_ROOT "$tmp/trace" | grep -vc '^0$')" " 1"
check states_write_nothing_there "$(seen) $(ls "$tmp/cache/lsinstalled")" "$before states"
# The two kinds, and an id of which the state is not here: by its digits alone it is never the same.
stamps=$(HOME=$tmp "$bin" --state | tail -1 | cut -f4)
check stamps_asked_with_root "$(says --root "$old" --since "$stamps")" \
    "$(printf "lsinstalled: that state was taken without --root: ask without it, or take one with lsinstalled --root '%s' --state\n2" "$old")"
check content_asked_without "$(says --since "$id")" "$(printf 'lsinstalled: that state was taken with --root: ask with lsinstalled --root DIR --since ID\n2')"
check not_by_its_digits "$(XDG_CACHE_HOME=$tmp/none says --root "$old" --since "$id")" \
    "$(printf "lsinstalled: no such state is kept here: take one with lsinstalled --root '%s' --state\n2" "$old")"
# From another machine.
mkdir -p "$tmp/there/lsinstalled/states"; cp "$tmp/cache/lsinstalled/states/$id" "$tmp/there/lsinstalled/states/"
check copied_state "$(XDG_CACHE_HOME=$tmp/there need "$old")" 0
again; for i in $(seq 101); do tool "$new/usr/local/bin/t$i"; done
check offered_since "$(last "$new" | grep -o 'see .*')" "see lsinstalled --root $new --since $id --all"
# More than is kept, a program without end, one with many names, and one that cannot be read.
again; mkdir "$new/etc/profile.d"; long=$(printf 'x%.0s' $(seq 150)); (cd "$new/etc/profile.d" && seq -f "$long%g.sh" 6000 | xargs touch)
check too_large "$(state "$new" 5 | grep -o 'not kept: .*') $(find "$tmp/cache/lsinstalled/states" -size +999k | wc -l)" "not kept: it takes more than 1 MB 0"
check too_large_is_not_known "$(id=$(state "$new") need "$new")" 2
again; truncate -s 1T "$new/$f"; check endless "$(state "$new" 4,5)" "-	not known: /$f could not be read"
again; truncate -s 200M "$new/$f"; for i in $(seq 200); do ln -s mine "$new/usr/local/bin/n$i"; done
check read_once "$(state "$new" | grep -cE '^[0-9a-f]{16}$')" 1
if [ "$(id -u)" != 0 ]; then
    again; chmod 111 "$new/$f"; id=$(state "$new"); check unread_state "$("$bin" --root "$new" --state --need > /dev/null; echo $?)" 0; chmod 755 "$new/$f"; printf 'hunter2 two' > "$new/$f"; chmod 111 "$new/$f"
    check unread_is_not_the_same "$(last "$new" | grep -o '^no change seen;\|; 1 files.*') $(need "$new")" "no change seen;
; 1 files or directories this user cannot read: what they hold is not compared 1"
    # What is behind a door closed to this user, and what changes there: never the same.
    blind() { # NAME CHANGE CLOSED: the state before and after CHANGE, with CLOSED closed in both
        chmod 000 "$new/$3"; id=$(state "$new"); chmod 755 "$new/$3"; (cd "$new" && eval "$2"); chmod 000 "$new/$3"
        check "blind_$1" "$(last "$new" | grep -oE '^(same|no change seen);|; [1-9] files or dir' | tr '\n' ' ')$(need "$new")" "no change seen; ; 1 files or dir 1"; chmod 755 "$new/$3"
    }
    again; mkdir -p "$new/opt/x"; tool "$new/opt/x/evil"; ln -s /opt/x/evil "$new/usr/local/bin/evil"; blind link "echo two >> opt/x/evil" opt/x
    again; mkdir -p "$new/opt/x"; mv "$new/root/.bashrc" "$new/opt/x/rc"; ln -s /opt/x/rc "$new/root/.bashrc"; blind start "echo two >> opt/x/rc" opt/x
    again; echo 'a:x:1:1::/:/bin/sh' > "$new/etc/passwd"; blind account "echo b::0:0::/:/bin/sh >> etc/passwd" etc/passwd
    again; mkdir -p "$new/etc/systemd/system/a.wants"; ln -s /x "$new/etc/systemd/system/a.wants/b.service"
    chmod 444 "$new/etc/systemd/system/a.wants"; id=$(state "$new"); check blind_unit "$(need "$new")" 1; chmod 755 "$new/etc/systemd/system/a.wants"
    again; blind origin "sed -i 's/10.9.7/11.21.3/' $npm/package.json" "$npm/package.json"
fi
# Names that are not text: neither one like another, nor one that hides what is in it.
again; mkdir -p "$new/etc/profile.d"; odd=$'\xff' mark=$'\xef\xbf\xbd'; echo one > "$new/etc/profile.d/$odd.sh"; id=$(state "$new"); echo two > "$new/etc/profile.d/$odd.sh"
check odd_name "$(last "$new" | grep -o '^[a-z ]*;') $(need "$new")" "no change seen; 1"
again; tool "$new/usr/local/bin/$mark"; id=$(state "$new"); cp -p "$new/usr/local/bin/$mark" "$new/usr/local/bin/$odd"
check odd_twin "$(since "$new" | cut -d' ' -f1) $(need "$new")" "added 1"
again; mkdir -p "$new/etc/profile.d"; echo one > "$new/etc/profile.d/$mark.sh"; id=$(state "$new"); check named_as_the_mark "$(last "$new" | grep -o '^same;')" "same;"
cp "$new/etc/profile.d/$mark.sh" "$new/etc/profile.d/$odd.sh"; check odd_twin_that_starts "$(since "$new" | cut -d' ' -f1) $(need "$new")" "added 1"
# A version with a zero in it is told as one without, and is the same the second time.
again; printf '{"name":"npm","version":"1\\u0000y"}' > "$new/$npm/package.json"; id=$(state "$new"); check zero "$(state "$new" 5 | grep -c 'not kept') $(last "$new" | grep -o '^same;')" "0 same;"

# This system as another one, against itself with the same environment.
P=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
mapfile -t names < <(PATH=$P "$bin" --all | awk -F'\t' '$1 == "cmd" && !($2 in seen) { seen[$2]; print $2 }' | awk 'NR % 9 == 0' | head -300)
check itself "$("$bin" --root / "${names[@]}" bash coreutils zlib | cksum)" \
    "$(env -i LC_ALL=C HOME=/root XDG_CACHE_HOME="$tmp/cache" PATH=$P "$bin" "${names[@]}" bash coreutils zlib | cksum)"
# A sandbox that does not let the call through, or a kernel without it, is told and is no empty answer.
for e in ENOSYS EPERM; do
    check "without_openat2_$e" "$(strace -qq -o /dev/null -e inject=openat2:error=$e "$bin" --root "$r" tool 2>&1; echo $?)" \
        "$(printf 'lsinstalled: --root needs openat2, which this kernel (before Linux 5.6) or a sandbox does not allow\n2')"
done
[ $fails = 0 ] && echo "root: all passed" || echo "root: $fails failed"
exit $((fails > 0))
