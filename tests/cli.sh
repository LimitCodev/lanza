#!/bin/bash
# The command line of lsinstalled, as agents and scripts meet it: answers, exit codes, help, and what happens when the
# reader stops early or stdout is closed. No display needed. Usage: tests/cli.sh [binary]
set -uo pipefail
bin=$(realpath "${1:-target/release/lsinstalled}") fails=0
check() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: got '$2', want '$3'"; fails=$((fails + 1)); fi; }
# Exit status of a call, output dropped.
status() { "$@" > /dev/null 2>&1; echo $?; }

none=zzqq-no-such-thing header="query	kind	path	package	version	note"
check found "$(status "$bin" sh)" 0
check missing_is_an_answer "$(status "$bin" $none)" 0
check missing "$("$bin" $none)" "$header
$none	missing	-	-	-	-"
check need "$(status "$bin" --need sh)" 0
check need_missing "$(status "$bin" --need sh $none)" 1
check order "$("$bin" ls $none sh | cut -f1,2 | tail -n +2 | tr '\t\n' ' ')" "ls cmd $none missing sh cmd "
check no_names "$("$bin" 2>&1; echo $?)" "lsinstalled: no names given: lsinstalled NAME..., or lsinstalled --search WORDS... (see --help)
2"
check empty_name "$(status "$bin" "")" 2
check all_with_names "$(status "$bin" --all sh)" 2
check need_with_search "$(status "$bin" --need --search sh)" 2
# Each one that the help tells of, and no other.
options=$("$bin" --bogus 2>&1 | sed 's/.*there are //; s/)$//')
check options "$(tr ' ' '\n' <<< "$options" | sort | tr '\n' ' ')" "$("$bin" --help | grep -oE -- '--[a-z]+' | sort -u | tr '\n' ' ')"
check unknown_option "$("$bin" --bogus 2>&1; echo $?)" "lsinstalled: unknown option --bogus (there are $options)
2"
check dash_dash "$("$bin" -- --bogus | cut -f1,2 | tail -1)" "--bogus	missing"
check not_utf8 "$("$bin" sh $'a\xff' 2>&1; echo $?)" "lsinstalled: argument 2 is not valid UTF-8: a�
2"
check nth_after_a_value "$("$bin" --root / sh '' 2>&1)" "lsinstalled: argument 4 is an empty name (see --help)"
note() { "$bin" "$1" | tail -1 | cut -f2,6; }
check with_architecture "$(note $none:amd64) $(note $none.x86_64)" "missing	names are asked without an architecture, and the answer does not tell which it is: lsinstalled $none missing	names are asked without an architecture, and the answer does not tell which it is: lsinstalled $none"
check with_repository "$(note "extra/$none") $(note "nosuch/$none")" "missing	asked as a file; a package is asked by its name alone: lsinstalled $none missing	-"
check help_in_english "$(LANG=es_PE.UTF-8 "$bin" --help | head -1 | cut -d' ' -f1-3)" "usage: lsinstalled NAME..."
check version "$("$bin" --version | cut -d' ' -f1)" lsinstalled
check search "$("$bin" --search sh | head -1)" "kind	name	path	package	version	id"
check search_cap "$("$bin" --search s | grep -vc '^#')" 21
check search_nothing "$("$bin" --search $none; echo $?)" "kind	name	path	package	version	id
# no match: $none (packages are not searched: ask for one by its name)
1"
# A reader that stops early ends lsinstalled by SIGPIPE, quietly, as with any Unix tool.
err=$("$bin" --all 2>&1 > >(head -c1 > /dev/null)); check sigpipe_quiet "$err" ""
"$bin" --all | head -1 > /dev/null; check sigpipe_status "${PIPESTATUS[0]}" 141
# The same when the parent ignores SIGPIPE, as GitHub's runner does: that is inherited, std's entry being skipped.
err=$(trap '' PIPE; "$bin" --all 2>&1 > >(head -c1 > /dev/null)); check sigpipe_ignored_quiet "$err" ""
st=$(trap '' PIPE; "$bin" --all | head -1 > /dev/null; echo "${PIPESTATUS[0]}"); check sigpipe_ignored_status "$st" 141
# A package that brings several programs, none of its own name (findutils has find on Arch and Debian).
check by_package "$("$bin" findutils | tail -1 | cut -f2-4)" "pkg	-	findutils"
check package_programs "$("$bin" findutils | tail -1 | cut -f6 | grep -cw find)" 1

