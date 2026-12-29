#!/bin/bash
# For the tests to read: a private X server.
# shellcheck disable=SC2034

# xvfb DIR ARGS...: starts Xvfb on a free display and exports DISPLAY; its process is $xvfb. One that does not start ends the tests with what it
# said, as every one of them would fail with a display that is none. A busy machine may take long, and it may lose a race for its number.
xvfb() {
    local dir=$1 try
    shift
    for try in 1 2 3; do
        : > "$dir/display"
        Xvfb -displayfd 3 -screen 0 1280x800x24 -nolisten tcp "$@" 3> "$dir/display" 2> "$dir/xvfb" & xvfb=$!
        for _ in $(seq 200); do
            # The number and the end of its line.
            [ "$(wc -l < "$dir/display")" = 0 ] || { DISPLAY=:$(cat "$dir/display"); export DISPLAY; return; }
            kill -0 $xvfb 2> /dev/null || break
            sleep 0.1
        done
        echo "Xvfb did not start, try $try: $(cat "$dir/xvfb")" >&2
        kill $xvfb 2> /dev/null; wait $xvfb 2> /dev/null
    done
    exit 1
}
