/* SPDX-License-Identifier: Apache-2.0 */
/* tower_py.c - a Python App's side of the host API: MicroPython, the
 * `tower` module, and the app_init/app_tick a router calls.
 *
 * WHY. It was chosen on 2026-12-12 that Python Apps ship BUNDLED - each
 * app.wasm carries its own MicroPython (1.26.1) - and that every App runs
 * on the classic interpreter with exception handling (edge-runtime
 * 1.1~beta.1, and 1.1~beta.2 for the stack a Python call needs), which
 * MicroPython's setjmp/longjmp needs. python/build.sh
 * compiles this file with MicroPython into libtowerpy.a; `tower-app build`
 * links that with one generated C file holding the App's app.py, compiled
 * by mpy-cross, and its heap (tower_app_mpy, tower_heap below), sized from
 * app.toml's memory_pages.
 *
 * WHAT AN APP IS. app.py's top level runs once, in app_init, then its
 * init() if it defines one; tick() runs every tick_ms. An exception out of
 * the top level or init() is logged at ERROR and the App traps - it never
 * started, and the router says so. One out of tick() is logged at ERROR
 * and the next tick runs. print() goes to the log at INFO.
 *
 * THE COLLECTOR. MicroPython finds live objects by scanning the C stack.
 * In WebAssembly most C locals are not in memory at all - they are the
 * engine's locals, out of any scan's reach - so a collection that starts
 * in the middle of a call can free an object a C frame still holds (the
 * spike's own note; MicroPython's webassembly port leans on Emscripten to
 * scan them, which a Tower App does not have). So a collection never
 * starts inside a call: gc_alloc's own collection is switched off
 * (gc_auto_collect_enabled), the gc module is compiled out
 * (mpconfigport.h), and this file collects BETWEEN calls, when no Python
 * or C frame holds anything and the roots are MicroPython's state alone -
 * after any call that allocated a quarter of the heap since the last
 * collection, and after any MemoryError. gc_collect traps if it is ever
 * reached inside a call, rather than free live memory.
 * BOUNDARY: one call can allocate at most what was free when it began; past
 * that it gets MemoryError (logged, like any exception from tick()), and
 * the collection after it gives the next call the heap back. A call that
 * keeps more than the heap alive gets MemoryError every time.
 *
 * THE NETWORK (api 3, the network plan's step 3, 2026-12-20). Compiled in
 * only with -DTOWER_PY_NET, into a second library, libtowerpy-net.a, which
 * `tower-app build` links for an App whose app.toml lists [[network]].
 * WHY two: Tower's install gate reads the module's imports
 * (wasm_engine.uses_network), and a module that imports net_* installs
 * only on edge-runtime 1.2~beta.5 and newer - so one library carrying the
 * calls would hold every Python App to that runtime, network or not.
 * BOUNDARY: an App without [[network]] gets no tower.net_* at all, so a
 * call fails with AttributeError where a C App would fail to link.
 *
 * PUBLISH (api 3, board O, 2026-12-21): tower.publish(key, value), with
 * -DTOWER_PY_PUB, in libtowerpy-pub.a and libtowerpy-net-pub.a, which
 * `tower-app build` links for an App whose app.toml lists [[publish]] - the
 * same reason and the same boundary as the network's.
 */
#include <string.h>
#include "py/gc.h"
#include "py/mperrno.h"
#include "py/mpstate.h"
#include "py/nlr.h"
#include "py/obj.h"
#include "py/objmodule.h"
#include "py/persistentcode.h"
#include "py/runtime.h"
#include "py/stackctrl.h"
#include "tower.h"

/* The App's own, from the file `tower-app build` generates: app.py as
 * mpy-cross compiled it, and the heap memory_pages leaves room for. */
extern const unsigned char tower_app_mpy[];
extern const unsigned long tower_app_mpy_len;
extern unsigned char tower_heap[];
extern const unsigned long tower_heap_len;

/* The shadow stack `tower-app build` links (-z stack-size), and how much of
 * it MicroPython may use before RuntimeError: the rest is for the C under
 * the deepest Python frame it checks from. */
