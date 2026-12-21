#!/usr/bin/env bash
# ============================================================================
# Build what a Python App is linked from: libtowerpy.a (MicroPython 1.26.1
# and tower_py.c, for wasm32 with exception handling) and mpy-cross (the
# compiler `tower-app build` runs on app.py, for this machine).
#
#   bash agent-c/apps-sdk/python/build.sh OUT [MICROPYTHON_SOURCE]
#
# writes OUT/lib/libtowerpy.a, OUT/bin/mpy-cross, OUT/licenses/ and
# OUT/VERSION - the directory `tower-app build` reads as TOWER_PY. The SDK's
# image runs it into /opt/tower-py (docker/Dockerfile); anyone else with
# wasi-sdk 34 (WASI_SDK, /opt/wasi-sdk by default), a C compiler, make,
# python3 and curl can run it the same way. With no MICROPYTHON_SOURCE it
# fetches the release tarball below and checks its digest.
#
# WHY A LIBRARY. It was chosen on 2026-12-12 that a Python App carries its own
# MicroPython (bundled first, a shared one later), and an App is its
# app.wasm and nothing else on the router. So the interpreter is linked into
# each App: built once here, and `tower-app build` adds one generated C file
# - the App's compiled app.py and its heap - and links.
#
# The compile flags: -mllvm -wasm-enable-sjlj is what makes MicroPython's
# setjmp/longjmp (its exceptions, MICROPY_NLR_SETJMP) into WebAssembly
# exception handling - the legacy encoding, which edge-runtime 1.1~beta.1's
# engine runs and `tower-app check` accepts. -DNDEBUG drops MicroPython's
# asserts, whose handler would spin rather than trap. Three of the embed
# port's files are left out because tower_py.c replaces them:
# embed_util.c (init, the collector, nlr_jump_fail), mphalport.c (print)
# and gchelper_generic.c (a stack scan this App must never do - tower_py.c,
# THE COLLECTOR).
#
# BOUNDARY: the archive is as reproducible as the toolchain under it - the
# same wasi-sdk and the same MicroPython give the same bytes (llvm-ar's D,
# sorted members, no paths in the objects at -O2), and nothing here pins the
# host compiler mpy-cross is built with; mpy-cross's output does not depend
# on it.
# ============================================================================
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
WASI="${WASI_SDK:-/opt/wasi-sdk}"
MP_VERSION=1.26.1
MP_URL="https://micropython.org/resources/source/micropython-$MP_VERSION.tar.xz"
# Taken 2026-12-12 from the release tarball above.
MP_SHA256=12be6514df6272c0fcb328122b534af6b12abdd52435c19f40ee1707cc43ac98
# MicroPython writes its build date into the banner (py/makeversionhdr.py
# reads SOURCE_DATE_EPOCH, else today), so a rebuild on another day gave
# other bytes and the committed Apps stopped being their build. The
# release's date instead: 2025-09-11, the newest file in the tarball.
export SOURCE_DATE_EPOCH=1757548800