# Of a package whose program has its name, that name must start it: findutils has none of its own.
need_off() { PATH=/nosuch "$bin" --need "$1" > /dev/null; echo $?; }
check need_a_package_not_on_path "$(need_off bash) $(need_off findutils)" "1 0"

# A fake PATH: two copies of one name, a directory listed twice under two names, a file this user cannot run, an app.
tmp=$(mktemp -d) && mkdir "$tmp/a" "$tmp/b" "$tmp/applications" && ln -s a "$tmp/link"
printf '#!/bin/sh\ntouch "%s/ran"\n' "$tmp" | tee "$tmp"/{a/zzp,b/zzp,b/zzdenied,b/zzdeniedx,b/ZZCase} > /dev/null
chmod 755 "$tmp"/{a/zzp,b/zzp,b/zzdeniedx,b/ZZCase} && chmod 600 "$tmp/b/zzdenied"
app() { printf '[Desktop Entry]\nType=Application\nName=%s\nExec=%s\n' "$2" "$3" > "$tmp/applications/$1.desktop"; }
app ok "Zz Café" "zzp %U"; app gone "Zz Gone" zz-gone
asis() { PATH=$fpath XDG_CACHE_HOME="$tmp/cache" XDG_DATA_DIRS="$tmp" XDG_DATA_HOME="$tmp" "$limit" "${patience:-10}" "$bin" "$@"; }
limit=$(command -v timeout) fpath=$tmp/a:$tmp/link:$tmp/b
# The answer without what every program here says of its package: that is checked once.
nobody="no system package has it"
fake() { asis "$@" | sed "s#; $nobody\$##;s#	$nobody\$#	-#"; }
row() { fake "$@" | tail -1 | cut -f2,3,6 | sed "s#$tmp##g"; }
check nobodys "$(asis "$tmp/b/zzp" zzp /usr/bin/env $none | tail -n +2 | cut -f6 | sed "s#$tmp##")" "$nobody
also /b/zzp (shadowed); $nobody
-
-"
check shadowed "$(row zzp)" "cmd	/a/zzp	also /b/zzp (shadowed)"
printf '#!/bin/sh\n# why\nexec "%sHOME/b/zzp" -x\n' '$' > "$tmp/b/zzwrap"; printf '#!/bin/sh\nexec %s/gone -x\n' "$tmp" > "$tmp/b/zzlost"
chmod 755 "$tmp"/b/{zzwrap,zzlost}
check wrapper "$(HOME=$tmp row zzwrap)" "cmd	/b/zzwrap	a script that ends in exec /b/zzp"
check wrapper_of_nothing "$(row zzlost)" "cmd	/b/zzlost	a script that ends in exec /gone, which is not there"
check noexec "$(row zzdenied)" "noexec	/b/zzdenied	there, but not executable: mode 0600"
check noexec_fails_need "$(status fake --need zzdenied)" 1
check other_case "$(row zzcase)" "cmd	/b/ZZCase	runs as ZZCase"
check file "$(row "$tmp/b/zzp")" "cmd	/b/zzp	-"
check file_missing "$(row "$tmp/nope/zzp")" "missing	-	-"
check directory "$(row "$tmp/b")" "missing	-	-"
printf '[Desktop Entry]\nType=Application\nName=Zz Pad\nGenericName=Zzwriter\nKeywords=zzkey;\nExec=zzp\n' \
    > "$tmp/applications/pad.desktop"
