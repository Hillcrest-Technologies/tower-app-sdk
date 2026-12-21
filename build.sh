#!/usr/bin/env bash
# ============================================================================
# Build the Apps this repository carries - the samples in examples/ and the
# test Apps in ../tests/apps/src/ - into the WebAssembly modules committed
# beside them, or check that the committed ones are those sources' build.
#
#   bash agent-c/apps-sdk/build.sh            rebuild every .wasm
#   bash agent-c/apps-sdk/build.sh --check    rebuild into a scratch directory
#                                             and compare byte for byte; with
#                                             no wasi-sdk here, compare the
#                                             sources with the digests the
#                                             last rebuild recorded instead
#
# WHY THE .wasm FILES ARE COMMITTED. The App host's tests (tests/
# apps_host_test.c) run real Apps, and the CI image that runs `build.sh
# test` has no wasi-sdk - a 100 MB toolchain for a dozen small modules. So
# the modules are built here, where wasi-sdk is (WASI_SDK, /opt/wasi-sdk by
# default: wasi-sdk 34, clang 23.1, sha256 b761e3a0721dbae9c09a0059e5fd
# b2bf917d1b4a8a7b430fb3b5aafb0984b2c4 for the x86_64 Linux tarball), and
# the test step runs --check.
#
# BOUNDARY: without wasi-sdk, --check proves the sources, tower.h and this
# script are the ones the committed modules were built from (SOURCES.sha256
# below, written by every rebuild) - not that the modules are their build.
# Only a run with wasi-sdk proves that; run it after any change here.
#
# Exit codes, as .claude/docs-only.py's: 0 the modules match, 1 they do not,
# 2 could not check (no sha256sum, no digests file).
# ============================================================================
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
TESTS="$HERE/../tests/apps"
WASI="${WASI_SDK:-/opt/wasi-sdk}"
# python/build.sh's output - MicroPython for wasm32, and mpy-cross. The
# SDK's image has it at /opt/tower-py.
PY="${TOWER_PY:-/opt/tower-py}"
DIGESTS="$TESTS/wasm/SOURCES.sha256"

# No libc and no WASI: the host API is an App's only import. The stack is
# 8 KiB and the module starts with two pages, so memory_pages = 2 in a test
# manifest is the module's whole start and any growth is the App asking.
FLAGS="--target=wasm32-wasip1 -O2 -nostdlib -ffreestanding -fno-builtin
       -Wl,--no-entry -Wl,-z,stack-size=8192 -Wl,--initial-memory=131072
       -Wl,--max-memory=4194304 -Wl,--compress-relocations -Wl,--strip-all
       -I$HERE"

# A Python App's link, word for word cli/src/project.rs's PY_LINK_FLAGS (a
# test there holds the two equal); the memory flags come from each App's
# memory_pages, as `tower-app build` adds them.
PY_FLAGS="--target=wasm32-wasip1 -O2 -nostartfiles -Wl,--no-entry
          -Wl,-z,stack-size=65536 -Wl,--export=app_init -Wl,--export=app_tick
          -Wl,--compress-relocations -Wl,--strip-all"

# The Python samples, each a tower-app project: name : directory.
PY_APPS=(
    "tank-alarm-py:$HERE/examples/tank-alarm-py"
)

# name : source : extra flags
APPS=(
    "pump-guard:$HERE/examples/pump_guard.c:"
    "tank-alarm:$HERE/examples/tank-alarm/src/main.c:"
    "level-post:$HERE/examples/level-post/src/main.c:"
    "echo:$TESTS/src/echo.c:"
    "trap:$TESTS/src/bad.c:-DBAD_TRAP"
    "loop:$TESTS/src/bad.c:-DBAD_LOOP"
    "hog:$TESTS/src/bad.c:-DBAD_HOG"
    "nosy:$TESTS/src/nosy.c:"
    "badptr:$TESTS/src/badptr.c:"
    "writer:$TESTS/src/writer.c:"
    "rewriter:$TESTS/src/rewriter.c:"
    "named:$TESTS/src/named.c:"
    "latcher:$TESTS/src/latcher.c:"
    "configured:$TESTS/src/configured.c:"
    "asker:$TESTS/src/asker.c:"
    "asker-mute:$TESTS/src/asker.c:-DNO_ON_REPLY"
    "netter:$TESTS/src/netter.c:"
    "publisher:$TESTS/src/publisher.c:"
    "jumper:$TESTS/src/jumper.c:-mllvm -wasm-enable-sjlj -lsetjmp"
    "wasi:$TESTS/src/refused.c:-DUSES_WASI"
    "noinit:$TESTS/src/refused.c:-DNO_INIT"
)

out_of() {     # where name's committed module lives
    case "$1" in
        pump-guard) echo "$HERE/examples/pump-guard.wasm" ;;
        # A sample that is a tower-app project: its module beside its
        # app.toml, and the same bytes `tower-app build` makes there
        # (apps-sdk/cli/tests/cli.rs holds the two to one set of flags).
        tank-alarm) echo "$HERE/examples/tank-alarm/tank-alarm.wasm" ;;
        tank-alarm-py) echo "$HERE/examples/tank-alarm-py/tank-alarm-py.wasm" ;;
        level-post) echo "$HERE/examples/level-post/level-post.wasm" ;;
        *) echo "$TESTS/wasm/$1.wasm" ;;
    esac
}