[ $# -ge 1 ] || { echo "usage: $0 OUT [MICROPYTHON_SOURCE]" >&2; exit 2; }
mkdir -p "$1"
OUT="$(cd "$1" && pwd)"
[ -x "$WASI/bin/clang" ] || { echo "no wasi-sdk at $WASI (set WASI_SDK)" >&2; exit 2; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

if [ $# -ge 2 ]; then
    MP="$(cd "$2" && pwd)"
else
    curl -fsSL "$MP_URL" -o "$work/mp.tar.xz"
    echo "$MP_SHA256  $work/mp.tar.xz" | sha256sum -c --strict --quiet -
    tar xJf "$work/mp.tar.xz" -C "$work"
    rm "$work/mp.tar.xz"
    MP="$work/micropython-$MP_VERSION"
fi

# --- mpy-cross, for this machine -------------------------------------------
make -s -C "$MP/mpy-cross" > "$work/mpy-cross.log" 2>&1 ||
    { cat "$work/mpy-cross.log" >&2; exit 1; }
mkdir -p "$OUT/bin" "$OUT/lib" "$OUT/licenses"
install -m 0755 "$MP/mpy-cross/build/mpy-cross" "$OUT/bin/mpy-cross"

# --- MicroPython's embed tree, with this directory's configuration ---------
embed="$work/embed"
mkdir -p "$embed"
cp "$HERE/mpconfigport.h" "$embed/"
printf 'MICROPYTHON_TOP = %s\ninclude $(MICROPYTHON_TOP)/ports/embed/embed.mk\n' \
    "$MP" > "$embed/micropython_embed.mk"
make -s -C "$embed" -f micropython_embed.mk > "$work/embed.log" 2>&1 ||
    { cat "$work/embed.log" >&2; exit 1; }

# --- libtowerpy.a -------------------------------------------------------------
CFLAGS=(--target=wasm32-wasip1 -O2 -DNDEBUG -mllvm -wasm-enable-sjlj
        "-I$embed" "-I$embed/micropython_embed" "-I$embed/micropython_embed/port"
        "-I$HERE/..")
objs="$work/obj"
mkdir -p "$objs"
srcs=()
while IFS= read -r f; do srcs+=("$f"); done < <(
    cd "$embed" && find micropython_embed -name '*.c' \
        ! -name embed_util.c ! -name mphalport.c ! -name gchelper_generic.c |
        LC_ALL=C sort)
i=0
for f in "${srcs[@]}" ; do
    i=$((i + 1))
    (cd "$embed" && "$WASI/bin/clang" "${CFLAGS[@]}" -c "$f" \
        -o "$objs/$(printf '%03d' $i)-$(basename "$f" .c).o")
done
(cd "$embed" && "$WASI/bin/clang" "${CFLAGS[@]}" -c "$HERE/tower_py.c" -o "$objs/900-tower_py.o")
(cd "$embed" && "$WASI/bin/clang" "${CFLAGS[@]}" -c "$HERE/stubs.c" -o "$objs/901-stubs.o")
rm -f "$OUT/lib/libtowerpy.a" "$OUT/lib/libtowerpy-net.a" \
    "$OUT/lib/libtowerpy-pub.a" "$OUT/lib/libtowerpy-net-pub.a"
(cd "$objs" && "$WASI/bin/llvm-ar" rcsD "$OUT/lib/libtowerpy.a" $(LC_ALL=C ls))
# The same with the network calls (tower_py.c THE NETWORK): only an App
# whose app.toml lists [[network]] is linked with it, so only that App
# imports net_* and needs the runtime that serves them.
(cd "$embed" && "$WASI/bin/clang" "${CFLAGS[@]}" -DTOWER_PY_NET -c "$HERE/tower_py.c" -o "$objs/900-tower_py.o")
(cd "$objs" && "$WASI/bin/llvm-ar" rcsD "$OUT/lib/libtowerpy-net.a" $(LC_ALL=C ls))
# And with tower.publish (board O), alone and with the network: only an App
# whose app.toml lists [[publish]] imports it, for the same reason.
(cd "$embed" && "$WASI/bin/clang" "${CFLAGS[@]}" -DTOWER_PY_PUB -c "$HERE/tower_py.c" -o "$objs/900-tower_py.o")
(cd "$objs" && "$WASI/bin/llvm-ar" rcsD "$OUT/lib/libtowerpy-pub.a" $(LC_ALL=C ls))
(cd "$embed" && "$WASI/bin/clang" "${CFLAGS[@]}" -DTOWER_PY_NET -DTOWER_PY_PUB -c "$HERE/tower_py.c" -o "$objs/900-tower_py.o")
(cd "$objs" && "$WASI/bin/llvm-ar" rcsD "$OUT/lib/libtowerpy-net-pub.a" $(LC_ALL=C ls))

cp "$HERE/licenses/"*.txt "$OUT/licenses/"
printf 'MicroPython %s, wasi-sdk %s\n' "$MP_VERSION" \
    "$(cat "$WASI/VERSION" 2>/dev/null | head -1)" > "$OUT/VERSION"
echo "built $OUT/lib/libtowerpy.a ($(wc -c < "$OUT/lib/libtowerpy.a") bytes), libtowerpy-net.a, libtowerpy-pub.a, libtowerpy-net-pub.a and $OUT/bin/mpy-cross"