by() { fake --search "$@" | cut -f2 | tail -n +2 | tr '\n' ' '; }
# Twice, the second from the cache: each word may be in the name, the generic name or the keywords.
sleep 0.1; for from in files cache; do check "app_by_any_text_$from" "$(by ZZKEY pad)$(by zzwriter)" "Zz Pad Zz Pad "; done
check app "$(row "zz cafe")" "app	/a/zzp	desktop id ok.desktop"
check app_gone "$(row "Zz Gone")" "app	-	desktop id gone.desktop; its program is not there: zz-gone"
check app_gone_fails_need "$(status fake --need "Zz Gone")" 1
check partial "$(row zzde)" "missing	-	partial matches: zzdeniedx"
check two_not_found "$(fake zzcase zzde | cut -f1,2,6 | tail -n +2)" "zzcase	cmd	runs as ZZCase
zzde	missing	partial matches: zzdeniedx"
check partial_search "$(fake --search zzde | cut -f2 | tail -n +2 | tr '\n' ' ')" "zzdeniedx "
app env "Zz Env" "env A=1 zzp %U"
check app_env "$(row "Zz Env")" "app	/a/zzp	desktop id env.desktop"
# Changes a cache could miss: a directory whose mtime is put back, as tar and rsync do, and one that could not be read.
mkdir "$tmp/c" && cp "$tmp/a/zzp" "$tmp/c/zzhidden" && chmod 311 "$tmp/c" && touch -d @946684800 "$tmp/b"
fpath=$fpath:$tmp/c; sleep 0.05
fake --search zznew > /dev/null; check cached "$(ls "$tmp/cache/lsinstalled/cmds")" "$tmp/cache/lsinstalled/cmds"
cp "$tmp/a/zzp" "$tmp/b/zznew" && touch -d @946684800 "$tmp/b"; sleep 0.05
check mtime_put_back "$(fake --search zznew | tail -1 | cut -f2)" zznew
chmod 755 "$tmp/c"
check unreadable_then_readable "$(fake --search zzhidden | tail -1 | cut -f2)" zzhidden
fpath=$'/\xff':$fpath; check path_not_utf8 "$(row zzp)" "cmd	/a/zzp	also /b/zzp (shadowed)"
ln -s ../gone/zz "$tmp/b/zzdangling"
check dangling "$(row zzdangling)" "missing	-	/b/zzdangling is a link to ../gone/zz, which is not there"
ln -s . "$tmp/b/zz-no-dir"; ln -s zz-itself "$tmp/b/zz-itself"
check not_dangling "$(row zz-no-dir) $(row zz-itself)" "missing	-	- missing	-	-"
check dangling_by_path "$(row "$tmp/b/zzdangling")" "missing	-	/b/zzdangling is a link to ../gone/zz, which is not there"
# There, but where a shell that read no startup file does not look: the newest version first, no copy twice.
home=$tmp/home; at() { install -Dm755 "$tmp/a/zzp" "$home/$1"; }
for v in v9.11.0 v22.3.0 v22.10.1 v8.0.0 v7.0.0; do at ".nvm/versions/node/$v/bin/zznode"; done
at .cargo/bin/zzcargo; at rust/bin/zzcargo; at .rbenv/versions/3.3.0/bin/zzp; at .local/bin/zzdenied2; chmod 644 "$home/.local/bin/zzdenied2"
ln -s zzcargo "$home/.cargo/bin/zzsame"; at bin/zzdeni
off() { HOME=${h-$home} CARGO_HOME=$home/rust fake "$@" | tail -1 | cut -f2,3,6 | sed "s#$tmp/home##g"; }
n=/.nvm/versions/node
check off_path "$(off zznode)" \
    "missing	-	there, but not on PATH: $n/v22.10.1/bin/zznode, $n/v22.3.0/bin/zznode, $n/v9.11.0/bin/zznode, +2 more"