#define TOWER_PY_STACK       65536
#define TOWER_PY_STACK_LIMIT (TOWER_PY_STACK - 8192)

extern void __wasm_call_ctors(void);

static int in_call;          /* inside app_init or app_tick */
static int must_collect;     /* a MemoryError since the last collection */

/* --- print() and tracebacks into the router's log, a line at a time ---- */

static char line[200];
static int line_n;
static int out_level = TOWER_INFO;

static void flush_line(void)
{
    if (line_n) {
        tower_log(out_level, line, line_n);
        line_n = 0;
    }
}

void mp_hal_stdout_tx_strn_cooked(const char *s, size_t n)
{
    for (size_t i = 0; i < n; i++) {
        if (s[i] == '\n') {
            flush_line();
            continue;
        }
        if (line_n == (int)sizeof line)
            flush_line();
        line[line_n++] = s[i];
    }
}

void mp_hal_stdout_tx_strn(const char *s, size_t n)
{
    mp_hal_stdout_tx_strn_cooked(s, n);
}

static void log_exception(mp_obj_t exc)
{
    flush_line();
    out_level = TOWER_ERROR;
    mp_obj_print_exception(&mp_plat_print, exc);
    flush_line();
    out_level = TOWER_INFO;
    if (mp_obj_is_subclass_fast(MP_OBJ_FROM_PTR(mp_obj_get_type(exc)),
                                MP_OBJ_FROM_PTR(&mp_type_MemoryError)))
        must_collect = 1;
}

/* --- the collector (THE COLLECTOR above) ------------------------------- */

void gc_collect(void)
{
    if (in_call)
        __builtin_trap();
    gc_collect_start();
    gc_collect_end();
}

static void between_calls(void)
{
    size_t quarter = tower_heap_len / MICROPY_BYTES_PER_GC_BLOCK / 4;

    flush_line();
    if (must_collect || MP_STATE_MEM(gc_alloc_amount) >= quarter) {
        gc_collect();
        must_collect = 0;
    }
}

/* An exception raised outside every handler: there is nothing to unwind
 * to, so the App ends here, visibly, rather than spin until the watchdog. */
void nlr_jump_fail(void *val)
{
    (void)val;
    __builtin_trap();
}

/* --- the tower module --------------------------------------------------- */

/* A TOWER_E_* the App caused, as the exception Python code expects. A
 * value that is not there yet is never one of these: those return None. */
static NORETURN void raise_for(int code, mp_obj_t name)
{
    const char *n = mp_obj_str_get_str(name);

    switch (code) {
    case TOWER_E_REFUSED:
        mp_raise_msg_varg(&mp_type_ValueError, MP_ERROR_TEXT(
            "%s is refused: not a [[uses]] name app.toml declares for "
            "this, or (api 1) outside reads or app.<name>."), n);
    case TOWER_E_NOT_NUMBER:
        mp_raise_msg_varg(&mp_type_TypeError, MP_ERROR_TEXT(
            "%s holds text, not a number"), n);
    case TOWER_E_BAD_ARG:
        mp_raise_msg_varg(&mp_type_ValueError, MP_ERROR_TEXT(
            "%s is not a name the router takes"), n);
    case TOWER_E_RANGE:
        mp_raise_msg_varg(&mp_type_ValueError, MP_ERROR_TEXT(
            "%s: the value is outside the range this router allows"), n);
    case TOWER_E_FULL:
        mp_raise_msg_varg(&mp_type_RuntimeError, MP_ERROR_TEXT(
            "%s: a router limit for this tick was reached (256 publishes "
            "or names, 16 writes)"), n);
    default:
        mp_raise_msg_varg(&mp_type_RuntimeError, MP_ERROR_TEXT(
            "%s: the router answered %d"), n, code);
    }
}

/* log(text, level=INFO) */
static mp_obj_t t_log(size_t n_args, const mp_obj_t *args)
{
    size_t len;
    const char *s = mp_obj_str_get_data(args[0], &len);
    int level = n_args > 1 ? mp_obj_get_int(args[1]) : TOWER_INFO;

    flush_line();
    tower_log(level, s, (int)len);
    return mp_const_none;
}
static MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(t_log_obj, 1, 2, t_log);

