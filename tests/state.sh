#!/bin/bash
# --state and --since on directories made for it: what they tell, what they must not miss, and when they must not give a name.
# What packages come and go is tested on made-up databases in src/pkg/tests*. Usage: tests/state.sh [binary]
set -uo pipefail
bin=$(realpath "${1:-target/release/lsinstalled}") fails=0
check() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: got '$2', want '$3'"; fails=$((fails + 1)); fi; }
tmp=$(mktemp -d); trap 'chmod -R u+rwx "$tmp"; rm -rf "$tmp"' EXIT
mkdir "$tmp"/{a,b,v1,v2}; fpath=$tmp/a:$tmp/b
s() { printf '#!/bin/sh\n%s\n' "${2-}" > "$tmp/$1"; chmod 755 "$tmp/$1"; }
# The answer without its header, times and temporary directory; and only the id, or only what is not the last line.
said() { PATH=$fpath HOME=${home-$tmp/home} XDG_CACHE_HOME="$tmp/cache" "$bin" "$@" | tail -n +2 | sed "s#$tmp##g;s/last changed [0-9TZ:-]*/changed at/"; }
state() { said --state | cut -f4; }
rows() { said "$@" | sed '$d' | cut -f1,2,5; }
last() { said "$@" | tail -1 | cut -f5; }
need() { PATH=$fpath HOME=${home-$tmp/home} XDG_CACHE_HOME="$tmp/cache" "$bin" --need "$@" > /dev/null 2>&1; echo $?; }

s a/kept; s a/hides; s b/hides; s a/gone; s a/closed; s b/written
id=$(state)
check header "$(PATH=$fpath HOME=${home-$tmp/home} XDG_CACHE_HOME="$tmp/cache" "$bin" --state | cut -f1-3)" "kind	path	package
state	-	-"
check id "$(echo "$id" | grep -cE '^[0-9a-f]{16}$')" 1
ln -s a "$tmp/link"
check any_order_and_spelling "$(state) $(fpath=$tmp/b/:$tmp//link:$tmp/a:$tmp/b state)" "$id $id"
check same "$(said --since "$id" | cut -f1,4,5 | cut -d';' -f1) $(need --since "$id")" "state	$id	same 0"

check same_in_any_order "$(fpath=$tmp/b:$tmp/a need --since "$id")" 0
s v1/tool; check of_no_working_directory "$(cd "$tmp" && fpath=$fpath:v1 state)" "$id"

s a/fresh; ln -s a "$tmp/z"; echo '#' >> "$tmp/b/written"; rm "$tmp/a/gone"; chmod 644 "$tmp/a/closed"; chmod 4755 "$tmp/a/hides"
check changes "$(rows --since "$id")" "added	/a/fresh	changed at
changed	/a/hides	changed at; marked to run as user $(id -u), which the kernel does not do for a script; hides /b/hides
changed	/b/written	changed at
removed	/a/closed	there, but no program this user can run
removed	/a/gone	-"
check changes_need "$(need --since "$id")" 1
check json "$(PATH=$fpath HOME=${home-$tmp/home} XDG_CACHE_HOME="$tmp/cache" "$bin" --since "$id" --json | grep -c '^{"kind":"[a-z]*","path":')" 6
check directories_are_the_states "$(fpath=/nope rows --since "$id" | wc -l) $(fpath=/nope last --since "$id" | grep -c 'other directories now')" "5 1"
check does_not_hide_itself "$(fpath=$tmp/z:$fpath rows --since "$id" | grep -c 'fresh.*hid')" 0

