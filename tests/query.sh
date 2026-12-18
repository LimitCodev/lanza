#!/bin/bash
# lanza query's command line, as agents and scripts meet it: exit codes, help, and what happens when the reader stops
# early or stdout is closed. No display needed. Usage: tests/query.sh [binary]
set -uo pipefail
bin=${1:-target/release/lanza} fails=0
check() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: got '$2', want '$3'"; fails=$((fails + 1)); fi; }

"$bin" query sh > /dev/null; check found $? 0
"$bin" query zzqq-no-such-thing > /dev/null; check nothing $? 1
"$bin" query --bogus 2> /dev/null; check unknown_option $? 2
check unknown_option_says "$("$bin" query --bogus 2>&1)" "lanza query: unknown option --bogus (lanza query --help)"
"$bin" query --help | grep -q '^usage: lanza query'; check help "${PIPESTATUS[0]}" 0
check help_in_english "$(LANG=es_PE.UTF-8 "$bin" query --help | head -1)" "usage: lanza query [-a] [--json] [--] [words...]"
check dash_dash "$("$bin" query -- --bogus 2>&1 > /dev/null)" ""
check header "$("$bin" query sh | head -1)" "exact	kind	name	path	package	version	id"
# A reader that stops early ends lanza by SIGPIPE, quietly, as with any Unix tool.
err=$("$bin" query -a "" 2>&1 > >(head -c1 > /dev/null)); check sigpipe_quiet "$err" ""
"$bin" query -a "" | head -1 > /dev/null; check sigpipe_status "${PIPESTATUS[0]}" 141
# Closed stdin and stdout: /dev/null takes their place, no write lands on another file.
( exec 0<&- 1>&-; "$bin" query sh ); check closed_stdio $? 0

if [ "$fails" != 0 ]; then echo "query: $fails failed"; exit 1; fi
echo "query: all passed"