/* tag_get(name) -> float, or None: no value yet, a use this router maps to
 * nothing, a null, or quality BAD. tag_read says which. */
static mp_obj_t t_tag_get(mp_obj_t name)
{
    size_t len;
    const char *s = mp_obj_str_get_data(name, &len);
    double v;
    int q = tag_get(s, (int)len, &v);

    if (q == TOWER_E_NONE)
        return mp_const_none;
    if (q < 0)
        raise_for(q, name);
    if (q == TOWER_BAD || v != v)
        return mp_const_none;
    return mp_obj_new_float(v);
}
static MP_DEFINE_CONST_FUN_OBJ_1(t_tag_get_obj, t_tag_get);

/* tag_read(name) -> (value, quality), value None for a null; or None when
 * there is no value yet, or the use maps to nothing on this router. */
static mp_obj_t t_tag_read(mp_obj_t name)
{
    size_t len;
    const char *s = mp_obj_str_get_data(name, &len);
    double v;
    int q = tag_get(s, (int)len, &v);
    mp_obj_t pair[2];

    if (q == TOWER_E_NONE)
        return mp_const_none;
    if (q < 0)
        raise_for(q, name);
    pair[0] = v != v ? mp_const_none : mp_obj_new_float(v);
    pair[1] = MP_OBJ_NEW_SMALL_INT(q);
    return mp_obj_new_tuple(2, pair);
}
static MP_DEFINE_CONST_FUN_OBJ_1(t_tag_read_obj, t_tag_read);

/* tag_publish(name, value, quality=GOOD); a value of None publishes a null
 * (the host sends it with quality BAD, as it does a NaN). */
static mp_obj_t t_tag_publish(size_t n_args, const mp_obj_t *args)
{
    size_t len;
    const char *s = mp_obj_str_get_data(args[0], &len);
    double v = args[1] == mp_const_none ? __builtin_nan("")
                                        : mp_obj_get_float(args[1]);
    int q = n_args > 2 ? mp_obj_get_int(args[2]) : TOWER_GOOD;
    int r = tag_publish(s, (int)len, v, q);

    if (r < 0)
        raise_for(r, args[0]);
    return mp_const_none;
}
static MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(t_tag_publish_obj, 2, 3,
                                           t_tag_publish);

/* config_get(key) -> str, or None when app.toml declares no such key. A
 * duration is whole milliseconds as text, a boolean "true" or "false". */
static mp_obj_t t_config_get(mp_obj_t key)
{
    size_t len;
    const char *s = mp_obj_str_get_data(key, &len);
    char buf[256];               /* a setting is at most 255 bytes */
    int n = config_get(s, (int)len, buf, (int)sizeof buf);

    if (n == TOWER_E_NONE)
        return mp_const_none;
    if (n < 0)
        raise_for(n, key);
    if (n > (int)sizeof buf)
        n = (int)sizeof buf;
    return mp_obj_new_str(buf, (size_t)n);
}
static MP_DEFINE_CONST_FUN_OBJ_1(t_config_get_obj, t_config_get);

/* write_use(use, value) -> True when the write was SENT to the Modbus
 * module, False when it came inside the use's min_interval_ms (pacing is
 * the ordinary case, so it is an answer, not an exception). Any other
 * refusal raises. The module's own answer is in the router's write log. */
static mp_obj_t t_write_use(mp_obj_t use, mp_obj_t value)
{
    size_t len;
    const char *s = mp_obj_str_get_data(use, &len);
    int r = tower_write(s, (int)len, (const char *)0, 0,
                        mp_obj_get_float(value));

    if (r == TOWER_E_TOO_SOON)
        return mp_const_false;
    if (r < 0)
        raise_for(r, use);
    return mp_const_true;
}
static MP_DEFINE_CONST_FUN_OBJ_2(t_write_use_obj, t_write_use);

/* now_ms() -> int: milliseconds on a clock that never steps. */
static mp_obj_t t_now_ms(void)
{
    return mp_obj_new_int_from_ll(now_ms());
}
static MP_DEFINE_CONST_FUN_OBJ_0(t_now_ms_obj, t_now_ms);