check off_path_named_by_the_environment "$(off zzcargo)" \
    "missing	-	there, but not on PATH: /rust/bin/zzcargo, /.cargo/bin/zzcargo"
check off_path_fails_need "$(HOME=$home status fake --need zznode)" 1
check off_path_says_no_more "$(off zzdeni)" "missing	-	there, but not on PATH: /bin/zzdeni"
check on_path_is_a_program "$(off zzp)" "cmd	$tmp/a/zzp	also $tmp/b/zzp (shadowed)"
check off_path_not_runnable "$(off zzdenied2)" "missing	-	-"
# What does not start is not offered as if it did, and says why; one that does goes before it, and is told beside a broken one on PATH.
two() { printf '#!%s\n' "$1" > "$2"; chmod "${3:-755}" "$2"; }
two /opt/nope/python3 "$home/.local/bin/zzsick"; two /opt/nope/python3 "$tmp/b/zztwo"; two /bin/sh "$home/.local/bin/zztwo"
two /bin/sh "$home/.local/bin/zzclosed" 010
check off_path_broken "$(off zzsick)" \
    "missing	-	there, but not on PATH, and does not run: /.local/bin/zzsick: its interpreter is not there: /opt/nope/python3"
two /bin/sh "$home/.cargo/bin/zzsick"; check off_path_the_one_that_runs "$(off zzsick)" "missing	-	there, but not on PATH: /.cargo/bin/zzsick"
check off_path_beside_a_broken_one "$(off zztwo)" \
    "noexec	$tmp/b/zztwo	there, but its interpreter is not there: /opt/nope/python3; there, but not on PATH: /.local/bin/zztwo"
[ "$(id -u)" = 0 ] || check off_path_closed "$(off zzclosed | sed 's/, owner.*//')" \
    "missing	-	there, but not on PATH, and does not run: /.local/bin/zzclosed: this user cannot run it: mode 0010"
app away "Zz Away" zzcargo
check off_path_app "$(off "zz away")" "app	-	desktop id away.desktop; its program is there, but not on PATH: /rust/bin/zzcargo, /.cargo/bin/zzcargo"
install -Dm755 "$tmp/a/zzp" "$home/.volta/bin/zzvolta"; chmod 311 "$home/.volta/bin"
mapfile -t many < <(seq -f "zznone%g" 5000)
check off_path_of_many_not_listed "$(off "${many[@]}" zzvolta | cut -f3)" "there, but not on PATH: /.volta/bin/zzvolta"
check off_path_of_many "$(off "${many[@]}" zznode | cut -f3) $(off "${many[@]}" zzcargo "${many[@]}" | cut -f3)" \
    "there, but not on PATH: $n/v22.10.1/bin/zznode, $n/v22.3.0/bin/zznode, $n/v9.11.0/bin/zznode, +2 more -"
