/* SPDX-License-Identifier: Apache-2.0 */
/* MicroPython's configuration for a Tower App (python/build.sh).
 *
 * WHY THIS SHAPE. It was chosen on 2026-12-12 that a Python App carries its
 * own interpreter (bundled, a shared one later), so every byte here is in
 * every Python App on every router. The engine spike of the same day
 * (sdk-lang-spike/py) measured this configuration's interpreter at about
 * 85 KB gzipped and 613 us a tick on the classic interpreter.
 *
 * What is OFF, and why:
 *   - the compiler: `tower-app build` compiles app.py with mpy-cross, so a
 *     syntax error is the author's at build time and never a router's log
 *     line, and the App does not carry a compiler it would use once. So no
 *     eval() or exec() of text.
 *   - the gc module: a collection that starts inside a call is unsafe here
 *     (tower_py.c, THE COLLECTOR), and gc.collect() and gc.enable() are the
 *     two ways Python code could start one.
 *   - os, time, select, io, input, sys.stdin/out/err: an App has no files,
 *     no clock but now_ms and no console. print() goes to the router's log.
 *   - the REPL and Ctrl-C.
 *   - importing from files (EXTERNAL_IMPORT): there are none, so `import`
 *     finds the built-in modules and `tower` alone. (1.26.1's file import
 *     does not even compile with the compiler off and no file reader.)
 *
 * Integers are 64-bit (LONGLONG) rather than 31: now_ms() passes 2^30 after
 * twelve days up, and a small-int-only build would raise OverflowError.
 *
 * RECURSION ENDS THE APP. Each Python call nests several wasm frames on the
 * App host's own stack - about 3.7 KiB of it on x86_64 - which runs out
 * long before MicroPython's stack check (tower_py.c, TOWER_PY_STACK_LIMIT)
 * measures anything: a recursing App traps with "wasm operand stack
 * overflow" and is ended and restarted (review of !751, item 2, run under
 * the host). On edge-runtime 1.1~beta.1's 16 KiB that was two calls inside
 * tick(); 1.1~beta.2 gives an App that throws 256 KiB (APP_WASM_STACK_EH in
 * mod_apps.c, !755, the choice of 2026-12-12), about 65 calls on x86_64
 * and 100 on mipsel (docs/apps/docs/python.md). STACKLESS was tried and
 * left OFF: it turns the trap into a RuntimeError, but made every Python
 * call about three times slower (2000 calls 430 ms -> 1230 ms under the
 * host, 2026-12-12).
 *
 * BOUNDARY: nothing here limits what the App may touch - the host does
 * that, against app.toml, for every import. This file only decides what
 * the interpreter can do inside the App's own memory.
 */
#include <port/mpconfigport_common.h>

#define MICROPY_CONFIG_ROM_LEVEL          (MICROPY_CONFIG_ROM_LEVEL_EXTRA_FEATURES)
#define MICROPY_ENABLE_COMPILER           (0)
#define MICROPY_PERSISTENT_CODE_LOAD      (1)
#define MICROPY_ENABLE_EXTERNAL_IMPORT    (0)
#define MICROPY_ENABLE_GC                 (1)
#define MICROPY_GC_ALLOC_THRESHOLD        (1)
#define MICROPY_PY_GC                     (0)
#define MICROPY_FLOAT_IMPL                (MICROPY_FLOAT_IMPL_DOUBLE)
#define MICROPY_LONGINT_IMPL              (MICROPY_LONGINT_IMPL_LONGLONG)
#define MICROPY_PY_BUILTINS_FLOAT         (1)
#define MICROPY_NLR_SETJMP                (1)
#define MICROPY_STACK_CHECK               (1)
#define MICROPY_ENABLE_SOURCE_LINE        (1)
#define MICROPY_PY_SYS_PLATFORM           "tower"
#define MICROPY_HELPER_REPL               (0)
#define MICROPY_KBD_EXCEPTION             (0)
#define MICROPY_PY_MICROPYTHON_STACK_USE  (0)
#define MICROPY_PY_SYS_STDFILES           (0)
#define MICROPY_PY_OS                     (0)
#define MICROPY_PY_TIME                   (0)
#define MICROPY_PY_SELECT                 (0)
#define MICROPY_PY_IO                     (0)
#define MICROPY_PY_BUILTINS_INPUT         (0)
#define mp_hal_set_interrupt_char(c)      ((void)(c))