#ifdef TOWER_PY_NET
/* --- the network (THE NETWORK above) ----------------------------------- */

/* net_connect(name, host="", port=0) -> handle. Its fate comes to app.py's
 * on_net(handle, event, why). RuntimeError at 8 open, ValueError for a
 * name or host the router cannot take. */
static mp_obj_t t_net_connect(size_t n_args, const mp_obj_t *args)
{
    size_t nl, hl = 0;
    const char *name = mp_obj_str_get_data(args[0], &nl);
    const char *host = n_args > 1 ? mp_obj_str_get_data(args[1], &hl) : "";
    int port = n_args > 2 ? mp_obj_get_int(args[2]) : 0;
    int r = tower_net_connect_n(name, (int)nl, host, (int)hl, port);

    if (r == TOWER_E_FULL)
        mp_raise_msg(&mp_type_RuntimeError, MP_ERROR_TEXT(
            "net_connect: 8 connections are open - close one first"));
    if (r < 0)
        mp_raise_msg_varg(&mp_type_ValueError, MP_ERROR_TEXT(
            "net_connect: %s is not a name the router takes"), name);
    return MP_OBJ_NEW_SMALL_INT(r);
}
static MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(t_net_connect_obj, 1, 3,
                                           t_net_connect);

/* net_send(handle, data) -> how many bytes were taken: fewer, or 0, when
 * the 64 KB buffer is full (on_net's WRITABLE says when to send the rest).
 * data is bytes or str. OSError once the connection has ended. */
static mp_obj_t t_net_send(mp_obj_t h, mp_obj_t data)
{
    mp_buffer_info_t b;
    int r;

    mp_get_buffer_raise(data, &b, MP_BUFFER_READ);
    r = tower_net_send(mp_obj_get_int(h), b.buf, (int)b.len);
    if (r == TOWER_E_CLOSED)
        mp_raise_OSError(MP_ENOTCONN);
    /* a full buffer is 0 taken, as this call's comment says: the runtime
     * answers TOWER_E_FULL, and a send loop is not the place for an
     * exception (the review of !895 - it raised "no such connection") */
    if (r == TOWER_E_FULL)
        return MP_OBJ_NEW_SMALL_INT(0);
    if (r < 0)
        mp_raise_ValueError(MP_ERROR_TEXT("net_send: no such connection"));
    return MP_OBJ_NEW_SMALL_INT(r);
}
static MP_DEFINE_CONST_FUN_OBJ_2(t_net_send_obj, t_net_send);

/* net_recv(handle, n=4096) -> bytes: what has come, up to n (at most
 * 8192); b"" for nothing yet - it never waits - and None once the
 * connection has ended. */
static mp_obj_t t_net_recv(size_t n_args, const mp_obj_t *args)
{
    static char buf[8192];
    int cap = n_args > 1 ? mp_obj_get_int(args[1]) : 4096;
    int r;

    if (cap < 1 || cap > (int)sizeof buf)
        cap = (int)sizeof buf;
    r = tower_net_recv(mp_obj_get_int(args[0]), buf, cap);
    if (r == TOWER_E_CLOSED)
        return mp_const_none;
    if (r < 0)
        mp_raise_ValueError(MP_ERROR_TEXT("net_recv: no such connection"));
    return mp_obj_new_bytes((const byte *)buf, (size_t)r);
}
static MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(t_net_recv_obj, 1, 2, t_net_recv);

/* net_close(handle) */
static mp_obj_t t_net_close(mp_obj_t h)
{
    tower_net_close(mp_obj_get_int(h));
    return mp_const_none;
}
static MP_DEFINE_CONST_FUN_OBJ_1(t_net_close_obj, t_net_close);

