/* SPDX-License-Identifier: Apache-2.0 */
/* tower.h - writing a Tower App in C, host API version 1.
 *
 * An App is a WebAssembly module that runs under edge-runtime on every
 * Tower device family, on WAMR's classic interpreter. It
 * reads and publishes TAGS - the runtime's named values. It opens no file
 * and no port; at app.toml api 3 the router opens the connections its
 * [[network]] tables list, for it. These functions are everything it can
 * do, and the host checks every call against the App's app.toml. Host API
 * version 1 is the same for every app.toml api (1, 2 and 3).
 *
 * BUILD with wasi-sdk's clang and no libc (agent-c/apps-sdk/build.sh does
 * this for the samples):
 *
 *   clang --target=wasm32-wasip1 -O2 -nostdlib -ffreestanding \
 *         -Wl,--no-entry -Wl,-z,stack-size=8192 \
 *         -Wl,--initial-memory=131072 -Wl,--compress-relocations \
 *         -Wl,--strip-all -o app.wasm app.c
 *
 * --compress-relocations matters to an App that calls through a function
 * pointer: without it the linker leaves call_indirect's table index as a
 * five-byte number, which the router's engine (no reference types) refuses
 * to load. `tower-app build` passes it, and `tower-app check` refuses a
 * module built without it.
 *
 * The module must import nothing but these functions (a WASI import, or
 * anything else, is refused when the App loads) and export:
 *
 *   void app_init(void)                       once, after loading
 *   void app_tick(void)                       every tick_ms (app.toml)
 *   void app_on_tag(int handle, int name_len, double v, int q)   optional:
 *       a tag the App subscribed to has a new value. handle is what
 *       tag_subscribe returned; the tag's name is in the buffer given to
 *       tag_subscribe (name_len is its full length, which is more than the
 *       buffer when it was cut); q is its quality.
 *   void app_on_config(void)                  optional (edge-runtime
 *       1.2.0 or newer; an older one never calls it, and the App
 *       loads there too): Tower changed this App's settings on this
 *       router, and config_get now hands over the new values. Called once
 *       per change, between the App's other calls and never inside one.
 *       An App that does not export it is restarted onto its new settings
 *       instead, and every App is restarted when what changed is not only
 *       its settings - its uses, their ranges, its equipment.
 *   void app_on_reply(int ask, int status, double v)   needed with
 *       read_now or write_req: the answer to an ask (see read_now).
 *   void app_on_net(int handle, int event, int why)    needed with the
 *       net_ calls: what happened to a connection (see net_connect).
 *
 * NAMES. At app.toml api 2 and 3 an App names what it reads and writes by its
 * [[uses]] names - "level", "speed_set" - never by a tag: the router maps
 * each use to a tag or a register of its own equipment, from what Tower
 * approved for it, and a use it maps to nothing reads as TOWER_E_NONE.
 * At api 1 (deprecated) a name is the runtime's tag name without "tag.",
 * "pump1.freq", and an App reads only what its app.toml reads patterns
 * match. Either way an App publishes only under app.<its name>. - so App
 * "tank-alarm" publishes "app.tank-alarm.high". Those tags stay on the
 * router: to send a value to the customer's dashboards, list it in
 * [[publish]] (api 3) and call publish. Every refusal is a negative number
 * below.
 *
 * YOUR OWN PUBLISHES. tag_get on a name the App may publish answers the
 * value it last published - it need not be in reads. app_on_tag is never
 * called for the App's own publishes, even where its reads and a
 * subscription cover the name.
 *
 * BAD BUFFERS. A pointer or a length that reaches outside the App's own
 * memory is answered with TOWER_E_BAD_ARG (log simply does nothing); it
 * never ends the App.
 *
 * LIMITS. Memory is capped at memory_pages: memory.grow past it returns -1,
 * and an App that then reads or writes outside its memory traps. An App
 * that runs longer than its tick budget in one call, or traps, is ended -
 * only that App - and started again after a growing delay; five ends in
 * ten minutes park it until the host restarts. A module that starts with
 * more memory than memory_pages, or has a start function, is refused.
 * At most 256 publishes and 20 log lines a tick.
 */
#ifndef TOWER_APP_H
#define TOWER_APP_H

#define TOWER_API_VERSION 1

/* Quality of a value. */
#define TOWER_GOOD   0
#define TOWER_STALE  1
#define TOWER_BAD    2