check off_path_no_home "$(h='' off zznode) $(cd "$tmp" && h=home off zznode)" "missing	-	- missing	-	-"
# Files that never end or never answer, and names that hide something.
mkfifo "$tmp/applications/fifo.desktop" && ln -s /dev/zero "$tmp/applications/zero.desktop"
app hidden $'Zz \xe2\x80\xaeHid\xc2\x9bden' zzp
check endless_desktop_files "$(row "zz cafe")" "app	/a/zzp	desktop id ok.desktop"
check hidden_characters "$(fake --search hid | grep -c '\\u{202e}Hid\\u{9b}den')" 1
c=$tmp/cache/lsinstalled; check private_cache "$(stat -c %a "$c" "$c/cmds" | tr '\n' ' ')" "700 600 "
# Another user's word is not taken: a list others can write is made again, a FIFO in its place is not waited for.
sleep 0.05; sed -i 's/zzdeniedx/zzforged/' "$c/cmds"; chmod 622 "$c/cmds"
check writable_cache "$(fake --search zzforged | tail -1 | cut -d" " -f1-4)" "# no match: zzforged"
rm "$c/cmds" && mkfifo "$c/cmds"; check fifo_cache "$(row zzcase)" "cmd	/b/ZZCase	runs as ZZCase"
# Programs that are there with their permissions and still fail to start: the kernel's answer would be "No such file".
s() { printf '%b' "$2" > "$tmp/a/$1" && chmod 755 "$tmp/a/$1"; }
s zzgone '#!/opt/nope/python3\n'; s zzcrlf '#!/bin/sh\r\n'; s zzenv '#!/usr/bin/env zz-nope\n'; s zzplain 'echo\n'; s zzempty '#!\n'
s zzloop "#!$tmp/a/zzloop\n"; s zzvia "#!$tmp/b/zzdenied\n"; app broken "Zz Broken" zzgone
why() { fake "$@" | tail -1 | cut -f2,6 | sed "s#$tmp##g"; }
check why_interpreter "$(why zzgone)" "noexec	there, but its interpreter is not there: /opt/nope/python3"
check why_crlf "$(why zzcrlf)" "noexec	there, but its interpreter is not there: /bin/sh\r"
check why_env "$(fpath=$fpath:/usr/bin why zzenv)" "noexec	there, but its interpreter is not on PATH: zz-nope"
check why_interpreter_denied "$(why zzvia)" "noexec	there, but its interpreter does not run: /b/zzdenied"
# The kernel follows five scripts to a program and not six; env starts the count again.
d=$tmp/a; s zz1 "#!$(command -v sh)\n"; for i in 2 3 4 5 6; do s zz$i "#!$d/zz$((i - 1))\n"; done
check why_five_scripts "$(why zz5 | cut -f1) $(why zz6 | cut -f1) $("$d/zz5" && echo runs) $("$d/zz6" 2> /dev/null || echo fails)" \
    "cmd noexec runs fails"
s zzenvgone '#!/usr/bin/env zzgone\n'; s zzenvrel '#!/usr/bin/env ./zz-nope\n'
check why_env_leads_to_broken "$(fpath=$fpath:/usr/bin why zzenvgone)" \
    "noexec	there, but its interpreter does not start: /a/zzgone: its interpreter is not there: /opt/nope/python3"
check why_env_relative "$(why zzenvrel)" "cmd	-"
check why_loop "$(why zzloop)" "noexec	there, but its #! lines lead from script to script without end"
check why_app "$(why "Zz Broken")" \
    "app	desktop id broken.desktop; its program does not run: its interpreter is not there: /opt/nope/python3"