static void make_net(mp_obj_t m)
{
    static const struct {
        const char *name;
        int value;
    } ints[] = {
        { "CONNECTED", TOWER_NET_CONNECTED }, { "READABLE", TOWER_NET_READABLE },
        { "WRITABLE", TOWER_NET_WRITABLE }, { "CLOSED", TOWER_NET_CLOSED },
        { "REFUSED", TOWER_NET_REFUSED },
        { "R_NOT_LISTED", TOWER_NET_R_NOT_LISTED },
        { "R_BLOCKED", TOWER_NET_R_BLOCKED }, { "R_LIMIT", TOWER_NET_R_LIMIT },
        { "R_DATA", TOWER_NET_R_DATA }, { "R_OFF", TOWER_NET_R_OFF },
        { "R_DNS", TOWER_NET_R_DNS }, { "R_TIMEOUT", TOWER_NET_R_TIMEOUT },
        { "R_FAILED", TOWER_NET_R_FAILED }, { "R_IDLE", TOWER_NET_R_IDLE },
        { "R_PEER", TOWER_NET_R_PEER }, { "R_ERROR", TOWER_NET_R_ERROR },
        { "R_NO_TLS", TOWER_NET_R_NO_TLS }, { "R_TLS", TOWER_NET_R_TLS },
        { "R_NO_CA", TOWER_NET_R_NO_CA },
    };

    mp_store_attr(m, qstr_from_str("net_connect"),
                  MP_OBJ_FROM_PTR(&t_net_connect_obj));
    mp_store_attr(m, qstr_from_str("net_send"),
                  MP_OBJ_FROM_PTR(&t_net_send_obj));
    mp_store_attr(m, qstr_from_str("net_recv"),
                  MP_OBJ_FROM_PTR(&t_net_recv_obj));
    mp_store_attr(m, qstr_from_str("net_close"),
                  MP_OBJ_FROM_PTR(&t_net_close_obj));
    for (size_t i = 0; i < sizeof ints / sizeof ints[0]; i++)
        mp_store_attr(m, qstr_from_str(ints[i].name),
                      MP_OBJ_NEW_SMALL_INT(ints[i].value));
}
#endif

#ifdef TOWER_PY_PUB
/* publish(key, value) -> True when it went (or an "on change" key's value
 * is the one it last sent), False when it came too soon and was dropped -
 * pacing is the ordinary case, as write_use's. A key app.toml does not
 * list, or a value that is not a finite number, raises. */
static mp_obj_t t_publish(mp_obj_t key, mp_obj_t value)
{
    size_t len;
    const char *s = mp_obj_str_get_data(key, &len);
    int r = tower_publish_n(s, (int)len, mp_obj_get_float(value));

    if (r == TOWER_E_TOO_SOON)
        return mp_const_false;
    if (r == TOWER_E_REFUSED)
        mp_raise_msg_varg(&mp_type_ValueError, MP_ERROR_TEXT(
            "publish: %s is not a [[publish]] key app.toml lists"), s);
    if (r == TOWER_E_BAD_ARG)
        mp_raise_msg_varg(&mp_type_ValueError, MP_ERROR_TEXT(
            "publish: %s needs a finite number"), s);
    if (r < 0)
        raise_for(r, key);
    return mp_const_true;
}
static MP_DEFINE_CONST_FUN_OBJ_2(t_publish_obj, t_publish);
#endif

static void make_module(void)
{
    static const struct {
        const char *name;
        int value;
    } ints[] = {
        { "GOOD", TOWER_GOOD }, { "STALE", TOWER_STALE }, { "BAD", TOWER_BAD },
        { "DEBUG", TOWER_DEBUG }, { "INFO", TOWER_INFO },
        { "WARN", TOWER_WARN }, { "ERROR", TOWER_ERROR },
    };
    mp_obj_t m = mp_obj_new_module(qstr_from_str("tower"));

    mp_store_attr(m, qstr_from_str("log"), MP_OBJ_FROM_PTR(&t_log_obj));
    mp_store_attr(m, qstr_from_str("tag_get"), MP_OBJ_FROM_PTR(&t_tag_get_obj));
    mp_store_attr(m, qstr_from_str("tag_read"),
                  MP_OBJ_FROM_PTR(&t_tag_read_obj));
    mp_store_attr(m, qstr_from_str("tag_publish"),
                  MP_OBJ_FROM_PTR(&t_tag_publish_obj));
    mp_store_attr(m, qstr_from_str("config_get"),
                  MP_OBJ_FROM_PTR(&t_config_get_obj));
    mp_store_attr(m, qstr_from_str("write_use"),
                  MP_OBJ_FROM_PTR(&t_write_use_obj));
    mp_store_attr(m, qstr_from_str("now_ms"), MP_OBJ_FROM_PTR(&t_now_ms_obj));
    for (size_t i = 0; i < sizeof ints / sizeof ints[0]; i++)
        mp_store_attr(m, qstr_from_str(ints[i].name),
                      MP_OBJ_NEW_SMALL_INT(ints[i].value));
#ifdef TOWER_PY_NET
    make_net(m);
#endif
#ifdef TOWER_PY_PUB
    mp_store_attr(m, qstr_from_str("publish"),
                  MP_OBJ_FROM_PTR(&t_publish_obj));
#endif
}