/* Refusals (agent-c/src/runtime/apps.h APP_E_*, the same numbers). */
#define TOWER_E_NONE        (-1)   /* no value yet, a use mapped to nothing, no such config key */
#define TOWER_E_REFUSED     (-2)   /* not a declared use (api 1: outside reads), or outside app.<name>. */
#define TOWER_E_NOT_NUMBER  (-3)   /* the tag holds a string */
#define TOWER_E_FULL        (-4)   /* a host limit was reached */
#define TOWER_E_BAD_ARG     (-5)   /* not a tag name, or a bad buffer */
#define TOWER_E_RANGE       (-6)   /* a write outside its allowed range */
#define TOWER_E_TOO_SOON    (-7)   /* a write inside its min_interval_ms, or a read, store or publish too soon */
#define TOWER_E_FAILED      (-8)   /* app_on_reply: the module said no */
#define TOWER_E_NO_ANSWER   (-9)   /* app_on_reply: no answer in 10 s */
#define TOWER_E_CLOSED      (-10)  /* api 3: the connection has ended */

/* Log levels. */
#define TOWER_DEBUG  0
#define TOWER_INFO   1
#define TOWER_WARN   2
#define TOWER_ERROR  3

#define TOWER_IMPORT(name) \
    __attribute__((import_module("tower"), import_name(#name)))
#define TOWER_EXPORT(name) __attribute__((export_name(#name)))

/* The last value of a tag: its quality, with *out set (NaN for a null), or
 * a TOWER_E_*. At api 2 and 3, name is a [[uses]] name: TOWER_E_NONE when this
 * router maps it to nothing, TOWER_E_REFUSED for a raw tag or a name the
 * manifest does not declare. A use's value is TOWER_GOOD or TOWER_BAD,
 * never TOWER_STALE, and carries no time: note now_ms when app_on_tag
 * hands you a new one, or ask read_now. */
TOWER_IMPORT(tag_get)
int tag_get(const char *name, int len, double *out);

/* Call app_on_tag for every new value of a tag, or of every tag a pattern
 * ("pump1.>", "*.freq") matches, with its name written into namebuf. A
 * handle >= 0, or a TOWER_E_*. At most 32 subscriptions. At api 2 and 3, pattern
 * is a [[uses]] name and app_on_tag is handed that NAME, never the tag; a
 * use this router maps to nothing gives a handle that never fires. */
TOWER_IMPORT(tag_subscribe)
int tag_subscribe(const char *pattern, int len, char *namebuf, int cap);

/* Publish a value with a quality. A NaN or an infinity goes out as null
 * with quality bad. 0, or a TOWER_E_*: TOWER_E_REFUSED for a name the App
 * may not publish, and for app.<its name>.<key> of a [[publish]] key, which
 * only tower_publish sends. */
TOWER_IMPORT(tag_publish)
int tag_publish(const char *name, int len, double v, int quality);

TOWER_IMPORT(log)
void tower_log(int level, const char *text, int len);

/* Milliseconds on a clock that never steps: it counts from the router's
 * start, and setting the router's date or time does not move it. Use it to
 * time things, never as a date. */
TOWER_IMPORT(now_ms)
long long now_ms(void);

/* The [config] value of key, as text, into buf: its length (more than cap
 * when cut, and then not NUL-terminated), or TOWER_E_NONE. At api 2 and 3 it is
 * the value Tower set for this router or fleet, else the [[config]]
 * default: a number as written, true or false, the text, or a duration in
 * whole milliseconds. A change Tower delivers reaches a running App: in
 * app_on_config when it exports that, by a restart when not. */
TOWER_IMPORT(config_get)
int config_get(const char *key, int len, char *buf, int cap);

/* api 1 (deprecated; at api 2 and 3 use tower_write_use below): write `value`
 * to `reg`, a register of the equipment Tower bound `role` to on this
 * router. The App's app.toml must list it under [[writes]],
 * with any min, max and min_interval_ms, and the router's grant must give
 * it - which Tower writes when it installs the App, and may narrow but
 * never widen what app.toml lists. 0 means the write was SENT to the
 * Modbus module, which checks the equipment's profile again; its answer is
 * logged on rt.apps.<name>.write, and is not returned here. A refusal is
 * TOWER_E_REFUSED (not listed, not granted), TOWER_E_RANGE,
 * TOWER_E_TOO_SOON, TOWER_E_BAD_ARG (not a number, a bad buffer) or
 * TOWER_E_FULL (16 writes in this tick). Every write within the tick's 16,
 * sent or refused, is in that log, and the first refused past them; the
 * rest of that tick's are only answered. */
TOWER_IMPORT(write)
int tower_write(const char *role, int rlen, const char *reg, int reglen,
                double value);

#define TOWER_WRITE(role, reg, v) \
    tower_write((role), tower_strlen(role), (reg), tower_strlen(reg), (v))

/* --- small helpers, since an App links no libc ----------------------------
 */

static inline int tower_strlen(const char *s)
{
    int n = 0;
    while (s[n])
        n++;
    return n;
}

/* api 2: write `value` through the [[uses]] name `use`, one with access =
 * "write". The same import as api 1's write, with the register empty: the
 * router finds the register this use maps to on its equipment. 0 means the
 * write was SENT, as above; a refusal is TOWER_E_RANGE (outside the use's
 * range or this router's narrower one), TOWER_E_TOO_SOON (inside its
 * min_interval_ms), TOWER_E_REFUSED (a read use, a name the manifest does
 * not declare, or a use this router maps to nothing) or TOWER_E_BAD_ARG
 * (api 1's role and register, at api 2 and 3). The write log holds them as
 * above: every write within the tick's 16, and the first one past them. */
static inline int tower_write_use(const char *use, double value)
{
    return tower_write(use, tower_strlen(use), (const char *)0, 0, value);
}

/* --- asks and the store (api 2 and 3; edge-runtime 1.1 or newer) ------
 *
 * An App that imports any of the four below runs only on a router whose
 * edge-runtime has them, and Tower installs it only there. An App that
 * calls read_now or write_req must export
 *
 *   void app_on_reply(int ask, int status, double v)
 *
 * which the host calls once for every ask, between the App's other calls
 * and never inside one: status 0 with v the value read (read_now) or read
 * back (write_req; NaN when the module read nothing back),
 * TOWER_E_FAILED when the module answered that the read or the write
 * failed (v the read-back, or NaN), TOWER_E_NO_ANSWER when nothing came
 * within 10 s. A module that asks and does not export it is refused. */

/* A fresh read of the [[uses]] name `use`, which the Modbus module makes
 * between its polls: an ask's number > 0, answered in app_on_reply, or
 * TOWER_E_REFUSED (not a use, a use this router maps to nothing, or no
 * app_on_reply), TOWER_E_TOO_SOON (this use's read is not answered yet, or
 * was asked less than 500 ms ago), TOWER_E_FULL (two reads unanswered,
 * eight this tick, or sixteen asks of every kind) or TOWER_E_BAD_ARG. A
 * read holds the Modbus module for one transaction - a drive that does
 * not answer, for its whole timeout - so ask only what you need. Its value
 * is yours alone: tag_get and app_on_tag go on serving the polls. */
TOWER_IMPORT(read_now)
int tower_read_now_n(const char *use, int len);

/* tower_write_use with the Modbus module's answer: the same gates, the
 * same write log, and an ask's number > 0 that app_on_reply answers with
 * the module's read-back of the register - or a refusal as
 * tower_write_use's, or TOWER_E_FULL when sixteen asks are unanswered. */
TOWER_IMPORT(write_req)
int tower_write_req_n(const char *use, int len, double value);

/* A number this App stored under `key` (1 to 31 of A-Z a-z 0-9 _ . -): 0
 * with *out set, or TOWER_E_NONE when it stored none. */
TOWER_IMPORT(store_get)
int tower_store_get_n(const char *key, int len, double *out);

/* Store `value` under `key` for every later start of this App - a restart,
 * a reboot, a new version: it is on the router's storage before this
 * returns. 0, TOWER_E_FULL (sixteen keys, four changes this tick, or the
 * storage failed - logged), TOWER_E_TOO_SOON (this key's value changed
 * less than a minute ago in this run: nothing stored, try again later)
 * or TOWER_E_BAD_ARG (a bad key, or not a finite number). Storing the
 * value a key already holds writes nothing and is never too soon, so
 * calling it every tick costs nothing; a key changes at most once a
 * minute, so the router's flash is not worn - store a state, not a
 * measurement. */
TOWER_IMPORT(store_set)
int tower_store_set_n(const char *key, int len, double value);

static inline int tower_read_now(const char *use)
{
    return tower_read_now_n(use, tower_strlen(use));
}

static inline int tower_write_req(const char *use, double value)
{
    return tower_write_req_n(use, tower_strlen(use), value);
}

static inline int tower_store_get(const char *key, double *out)
{
    return tower_store_get_n(key, tower_strlen(key), out);
}

static inline int tower_store_set(const char *key, double value)
{
    return tower_store_set_n(key, tower_strlen(key), value);
}

/* --- the network (api 3; edge-runtime 1.2.0 or newer) -----------------
 *
 * An App connects out to the places its app.toml's [[network]] tables
 * list, by the table's NAME - never by an address - and only while Tower
 * has turned the network on for it on that router. The router resolves
 * the name, checks every address (never the router itself, its local
 * networks, a VPN or Tower), opens the socket, does TLS for a "tls" entry
 * and counts every byte against the month's data limit. Nothing here
 * waits: a connect returns a handle at once and its fate comes in
 * app_on_net, which an App that connects must export:
 *
 *   void app_on_net(int handle, int event, int why)
 *
 * event one of TOWER_NET_* below, why a TOWER_NET_R_* for closed and
 * refused (0 otherwise). It is called between the App's other calls and
 * never inside one. An App that imports any of the four below runs only
 * on a router whose edge-runtime has them, and Tower installs it only
 * there. Limits: 8 connections open, 4 new a minute, 10 s to connect, 10
 * minutes idle, 64 KB queued per connection, 8 KB a UDP datagram. */

/* What happened to a connection: app_on_net's second argument. */
#define TOWER_NET_CONNECTED  1   /* open (tls: the certificate trusted) */
#define TOWER_NET_READABLE   2   /* bytes are waiting for tower_net_recv */
#define TOWER_NET_WRITABLE   3   /* the send buffer has room again */
#define TOWER_NET_CLOSED     4   /* it ended; why says how */
#define TOWER_NET_REFUSED    5   /* it never opened; why says why */

/* Why a connection was refused or closed: app_on_net's third argument. */
#define TOWER_NET_R_NONE        0
#define TOWER_NET_R_NOT_LISTED  1   /* no such entry, or outside it */
#define TOWER_NET_R_BLOCKED     2   /* every address is one no App reaches, or an open one's route moved */
#define TOWER_NET_R_LIMIT       3   /* 4 new connections a minute */
#define TOWER_NET_R_DATA        4   /* the month's data limit */
#define TOWER_NET_R_OFF         5   /* the network is off for this App here */
#define TOWER_NET_R_DNS         6   /* the name did not resolve */
#define TOWER_NET_R_TIMEOUT     7   /* no connection within 10 s */
#define TOWER_NET_R_FAILED      8   /* every address refused it */
#define TOWER_NET_R_IDLE        9   /* nothing moved for 10 minutes */
#define TOWER_NET_R_PEER        10  /* the far end closed */
#define TOWER_NET_R_ERROR       11  /* the connection failed once open */
#define TOWER_NET_R_NO_TLS      12  /* a tls entry on a runtime without TLS */
#define TOWER_NET_R_TLS         13  /* the handshake or the certificate */
#define TOWER_NET_R_NO_CA       14  /* no CA bundle on the router, no ca pin */

/* Start a connection to the [[network]] table `name`: a handle > 0 at
 * once, or TOWER_E_BAD_ARG (no name, a bad buffer) or TOWER_E_FULL (8
 * open). host "" (hlen 0) is the table's host; a table that names a
 * network or a port range wants the one to use. port 0 is a single-port
 * table's port. Every other refusal - not listed, blocked, off, a limit -
 * comes as TOWER_NET_REFUSED in app_on_net. */
TOWER_IMPORT(net_connect)
int tower_net_connect_n(const char *name, int nlen, const char *host,
                        int hlen, int port);

/* Queue len bytes (for udp: one datagram): how many were taken - for tcp
 * and tls fewer than len when the 64 KB buffer had room for only part -
 * TOWER_E_FULL when it has no room (for udp: not for the whole datagram;
 * TOWER_NET_WRITABLE says when to try again), TOWER_E_CLOSED once it
 * ended, or TOWER_E_BAD_ARG.
 * Bytes queued before TOWER_NET_CONNECTED go out once it connects. */
TOWER_IMPORT(net_send)
int tower_net_send(int handle, const void *buf, int len);

/* What has come, up to cap bytes (udp: one datagram): its length, 0 for
 * nothing yet - never waits - TOWER_E_CLOSED once it ended, or
 * TOWER_E_BAD_ARG. */
TOWER_IMPORT(net_recv)
int tower_net_recv(int handle, void *buf, int cap);

/* End the connection and free the handle: 0, or TOWER_E_BAD_ARG. */
TOWER_IMPORT(net_close)
int tower_net_close(int handle);

/* tower_net_connect_n to the table's own host and port. */
static inline int tower_net_connect(const char *name)
{
    return tower_net_connect_n(name, tower_strlen(name), (const char *)0, 0,
                               0);
}

/* --- publish to the platform (api 3; edge-runtime 1.2.0 or newer) --------
 *
 * An App sends a value to the customer's dashboards by its app.toml's
 * [[publish]] key - no [[network]] table, no TLS and no retries of its
 * own: the router sends it as the platform key app_<App name>.<key>.
 *
 *   [[publish]]
 *   key = "tank_level_pct"
 *   label = "Tank level"
 *   unit = "%"
 *   every = "1m"        at most this often; none: on change
 *
 * An App that calls it runs only on a router whose edge-runtime has it,
 * and Tower installs it only there; one that calls it and lists no
 * [[publish]] is refused by tower-app check and by Tower. */

/* Send value to the platform as the [[publish]] key `key`: 0 when it
 * went, or when a key with no every is given the value it last sent;
 * TOWER_E_TOO_SOON when it came inside the key's every - or, a key with
 * none, within a second of its last change - and was dropped (counted,
 * never kept: publish again); TOWER_E_REFUSED for a key app.toml does not
 * list; TOWER_E_BAD_ARG for a value that is not a finite number. Calling
 * it every tick is fine: the router sends no more than the table allows. */
TOWER_IMPORT(publish)
int tower_publish_n(const char *key, int len, double value);

/* tower_publish_n with a NUL-terminated key. */
static inline int tower_publish(const char *key, double value)
{
    return tower_publish_n(key, tower_strlen(key), value);
}

#define TAG_GET(name, out)       tag_get((name), tower_strlen(name), (out))
#define TAG_PUBLISH(name, v, q)  tag_publish((name), tower_strlen(name), (v), (q))
#define TOWER_LOG(level, text)   tower_log((level), (text), tower_strlen(text))

/* A decimal number at s: digits, one '.', a leading '-'. NaN when s is not
 * one. It reads NO exponent, so "1e-05" is NaN: new code reads a setting
 * with tower_strtod below. Kept as it is because the committed pump-guard
 * 1.0.0 packages carry the module built with it, byte for byte (MR !583
 * review #1). */
static inline double tower_atof(const char *s, int len)
{
    double v = 0.0, scale = 1.0;
    int i = 0, neg = 0, dot = 0, digits = 0;
    if (i < len && s[i] == '-') {
        neg = 1;
        i++;
    }
    for (; i < len; i++) {
        char c = s[i];
        if (c == '.' && !dot) {
            dot = 1;
            continue;
        }
        if (c < '0' || c > '9')
            return __builtin_nan("");
        digits++;
        if (dot) {
            scale /= 10.0;
            v += (c - '0') * scale;
        } else {
            v = v * 10.0 + (c - '0');
        }
    }
    if (!digits)
        return __builtin_nan("");
    return neg ? -v : v;
}

/* A number at s as config_get hands one over: digits, one '.', a leading
 * '-', and an exponent, e or E with an optional sign and its digits -
 * Tower writes a number setting such as 0.00001 as "1e-05" (MR !583
 * review #1). NaN when s is not one. Close, not exact: each digit and the
 * power of ten are rounded as they are taken, so the result can differ
 * from strtod's by a few units in the last place - up to 3 measured for a
 * setting of up to 6 significant digits, up to 12 for a long or very large
 * one (MR !583 round 2). Never compare a setting for equality; past 1e308
 * it is infinity, below 1e-308 0. */
static inline double tower_strtod(const char *s, int len)
{
    double v = 0.0, scale = 1.0, p = 1.0;
    int i = 0, neg = 0, dot = 0, digits = 0, e = 0, eneg = 0, edigits = 0;
    if (i < len && s[i] == '-') {
        neg = 1;
        i++;
    }
    for (; i < len; i++) {
        char c = s[i];
        if (c == '.' && !dot) {
            dot = 1;
            continue;
        }
        if ((c == 'e' || c == 'E') && digits)
            break;
        if (c < '0' || c > '9')
            return __builtin_nan("");
        digits++;
        if (dot) {
            scale /= 10.0;
            v += (c - '0') * scale;
        } else {
            v = v * 10.0 + (c - '0');
        }
    }
    if (!digits)
        return __builtin_nan("");
    if (i < len) {
        i++;                                    /* the e */
        if (i < len && (s[i] == '-' || s[i] == '+'))
            eneg = s[i++] == '-';
        for (; i < len; i++) {
            if (s[i] < '0' || s[i] > '9')
                return __builtin_nan("");
            edigits++;
            if (e < 400)                        /* past it: 0 or infinity */
                e = e * 10 + (s[i] - '0');
        }
        if (!edigits)
            return __builtin_nan("");
        if (e > 400)
            e = 400;
        while (e--)
            p *= 10.0;
        v = eneg ? v / p : v * p;
    }
    return neg ? -v : v;
}

#endif /* TOWER_APP_H */
