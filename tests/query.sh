#!/bin/bash
# lsinstalled's command line, as agents and scripts meet it: exit codes, help, and what happens when the reader stops
# early or stdout is closed. No display needed. Usage: tests/query.sh [binary]
set -uo pipefail
bin=${1:-target/release/lsinstalled} fails=0
check() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: got '$2', want '$3'"; fails=$((fails + 1)); fi; }

"$bin" sh > /dev/null; check found $? 0
"$bin" zzqq-no-such-thing > /dev/null; check nothing $? 1
"$bin" --bogus 2> /dev/null; check unknown_option $? 2
check unknown_option_says "$("$bin" --bogus 2>&1)" "lsinstalled: unknown option --bogus (lsinstalled --help)"
"$bin" --help | grep -q '^usage: lsinstalled'; check help "${PIPESTATUS[0]}" 0
check help_in_english "$(LANG=es_PE.UTF-8 "$bin" --help | head -1)" "usage: lsinstalled [-a] [--json] [--] [words...]"
check dash_dash "$("$bin" -- --bogus 2>&1 > /dev/null)" ""
check header "$("$bin" sh | head -1)" "exact	kind	name	path	package	version	id"
check says_no_match "$("$bin" zzqq-no-such-thing)" "# no match: zzqq-no-such-thing"
# A reader that stops early ends lsinstalled by SIGPIPE, quietly, as with any Unix tool.
err=$("$bin" -a "" 2>&1 > >(head -c1 > /dev/null)); check sigpipe_quiet "$err" ""
"$bin" -a "" | head -1 > /dev/null; check sigpipe_status "${PIPESTATUS[0]}" 141
# The same when the parent ignores SIGPIPE, as GitHub's runner does: lsinstalled inherits that, having skipped std's entry.
err=$(trap '' PIPE; "$bin" -a "" 2>&1 > >(head -c1 > /dev/null)); check sigpipe_ignored_quiet "$err" ""
st=$(trap '' PIPE; "$bin" -a "" | head -1 > /dev/null; echo "${PIPESTATUS[0]}"); check sigpipe_ignored_status "$st" 141
# A package name finds its programs (findutils has find on Arch and Debian), at most 20 lines.
check by_package "$("$bin" findutils | cut -f1,3 | grep -cx '1	find')" 1
check package_cap "$("$bin" coreutils | grep -vc '^#')" 21
# A fake PATH: two runnable copies of one name, and a file this user cannot run.
tmp=$(mktemp -d) && mkdir "$tmp/a" "$tmp/b" "$tmp/cache"
printf '#!/bin/sh\n' | tee "$tmp/a/zzlsinstalled" "$tmp/b/zzlsinstalled" "$tmp/b/zzdenied" "$tmp/b/zzdeniedx" > /dev/null
chmod 755 "$tmp/a/zzlsinstalled" "$tmp/b/zzlsinstalled" "$tmp/b/zzdeniedx" && chmod 600 "$tmp/b/zzdenied"
fake() { PATH="$tmp/a:$tmp/b" XDG_CACHE_HOME="$tmp/cache" XDG_DATA_DIRS="$tmp" XDG_DATA_HOME="$tmp" "$bin" "$@"; }
check shadowed "$(fake zzlsinstalled | cut -f1-4 | tail -n +2 | tr '\t\n' ' ')" \
    "1 cmd zzlsinstalled $tmp/a/zzlsinstalled 1 shadowed zzlsinstalled $tmp/b/zzlsinstalled "
check noexec "$(fake zzdenied | cut -f2,4 | sed -n 2p)" "noexec	$tmp/b/zzdenied"
fake zzdenied > /dev/null; check noexec_status $? 1
check partial "$(fake zz | cut -f1,3 | tail -n +3 | tr '\t\n' ' ')" "0 zzdeniedx 0 zzlsinstalled "
check says_partial "$(fake zz | head -1)" '# nothing is named "zz"; partial matches:'
check says_partial_hidden "$(fake zzdenied | tail -1)" "# 1 partial matches not shown: lsinstalled -a zzdenied"
check noexec_drops_partial "$(fake zzdenied | grep -c zzdeniedx)" 0
rm -rf "$tmp"
# Closed stdin and stdout: /dev/null takes their place, no write lands on another file.
( exec 0<&- 1>&-; "$bin" sh ); check closed_stdio $? 0

if [ "$fails" != 0 ]; then echo "query: $fails failed"; exit 1; fi
echo "query: all passed"