# A link nobody brought is told, and where it leads; a program of a package behind it changes with its package.
sh=$(command -v sh) ls=$(command -v ls); id=$(state); ln -s "$ls" "$tmp/a/zlink"; ln -s "$tmp/b/hides" "$tmp/b/own"
check link_added "$(rows --since "$id" | cut -f1,2)" "added	/a/zlink
added	/b/own"
packaged=$("$bin" "$ls" | awk -F'\t' 'NR == 2 { print $4 != "-" }')
check link_to_a_packages "$(last --state | grep -c ' and 1 links of no package')" "$packaged"
id=$(state); ln -sfn "$sh" "$tmp/a/zlink"; ln -sfn "$tmp/a/kept" "$tmp/b/own"
check link_changed "$(rows --since "$id" | cut -d';' -f1)" "changed	/a/zlink	a link to $(realpath "$sh"), was a link to $(realpath "$ls")
changed	/b/own	a link to /a/kept, was a link to /b/hides"
ln -s v1 "$tmp/current"; s v1/tool; s v2/tool; id=$(fpath=$fpath:$tmp/current state); ln -sfn v2 "$tmp/current"
check directory_retargeted "$(fpath=$fpath:$tmp/current need --since "$id") $(fpath=$fpath:$tmp/current last --since "$id" | grep -c '^same')" "1 0"

# A directory that becomes a link to another one: nothing in that one changed.
mkdir "$tmp"/{m1,m2,m3}; s m2/stays; s m3/goes; id=$(fpath=$tmp/m1:$tmp/m2:$tmp/m3 state); rmdir "$tmp/m1"; ln -s m2 "$tmp/m1"
check directory_becomes_link "$(fpath=$tmp/m1:$tmp/m2:$tmp/m3 rows --since "$id")" ""
mv "$tmp/m3/goes" "$tmp/m2/"; rmdir "$tmp/m3"; ln -s m2 "$tmp/m3"
check directories_merged "$(fpath=$tmp/m2:$tmp/m3 rows --since "$id" | grep -v ^added)" "removed	/m3/goes	still there: its directory leads to another one now"

# What an installer leaves beside programs. The home directory is the state's, whoever asks later.
mkdir -p "$tmp/home/.config/systemd/user/default.target.wants"; echo "alias a=b" > "$tmp/home/.bashrc"; id=$(state)
check starts_same "$(cp "$tmp/home/.bashrc" "$tmp/x" && mv "$tmp/x" "$tmp/home/.bashrc"; need --since "$id")" 0
ln -s /etc/passwd "$tmp/home/.config/systemd/user/default.target.wants/zz.service"
echo ". nvm.sh" >> "$tmp/home/.bashrc"
check starts "$(rows --since "$id")" "added	/home/.config/systemd/user/default.target.wants/zz.service	starts by itself, with default.target
changed	/home/.bashrc	read when a shell starts: 2 lines, was 1"
check starts_need "$(need --since "$id")" 1
mkdir -p "$tmp/home/.claude"; f=$tmp/home/.claude/settings.json; echo '{"model":"a","env":{"KEY":"hunter2"}}' > "$f"; id=$(state)
echo '{"model":"b","env":{"KEY":"hunter2"},"hooks":{"SessionStart":[{"command":"hunter2"}]}}' > "$f"
check agent_part "$(rows --since "$id" | cut -f3 | cut -d\; -f2-)" " new in it: hooks.SessionStart; changed in it: model"
check agent_text "$(grep -rc hunter2 "$tmp/cache" | grep -vc ':0$')" 0
mkdir "$tmp/other"; id=$(state)
check another_home "$(home=$tmp/other need --since "$id") $(home=$tmp/other last --since "$id" | grep -c 'HOME is another one now')" "1 1"
check no_home "$(home='' need --since "$(home='' state)")" 0

# What was asked about before is no part of a state: a library's directory is indexed from then on.
lib=$(find /usr/lib -mindepth 2 -maxdepth 2 -type f -perm -111 -not -path '*/bin/*' 2> /dev/null | sort | while read -r f; do
    [ "$(XDG_CACHE_HOME=$tmp/other "$bin" "$f" | awk -F'\t' 'NR == 2 { print $4 }')" != - ] && echo "$f" && break; done)
