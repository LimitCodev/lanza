#!/bin/bash
# The apps lanza lists against the apps GLib's g_app_info_should_show() lists, the freedesktop reference that GNOME
# and most toolkits use (Name, not GNOME's X-GNOME-FullName). Prints the names only one side has; exits 1 when there is any. Explain each difference in
# docs/measurements.md or fix it with a test.
# Usage: scripts/apps-vs-glib.sh [lanza binary]   Needs python3 with PyGObject (gi).
set -eu
bin=${1:-target/release/lanza}
tmp=$(mktemp -d) && trap 'rm -rf "$tmp"' EXIT
LANZA_LIST=1 "$bin" apps | sort -u > "$tmp/lanza"
python3 -c '
import gi; gi.require_version("Gio", "2.0"); from gi.repository import Gio
print(*(a.get_name() for a in Gio.AppInfo.get_all() if a.should_show()), sep="\n")' | sort -u > "$tmp/glib"
echo "lanza $(wc -l < "$tmp/lanza") · glib $(wc -l < "$tmp/glib")"
comm -23 "$tmp/lanza" "$tmp/glib" | sed 's/^/only lanza: /'
comm -13 "$tmp/lanza" "$tmp/glib" | sed 's/^/only glib:  /'
cmp -s "$tmp/lanza" "$tmp/glib"