check why_fails_need "$(status fake --need zzgone) $(status fake --need "Zz Broken")" "1 1"
check no_shebang_runs_in_a_shell "$(why zzplain) $(why zzempty)" "cmd	- cmd	-"
other=aarch64 code='\xb7' magic='7f454c46.*b700'
if [ "$(uname -m)" = aarch64 ]; then other=x86_64 code='\x3e' magic='7f454c46.*3e00'; fi
{ head -c 18 "$bin"; printf '%b\0' "$code"; tail -c +21 "$bin"; } > "$tmp/a/zzother" && chmod 755 "$tmp/a/zzother"
want="noexec	there, but built for $other, not for $(uname -m)"
# Where qemu is registered, or a container hides whether it is, nothing is claimed.
if [ ! -e /proc/sys/fs/binfmt_misc/status ] || grep -qs "$magic" /proc/sys/fs/binfmt_misc/*; then want="cmd	-"; fi
check why_other_machine "$(why zzother)" "$want"
# A Flatpak: its app belongs to it and not to the flatpak command, and a runtime, which has no program, is there by name.
f=$tmp/flatpak; id=$(printf '%064d' 1)
deploy() { mkdir -p "$f/$1/$id/export" && ln -s "$id" "$f/$1/active" && printf 'appdata-version\0%s\0' "$2" > "$f/$1/$id/deploy"; }
deploy app/org.zz.App/x86_64/stable 1.2; deploy runtime/org.zz.Run/x86_64/25 3; deploy runtime/org.zz.Run/x86_64/26 4
app org.zz.App "Zz Flat" zzp; mv "$tmp/applications/org.zz.App.desktop" "$f/app/org.zz.App/x86_64/stable/$id/export/"
ln -s "$f/app/org.zz.App/x86_64/stable/active/export/org.zz.App.desktop" "$tmp/applications/"
check flatpak_app "$(fake org.zz.App | tail -1 | cut -f2-)" "pkg	-	org.zz.App	1.2	Flatpak app: flatpak run org.zz.App"
check flatpak_runtimes "$(fake org.zz.Run | tail -1 | cut -f2-)" "pkg	-	org.zz.Run	3	Flatpak runtime; also installed: 4"
# What this user cannot see is not said to be missing and no more.
mkdir "$tmp/shut"; cp "$tmp/a/zzp" "$tmp/shut/zzin"; chmod 000 "$tmp/shut"
[ "$(id -u)" = 0 ] || check closed_directory "$(row "$tmp/shut/zzin") $(fpath=$fpath:$tmp/shut row zzin)" \
    "missing	-	this user cannot look into its directory: it may be there missing	-	this user cannot look into /shut, on PATH: it may be there"
check path_with_a_slash_at_the_end "$(fpath=$tmp/a/:$tmp/a row zzp)" "cmd	/a/zzp	-"
# The shape of a path is no package where that manager keeps none: such a program would be hidden from an audit.
k=$tmp/x/Cellar/zz/1 x=$tmp/x/nix/store/ms53k7z85zlaa29firfhh81sxyr5haz3-zz-1 y=$tmp/x/flatpak/app/zz/x86_64/stable/$id
mkdir -p "$k/bin" "$x/bin" "$y/bin" "$tmp/x/snap/bin" "$tmp/x/snap/zzsnap/current/meta"
echo {} > "$k/INSTALL_RECEIPT.json"; echo > "$y/deploy"; echo "version: 1" > "$tmp/x/snap/zzsnap/current/meta/snap.yaml"
for i in "$k" "$x" "$y"; do cp "$tmp/a/zzp" "$i/bin/zzshape"; done; ln -s snap "$tmp/x/snap/bin/zzsnap"; cp "$tmp/a/zzp" "$tmp/x/snap/bin/snap"
check shape_is_no_package "$(asis {"$k","$x","$y"}/bin/zzshape "$tmp/x/snap/bin/zzsnap" | tail -n +2 | cut -f4,6 | sort | uniq -c | xargs)" "4 - $nobody"
# An app is known by its name in the user's language and by the one its file was written with.
app two "Zz Written" zzp; echo "Name[es]=Zz Traducido" >> "$tmp/applications/two.desktop"
for i in C es_PE.UTF-8; do check "app_untranslated_$i" "$(LC_ALL=$i row "zz written")" "app	/a/zzp	desktop id two.desktop"; done
check app_translated "$(LC_ALL=es_PE.UTF-8 row "zz traducido")" "app	/a/zzp	desktop id two.desktop"
# One left behind without its program hides neither one that works nor the package of that name.
app zz "Zz Twice" zzp; app aa "Zz Twice" zz-gone; app left findutils zz-gone
check app_that_works_first "$(row "zz twice")" "app	/a/zzp	desktop id zz.desktop"
check app_gone_after_the_package "$(fake findutils | tail -1 | cut -f2,4)" "pkg	findutils"
# What a note offers can be copied into a shell, whatever the name.
for i in 1 2 3 4; do s "zz;id$i" ''; s "-zzdash$i" ''; s "zz';touch ran;'x$i" ''; done
check offered_quoted "$(row 'z;id')" "missing	-	partial matches: 4, see lsinstalled --search 'z;id'"
# Run as it is offered, with lsinstalled put aside: the name comes back whole and nothing else is run.
offer=$(row "z';touch ran;'x" | sed 's/.*see //; s/; asked as.*//')
# shellcheck disable=SC2317 # The function is run by the eval.
check offered_is_one_word "$(cd "$tmp" && lsinstalled() { printf '%s,' "$@"; } && eval "$offer"; ls "$tmp/ran" 2> /dev/null)" "--search,z';touch ran;'x,"
check offered_dash "$(fake -- -zzdas | tail -1 | cut -f6)" "partial matches: 4, see lsinstalled --search -- -zzdas"
check asked_as_one "$(row "zzp zzcase")" "missing	-	asked as one name, with its spaces"
check asked_with_version "$(row "zzp>=3.10")" "missing	-	names are asked without a version: lsinstalled zzp"
check asked_with_at "$(row "zzp@3.10")" "missing	-	names are asked without a version: lsinstalled zzp"
check asked_with_scope "$(row "@zz/p")$(row "zzp@zz")" "missing	-	-missing	-	-"
for i in $(seq 25); do s "zzmany$i" ''; done
check json_says_it_is_cut "$(fake --search zzmany --json 2>&1 > /dev/null)" "lsinstalled: 5 more: add --all"
# The whole machine against its packages: a header, a last line that says how much was looked at, and a status when asked.
s zzsetuid '#!/bin/sh\n'; cp "$bin" "$tmp/a/zzsetelf"; chmod 4757 "$tmp"/a/zzset{uid,elf}
# A power of root, as setcap gives it. Whoever makes a container is root there, and only there.
cp "$bin" "$tmp/a/zzcaps"; caps=$(unshare -r python3 -c 'import os, struct, sys
os.setxattr(sys.argv[1], "security.capability", struct.pack("<5I", 0x2000001, 1 << 7 | 1 << 13, 0, 0, 0))' "$tmp/a/zzcaps" 2>&1)
time "$bin" --audit --need > "$tmp/audit"; code=$?; tail -1 "$tmp/audit"
check audit_status "$(head -1 "$tmp/audit") $(tail -1 "$tmp/audit" | cut -f1-4)" \
    "kind	path	package	version	note total	-	-	-"
doubts='^(altered|gone|unread)|read whole|at work|not read|no digest|no package database'
check audit_need "$(grep -qE "$doubts" "$tmp/audit"; echo $?)" "$((1 - code))"
odd=$(printf 'zzodd\n\377'); s "$odd" '#!/bin/sh\n'; mv "$tmp/a/$odd" "$tmp/b/$odd"
# A machine made from an image has all its files read: more than the others need.
patience=300 fake --audit --all > "$tmp/audit"
# The kernel grants it to no script, and to nothing on a mount that says so, as /tmp often is.
grants="runs as user $(id -u) whoever starts it"
findmnt -no OPTIONS -T "$tmp" | grep -qw nosuid && grants="marked to run as user $(id -u), which its mount does not allow"
check audit_unowned "$(grep zzsetelf "$tmp/audit" | cut -f1,5)" "unowned	$grants; anyone can write to it"
check audit_setuid_script "$(grep zzsetuid "$tmp/audit" | cut -f1,5)" \
    "unowned	marked to run as user $(id -u), which the kernel does not do for a script; anyone can write to it"
if [ -z "$caps" ]; then
    powers="cap_setuid,cap_net_raw" where=" in containers of user $(id -u)"
    grants="runs with $powers whoever starts it$where"
    findmnt -no OPTIONS -T "$tmp" | grep -qw nosuid && grants="marked to run with $powers$where, which its mount does not allow"
    check audit_capabilities "$(grep zzcaps "$tmp/audit" | cut -f5)" "$grants"
fi
# Where one of them is withheld the kernel does not start it. What it does is seen by starting it.
if [ -z "$caps" ] && command -v setpriv > /dev/null; then
    # shellcheck disable=SC2016
    within() { unshare -r setpriv "$@" sh -c '"$1" --version > /dev/null 2>&1; echo "$?"; "$2" "$1" | tail -n 1 | cut -f 2,6' - "$tmp/a/zzcaps" "$bin"; }
    check powers_all "$(within --nnp)" "0
cmd	$nobody"
    without="126
noexec	there, but it is marked to start with cap_net_raw, which is not allowed here; $nobody"
    findmnt -no OPTIONS -T "$tmp" | grep -qw nosuid && without="0
cmd	$nobody"
    check powers_withheld "$(within --bounding-set -net_raw)" "$without"
fi
check audit_hidden "$(grep -c "^unowned.$tmp/b/zz\(p\|odd\)" "$tmp/audit")" 2
check audit_usage "$(status "$bin" --audit sh) $(status "$bin" --deep) $(status "$bin" --audit --search a)" "2 2 2"
# A project that starts something when it is opened, and one that does not.
mkdir -p "$tmp/project/.claude" "$tmp/quiet"
echo '{"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"sh ./x.sh --key hunter2"}]}]}}' > "$tmp/project/.claude/settings.json"
check agents "$("$bin" --agents "$tmp/project" "$tmp/quiet/" | cut -f1,5)" "kind	note
hook	on SessionStart: starts sh ./x.sh, with more that is not shown
total	1 files of what was asked, not of the directories inside it"
check agents_need "$(status "$bin" --agents "$tmp/project") $(status "$bin" --agents --need "$tmp/project") $(status "$bin" --agents --need "$tmp/quiet")" "0 1 0"
check agents_usage "$(status "$bin" --agents "$tmp/nope") $(status "$bin" --agents --audit) $(status "$bin" --agents --deep)" "2 2 2"
# A file made to take hours is told to be one.
echo "{\"mcpServers\":{$(seq 40000 | sed 's/.*/"&":{"command":".\/x"}/' | paste -sd ,)}}" > "$tmp/quiet/.mcp.json"
check agents_too_much "$(timeout 20 "$bin" --agents "$tmp/quiet" | grep -c '^unread.*too much is in it')" 1
check agents_json "$("$bin" --agents --json "$tmp/project" | grep -c '^{"kind":"[a-z]*","path":')" 2
# PATH as execvp takes it: an empty entry is the current directory, and none at all the two system ones.
check path_empty_entry "$(cd "$tmp/b" && fpath=:/nope row zzp)" "cmd	./zzp	-"
check path_unset "$(env -u PATH XDG_CACHE_HOME="$tmp/cache" "$bin" sh | tail -1 | cut -f2)" cmd
app latin1 "Zz Latin" $'zzp\nComment[fr]=caf\xe9'
check desktop_file_not_utf8 "$(row "Zz Latin")" "app	/a/zzp	desktop id latin1.desktop"
check error_escaped "$("$bin" $'--\e[31m' 2>&1 | head -c 40)" 'lsinstalled: unknown option --\x1b[31m ('
(cd "$tmp/b" && env -u XDG_CACHE_HOME HOME= "$bin" sh > /dev/null); check empty_home_writes_nothing "$(ls -A "$tmp/b/.cache" 2> /dev/null)" ""
check runs_nothing "$(ls "$tmp/ran" 2> /dev/null)" ""
if command -v python3 > /dev/null; then
    json() { fake "$@" --json 2> /dev/null | python3 -c 'import json, sys; print(*(len(json.loads(l)) for l in sys.stdin))'; }
    check json "$(json zzp "Zz Gone" nope)" "6 6 6"
    check json_search "$(json --search zz | tr ' ' '\n' | sort -u | tr '\n' ' ')" "10 6 "
fi
chmod 755 "$home/.volta/bin" "$tmp/shut"; rm -rf "$tmp"
# Closed stdin and stdout: /dev/null takes their place, no write lands on another file.
( exec 0<&- 1>&-; "$bin" sh ); check closed_stdio $? 0

if [ "$fails" != 0 ]; then echo "cli: $fails failed"; exit 1; fi
echo "cli: all passed"
