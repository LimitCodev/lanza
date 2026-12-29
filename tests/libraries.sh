#!/bin/bash
# lsinstalled against the loader, about programs built here so that their libraries are hard to find, or lack a version: each is started, and
# the answer must be `noexec` when it is not loaded, and only then. In a container of an image with a C compiler and glibc.
# Usage: tests/libraries.sh ENGINE [BINARY [IMAGE]]
set -euo pipefail
cd "$(dirname "$0")/.."
engine=$1 bin=$(realpath "${2:-target/release/lsinstalled}") image=${3:-docker.io/gentoo/stage3:latest}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cat > "$tmp/build" <<'A'
# Built with "gcc $1", in /w.
set -eu
gcc() { command gcc $bits "$@"; }
bits=$1; rm -rf /w; mkdir -p /w/a /w/b /w/c /w/d /w/e /w/new /w/bin; cd /w
export LC_ALL=C PATH="$PATH:/w/bin"
echo 'int deep(void) { return 0; }' > deep.c
echo 'int deep(void); int mid(void) { return deep(); }' > mid.c
echo 'int mid(void); int main(void) { return mid(); }' > main.c
echo 'int one(void) { return 0; } int two(void) { return 0; }' > both.c
echo 'int one(void) { return 0; }' > one.c
echo 'int two(void); int main(void) { return two(); }' > two.c
echo 'int two(void) __attribute__((weak)); int main(void) { return two ? two() : 0; }' > weak.c
echo 'V_1 { one; }; V_2 { two; } V_1;' > both.map; echo 'V_1 { one; };' > one.map
L='-Wl,--allow-shlib-undefined -Wl,--no-as-needed'; new=-Wl,--enable-new-dtags,-rpath, old=-Wl,--disable-new-dtags,-rpath,
gcc -shared -fPIC -Wl,-soname,libdeep.so.1 deep.c -o b/libdeep.so.1; ln -s libdeep.so.1 b/libdeep.so
# The first says nothing of where its library is, and the second does.
gcc -shared -fPIC mid.c -o a/libmid.so -Lb -ldeep
gcc -shared -fPIC mid.c -o c/libmid.so -Lb -ldeep "$new\$ORIGIN/../b"
gcc main.c -o bin/zz-rpath -La -lmid $L "$old\$ORIGIN/../a:\$ORIGIN/../b"
gcc main.c -o bin/zz-runpath -La -lmid $L "$new\$ORIGIN/../a:\$ORIGIN/../b"
gcc main.c -o bin/zz-own -Lc -lmid $L "$new\${ORIGIN}/../c"
gcc main.c -o bin/zz-nowhere -La -lmid $L
gcc main.c -o bin/zz-path $PWD/a/libmid.so $L "$old$PWD/b"
gcc main.c -o bin/zz-loaded -La -lmid -Lb -ldeep $L "$new\$ORIGIN/../a:\$ORIGIN/../b"
gcc -static main.c mid.c deep.c -o bin/zz-static 2> /dev/null || cp bin/zz-rpath bin/zz-static
# Another machine's library goes first, and the loader passes it by.
cp a/libmid.so e/; printf '\377' | dd of=e/libmid.so bs=1 seek=18 conv=notrunc 2> /dev/null
gcc main.c -o bin/zz-other -La -lmid $L "$old$PWD/e:$PWD/a:$PWD/b"
# Built with a library that has two versions, and started with one that has the first.
gcc -shared -fPIC both.c -Wl,--version-script=both.map -Wl,-soname,libv.so.1 -o new/libv.so
gcc -shared -fPIC one.c -Wl,--version-script=one.map -Wl,-soname,libv.so.1 -o d/libv.so.1
cp new/libv.so new/libv.so.1
gcc two.c -o bin/zz-version -Lnew -lv $L "$new$PWD/d"
gcc two.c -o bin/zz-has -Lnew -lv $L "$new$PWD/new"
gcc weak.c -o bin/zz-weak -Lnew -lv $L "$new$PWD/d"
echo 'int mid(void) { return 0; }' > alone.c
# One of glibc's variants for some processors lacks nothing, and the plain one beside it, or in the next directory, does. Those of 32 bits have others.
if [ -z "$bits" ]; then
    mkdir -p hw/glibc-hwcaps/x86-64-v2 hw2; cp a/libmid.so hw/; gcc -shared -fPIC -Wl,-soname,libmid.so deep.c -o hw/glibc-hwcaps/x86-64-v2/libmid.so
    gcc -shared -fPIC alone.c -o hw/glibc-hwcaps/x86-64-v2/libmid.so
    gcc main.c -o bin/zz-variant -La -lmid $L "$old$PWD/hw"
    mkdir -p hv/glibc-hwcaps/x86-64-v2; cp new/libv.so hv/glibc-hwcaps/x86-64-v2/libv.so.1
    gcc two.c -o bin/zz-variant-version -Lnew -lv $L "$new$PWD/hv:$PWD/d"