/* --- the two calls a router makes ---------------------------------------- */

/* app.py's global `name`, or NULL when it defines none. */
static mp_obj_t global(const char *name)
{
    mp_map_elem_t *e = mp_map_lookup(&mp_globals_get()->map,
                                     MP_OBJ_NEW_QSTR(qstr_from_str(name)),
                                     MP_MAP_LOOKUP);
    return e ? e->value : MP_OBJ_NULL;
}

static void start_failed(const char *why)
{
    flush_line();
    tower_log(TOWER_ERROR, why, (int)strlen(why));
    __builtin_trap();
}

TOWER_EXPORT(app_init) void app_init(void)
{
    nlr_buf_t nlr;
    int top;

    __wasm_call_ctors();
    mp_stack_set_top(&top);
    mp_stack_set_limit(TOWER_PY_STACK_LIMIT);
    gc_init(tower_heap, tower_heap + tower_heap_len);
    mp_init();
    MP_STATE_MEM(gc_auto_collect_enabled) = 0;
    make_module();
    in_call = 1;
    if (nlr_push(&nlr) == 0) {
        mp_module_context_t *ctx = m_new_obj(mp_module_context_t);
        mp_compiled_module_t cm;
        mp_obj_t init;

        ctx->module.globals = mp_globals_get();
        cm.context = ctx;
        mp_raw_code_load_mem(tower_app_mpy, tower_app_mpy_len, &cm);
        mp_call_function_0(mp_make_function_from_proto_fun(cm.rc, ctx,
                                                           MP_OBJ_NULL));
        if ((init = global("init")) != MP_OBJ_NULL)
            mp_call_function_0(init);
        nlr_pop();
    } else {
        log_exception(MP_OBJ_FROM_PTR(nlr.ret_val));
        start_failed("app.py did not start (the traceback is above)");
    }
    in_call = 0;
    if (global("tick") == MP_OBJ_NULL)
        start_failed("app.py defines no tick(): a router calls it every "
                     "tick_ms");
    between_calls();
}

TOWER_EXPORT(app_tick) void app_tick(void)
{
    nlr_buf_t nlr;
    int top;

    mp_stack_set_top(&top);
    in_call = 1;
    if (nlr_push(&nlr) == 0) {
        mp_call_function_0(global("tick"));
        nlr_pop();
    } else {
        log_exception(MP_OBJ_FROM_PTR(nlr.ret_val));
    }
    in_call = 0;
    between_calls();
}

#ifdef TOWER_PY_NET
/* A connection's event, to app.py's on_net(handle, event, why) when it
 * defines one (a module that imports the network calls must export
 * app_on_net). An exception is logged as one from tick() is. */
TOWER_EXPORT(app_on_net) void app_on_net(int h, int event, int why)
{
    nlr_buf_t nlr;
    int top;
    mp_obj_t f = global("on_net");

    if (f == MP_OBJ_NULL)
        return;
    mp_stack_set_top(&top);
    in_call = 1;
    if (nlr_push(&nlr) == 0) {
        mp_obj_t a[3] = { MP_OBJ_NEW_SMALL_INT(h), MP_OBJ_NEW_SMALL_INT(event),
                          MP_OBJ_NEW_SMALL_INT(why) };
        mp_call_function_n_kw(f, 3, 0, a);
        nlr_pop();
    } else {
        log_exception(MP_OBJ_FROM_PTR(nlr.ret_val));
    }
    in_call = 0;
    between_calls();
}
#endif