# Every input that decides the bytes, relative to agent-c/, sorted.
inputs() {
    (cd "$HERE/.." && printf '%s\n' apps-sdk/build.sh apps-sdk/tower.h \
        apps-sdk/examples/pump_guard.c apps-sdk/examples/tank-alarm/src/main.c \
        apps-sdk/examples/level-post/src/main.c \
        apps-sdk/examples/tank-alarm-py/app.py \
        apps-sdk/examples/tank-alarm-py/app.toml \
        apps-sdk/python/build.sh apps-sdk/python/mpconfigport.h \
        apps-sdk/python/stubs.c apps-sdk/python/tower_py.c \
        tests/apps/src/*.c | sort -u)
}

build_into() {   # dir: every module into dir/<name>.wasm
    local dir="$1" spec name src extra
    for spec in "${APPS[@]}"; do
        IFS=: read -r name src extra <<< "$spec"
        # shellcheck disable=SC2086
        "$WASI/bin/clang" $FLAGS $extra -o "$dir/$name.wasm" "$src"
    done
}

# What `tower-app build` does to a Python project (project.rs
# build_python): mpy-cross on app.py, one C file holding its bytes and a
# heap of memory_pages less two pages and its bytecode, and the link. Only the values in
# that C file decide the module's bytes, not how it is laid out.
py_build_into() {   # dir: every Python sample into dir/<name>.wasm
    local dir="$1" spec name proj pages heap
    for spec in "${PY_APPS[@]}"; do
        IFS=: read -r name proj <<< "$spec"
        pages="$(sed -n 's/^memory_pages *= *\([0-9]*\).*/\1/p' "$proj/app.toml")"
        (cd "$proj" && "$PY/bin/mpy-cross" -s app.py -o "$dir/$name.mpy" app.py)
        # The CLI's py_heap: memory_pages less two pages and the bytecode,
        # rounded up to 4 KiB.
        heap=$(( (pages - 2) * 65536 - ($(wc -c < "$dir/$name.mpy") + 4095) / 4096 * 4096 ))
        { echo "const unsigned char tower_app_mpy[] = {"
          od -An -v -tu1 "$dir/$name.mpy" | tr -s ' \n' ',' | sed 's/^,//'
          echo "};"
          echo "const unsigned long tower_app_mpy_len = $(wc -c < "$dir/$name.mpy");"
          echo "unsigned char tower_heap[$heap] __attribute__((aligned(16)));"
          echo "const unsigned long tower_heap_len = $heap;"
        } > "$dir/$name-glue.c"
        # shellcheck disable=SC2086
        "$WASI/bin/clang" $PY_FLAGS "-Wl,--initial-memory=$((pages * 65536))" \
            "-Wl,--max-memory=$(( pages * 65536 > 4194304 ? pages * 65536 : 4194304 ))" \
            -o "$dir/$name.wasm" "$dir/$name-glue.c" "$PY/lib/libtowerpy.a" -lsetjmp
    done
}
have_py() { [ -x "$PY/bin/mpy-cross" ] && [ -f "$PY/lib/libtowerpy.a" ]; }

if [ "${1:-}" = "--check" ]; then
    command -v sha256sum >/dev/null || { echo "no sha256sum"; exit 2; }
    if [ -x "$WASI/bin/clang" ]; then
        tmp="$(mktemp -d)"
        trap 'rm -rf "$tmp"' EXIT
        build_into "$tmp"
        names=("${APPS[@]}")
        if have_py; then
            py_build_into "$tmp"
            names+=("${PY_APPS[@]}")
        fi
        bad=0
        for spec in "${names[@]}"; do
            name="${spec%%:*}"
            if ! cmp -s "$tmp/$name.wasm" "$(out_of "$name")"; then
                echo "$(out_of "$name") is not its source's build - run" \
                     "bash agent-c/apps-sdk/build.sh"
                bad=1
            fi
        done
        [ "$bad" = 0 ] || exit 1
        echo "    the committed Apps are their sources' build (wasi-sdk at $WASI)"
        have_py && exit 0
        # The Python samples need TOWER_PY as well: without it they are
        # held by digest, as every module is where wasi-sdk is missing.
        echo "    no Tower MicroPython at $PY (TOWER_PY): the Python samples" \
             "are held by digest"
    fi
    [ -f "$DIGESTS" ] || { echo "no $DIGESTS"; exit 2; }
    if (cd "$HERE/.." && sha256sum -c --strict --quiet "$DIGESTS") &&
       [ "$(cd "$HERE/.." && inputs)" = "$(awk '{print $2}' "$DIGESTS")" ]
    then
        echo "    no wasi-sdk here: the Apps' sources are the ones the" \
             "committed modules were built from (SOURCES.sha256)"
        exit 0
    fi
    echo "an App's source changed since its module was built - run" \
         "bash agent-c/apps-sdk/build.sh where wasi-sdk is, and commit"
    exit 1
fi

[ -x "$WASI/bin/clang" ] || { echo "no wasi-sdk at $WASI (set WASI_SDK)"; exit 2; }
# A rebuild writes the digests of every input, the Python samples' too, so
# it builds them all or nothing.
have_py || { echo "no Tower MicroPython at $PY (set TOWER_PY; python/build.sh makes one)"; exit 2; }
mkdir -p "$TESTS/wasm"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
build_into "$tmp"
py_build_into "$tmp"
for spec in "${APPS[@]}" "${PY_APPS[@]}"; do
    name="${spec%%:*}"
    cp "$tmp/$name.wasm" "$(out_of "$name")"
    printf '    %-12s %6s bytes\n' "$name" "$(wc -c < "$(out_of "$name")")"
done
(cd "$HERE/.." && inputs | xargs sha256sum) > "$DIGESTS"