fi
kernel=linux-vdso.so.1; [ -z "$bits" ] || kernel=linux-gate.so.1
# A program with the name of a library, which another library asks for; and the one that the kernel brings.
gcc main.c -o bin/zz-itself -Wl,-soname,libdeep.so.1 -Wl,--export-dynamic deep.c -La -lmid $L "$old$PWD/a"
gcc -shared -fPIC -Wl,-soname,$kernel alone.c -o $kernel; echo "int main(void) { return 0; }" > none.c; gcc none.c -o bin/zz-kernel $L ./$kernel; rm $kernel
mkdir far; ln -s ../bin/zz-rpath far/zz-link; ln -s ../bin/zz-runpath far/zz-link-not
asked=0 refused=0 wrong=0; : > broken
for with in "" LD_LIBRARY_PATH=/w/a:/w/b LD_LIBRARY_PATH=/w/new:/w/a LD_LIBRARY_PATH=/w/b: LD_LIBRARY_PATH=/w/d LD_PRELOAD=/w/b/libdeep.so.1; do
    for p in bin/zz-* far/*; do
        runs=yes; env $with /w/$p > /dev/null 2>&1 || runs=no
        said=$(env $with /b/lsinstalled /w/$p | tail -n 1)
        kind=$(printf %s "$said" | cut -f 2)
        asked=$((asked + 1)); [ $runs = yes ] || refused=$((refused + 1))
        case $with$runs$p in nobin/*) echo "/w/$p" >> broken ;; esac
        case $runs$kind in
            yescmd | nonoexec) ;;
            # Whatever comes with it may have what is missing, and so may a variant for this processor.
            nocmd) case $with$p in LD_PRELOAD* | *variant*) ;; *) wrong=$((wrong + 1)); echo "$with $p does not start: $said" ;; esac ;;
            *) wrong=$((wrong + 1)); echo "$with $p starts: $said" ;;
        esac
    done
done
note() { /b/lsinstalled "$1" | tail -n 1 | cut -f 6 | cut -d ';' -f 1; }
is() { [ "$1" = "$2" ] || { echo "got '$1', want '$2'"; wrong=$((wrong + 1)); }; }
is "$(note zz-nowhere)" "there, but a library it needs is not there: libmid.so"
is "$(note zz-runpath)" "there, but a library it needs is not there: libdeep.so.1, which /w/bin/../a/libmid.so needs"
is "$(note zz-version)" "there, but it needs V_2, which /w/d/libv.so.1 does not have"
# An app that says where its libraries are.
mkdir -p share/applications; printf '[Desktop Entry]\nType=Application\nName=Zz Own\nExec=env LD_LIBRARY_PATH=/w/a:/w/b /w/bin/zz-nowhere\n' > share/applications/zz.desktop
is "$(XDG_DATA_DIRS=/w/share /b/lsinstalled --need 'zz own' | tail -n 1 | cut -f 2,6)" "app	desktop id zz.desktop; no system package has it"
# What is loaded before all others may have it.
if [ ! -e /etc/ld.so.preload ]; then echo /w/b/libdeep.so.1 > /etc/ld.so.preload; is "$(/b/lsinstalled zz-runpath | tail -n 1 | cut -f 2)" cmd; rm /etc/ld.so.preload; fi
chmod 755 a/libmid.so; is "$(note /w/a/libmid.so)" "there, but it is a library, and not a program"
is "$(/b/lsinstalled bin/zz-static | tail -n 1 | cut -f 2)" "$(bin/zz-static > /dev/null 2>&1 && echo cmd || echo noexec)"
# The same through a script, and in the audit.
printf '#!/w/bin/zz-nowhere\n' > bin/zz-script; chmod 755 bin/zz-script
is "$(note zz-script)" "there, but its interpreter does not start: /w/bin/zz-nowhere: a library it needs is not there: libmid.so"
is "$(/b/lsinstalled --audit | awk -F'\t' '$1 == "noexec" && $2 ~ /zz-/ { print $2 }' | sort)" "$({ echo /w/bin/zz-script; cat broken; } | sort)"
echo "gcc $bits: $asked compared, $refused that do not start, $wrong wrong"
[ $wrong = 0 ] && [ $refused -gt 0 ]
A
# Of 32 bits too, where that compiler makes them.
cat > "$tmp/both" <<'A'
sh /t/build "" || exit
echo 'int main(void) { return 0; }' > /tmp/m.c
if gcc -m32 /tmp/m.c -o /tmp/m 2> /dev/null && /tmp/m; then sh /t/build -m32; fi
A
"$engine" run --rm --init --network none -v "$bin:/b/lsinstalled:ro" -v "$tmp:/t:ro" --entrypoint /bin/sh "$image" /t/both