if [ -n "$lib" ]; then
    ln -s "$lib" "$tmp/a/tolib"; id=$(state); PATH=$fpath XDG_CACHE_HOME=$tmp/cache "$bin" "$lib" > /dev/null
    check asked_before "$(need --since "$id")" 0
else
    echo "skipped asked_before: no package has a program there"
fi

if [ "$(id -u)" != 0 ]; then
    id=$(state)
    for mode in 311 444; do
        chmod $mode "$tmp/b"
        check "shut_$mode" "$(rows --since "$id") $(last --since "$id" | grep -c '1 directories of PATH this user cannot list')" \
            "changed	/b	this user cannot list it any more 1"
        chmod 755 "$tmp/b"
    done
    mkdir -p "$tmp/par/d"; s par/d/tool; chmod 0 "$tmp/par"; id=$(fpath=$tmp/par//d/ state); chmod 755 "$tmp/par"
    check opened "$(fpath=$tmp/par/d rows --since "$id")" "changed	/par/d	this user can list it now"
fi

# Entries that lead nowhere are of no matter, and are one however they are written.
ln -s loop "$tmp/loop"; long=$tmp/$(printf 'x%.0s' $(seq 300))
check nowhere "$(fpath=$fpath:$tmp/loop:$long:relative state | grep -cE '^[0-9a-f]{16}$')" 1
check nowhere_spelled "$(for d in /nope /nope/ //nope /./nope; do fpath=$fpath:$d state; done | sort -u | wc -l)" 1

# States are kept while they are used, whatever the dates of the others say; and only ours are thrown away.
kept=$tmp/cache/lsinstalled/states; id=$(state); echo mine > "$kept/notes"
for i in $(seq 100); do printf x > "$kept/$(printf '%016x' "$i")"; done; : > "$kept/0123456789abcdef.tmp1.2"
touch -d @946684800 "$kept/0123456789abcdef.tmp1.2"; touch -d 2100-01-01 "$kept"/00000000000000[0-9]*; s a/fresh again; new=$(state)
check not_too_many "$(find "$kept" -type f | wc -l) $(cat "$kept/notes") $(find "$kept" -name '*.tmp*' | wc -l)" "65 mine 0"
check newest_stays "$(need --since "$new")" 0
touch -d 2020-01-01 "$kept"/*; touch -d @946684800 "$kept/$new"; s a/fresh more; rows --since "$new" > /dev/null
check asked_for_stays "$(find "$kept/$new" -newermt 2001-01-01 | wc -l)" 1
printf 'lsinstalled-state 1\np\0zlib\0001\0' > "$kept/00000000000000ff"
check damaged "$(need --since 00000000000000ff)" 2
check not_kept "$(XDG_CACHE_HOME=/proc "$bin" --state | tail -1 | grep -c 'not kept: ')" 1
check unknown "$(PATH=$fpath HOME=${home-$tmp/home} XDG_CACHE_HOME="$tmp/cache" "$bin" --since 0123456789abcdef 2>&1; echo $?)" \
    "lsinstalled: no such state is kept here: take one with --state
2"
# shellcheck disable=SC2086 # Several words each.
check usage "$(for a in "--since" "--since ../../x" "--since $id x" "--state sh" "--state --all" "--state --audit" "--state --deep" \
    "--state --since $id" "--since $id --since $id"; do "$bin" $a > /dev/null 2>&1; echo $?; done | tr '\n' ' ')" "2 2 2 2 2 2 2 2 2 "

# Many removed at once do not read the databases once each.
for i in $(seq 300); do s "b/many$i"; done; id=$(state); chmod 644 "$tmp"/b/many*; rm "$tmp/cache/lsinstalled/pkgs"
SECONDS=0; PATH=$fpath XDG_CACHE_HOME=$tmp/cache "$bin" --since "$id" > /dev/null; check many_removed "$((SECONDS < 4))" 1
echo; if [ $fails = 0 ]; then echo "state: all passed"; else echo "state: $fails failed"; exit 1; fi
