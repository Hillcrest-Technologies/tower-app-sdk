# Host API reference

<!-- Generated from tower.h by docs/apps/gen_api.py. Do not edit this page: change tower.h's comments and run the script. -->

Host API version **1**: 11 functions, 16 constants, 12 helpers, all from `tower.h`, the header the SDK ships. In Rust, the `tower-app` crate wraps the same functions with the same numbers (see [Getting started](getting-started.md#rust)).

## About the API

tower.h - writing a Tower App in C, host API version 1.

An App is a WebAssembly module that runs under the Tower runtime on every router family Tower manages, on a WebAssembly interpreter. It
reads and publishes TAGS - the runtime's named values - and never opens a
port, a file or a socket: these functions are everything it can do, and
the host checks every call against the App's app.toml.

BUILD with wasi-sdk's clang and no libc:

```
clang --target=wasm32-wasip1 -O2 -nostdlib -ffreestanding \
      -Wl,--no-entry -Wl,-z,stack-size=8192 \
      -Wl,--initial-memory=131072 -Wl,--compress-relocations \
      -Wl,--strip-all -o app.wasm app.c
```

--compress-relocations matters to an App that calls through a function
pointer: without it the linker leaves call\_indirect's table index as a
five-byte number, which the router's engine (no reference types) refuses
to load. `tower-app build` passes it, and `tower-app check` refuses a
module built without it.

The module must import nothing but these functions (a WASI import, or
anything else, is refused when the App loads) and export:

```
void app_init(void)                       once, after loading
void app_tick(void)                       every tick_ms (app.toml)
void app_on_tag(int handle, int name_len, double v, int q)   optional:
    a tag the App subscribed to has a new value. handle is what
    tag_subscribe returned; the tag's name is in the buffer given to
    tag_subscribe (name_len is its full length, which is more than the
    buffer when it was cut); q is its quality.
```

**NAMES.** At app.toml api 2 an App names what it reads and writes by its
\[\[uses\]\] names - "level", "speed\_set" - never by a tag: the router maps
each use to a tag or a register of its own equipment, from what Tower
approved for it, and a use it maps to nothing reads as TOWER\_E\_NONE.
At api 1 (deprecated) a name is the runtime's tag name without "tag.",
"pump1.freq", and an App reads only what its app.toml reads patterns
match. Either way an App publishes only under app.&lt;its name&gt;. - so App
"pump-guard" publishes "app.pump-guard.alarm". Every refusal is a
negative number below.

**YOUR OWN PUBLISHES.** tag\_get on a name the App may publish answers the
value it last published - it need not be in reads. app\_on\_tag is never
called for the App's own publishes, even where its reads and a
subscription cover the name.

**BAD BUFFERS.** A pointer or a length that reaches outside the App's own
memory is answered with TOWER\_E\_BAD\_ARG (log simply does nothing); it
never ends the App.

**LIMITS.** Memory is capped at memory\_pages: memory.grow past it returns -1,
and an App that then reads or writes outside its memory traps. An App
that runs longer than its tick budget in one call, or traps, is ended -
only that App - and started again after a growing delay; five ends in
ten minutes park it until the host restarts. A module that starts with
more memory than memory\_pages, or has a start function, is refused.
At most 256 publishes and 20 log lines a tick.

## Functions

### `tag_get`

```c
int tag_get(const char *name, int len, double *out);
```

The last value of a tag: its quality, with \*out set (NaN for a null), or
a TOWER\_E\_\*. At api 2, name is a \[\[uses\]\] name: TOWER\_E\_NONE when this
router maps it to nothing, TOWER\_E\_REFUSED for a raw tag or a name the
manifest does not declare.

### `tag_subscribe`

```c
int tag_subscribe(const char *pattern, int len, char *namebuf, int cap);
```

Call app\_on\_tag for every new value of a tag, or of every tag a pattern
("pump1.&gt;", "\*.freq") matches, with its name written into namebuf. A
handle &gt;= 0, or a TOWER\_E\_\*. At most 32 subscriptions. At api 2, pattern
is a \[\[uses\]\] name and app\_on\_tag is handed that NAME, never the tag; a
use this router maps to nothing gives a handle that never fires.

### `tag_publish`

```c
int tag_publish(const char *name, int len, double v, int quality);
```

Publish a value with a quality. A NaN or an infinity goes out as null
with quality bad. 0, or a TOWER\_E\_\*.

### `log`

```c
void tower_log(int level, const char *text, int len);
```

### `now_ms`

```c
long long now_ms(void);
```

Milliseconds on a clock that never steps (not the wall clock).

### `config_get`

```c
int config_get(const char *key, int len, char *buf, int cap);
```

The \[config\] value of key, as text, into buf: its length (more than cap
when cut, and then not NUL-terminated), or TOWER\_E\_NONE. At api 2 it is
the value Tower set for this router or fleet, else the \[\[config\]\]
default: a number as written, true or false, the text, or a duration in
whole milliseconds.

### `write`

```c
int tower_write(const char *role, int rlen, const char *reg, int reglen,
                double value);
```

api 1 (deprecated; at api 2 use tower\_write\_use below): write `value`
to `reg`, a register of the equipment Tower bound `role` to on this
router. The App's app.toml must list it under \[\[writes\]\],
with any min, max and min\_interval\_ms, and the router's grant must give
it - which Tower writes when it installs the App, and may narrow but
never widen what app.toml lists. 0 means the write was SENT to the
Modbus module, which checks the equipment's profile again; its answer goes
to the router's write log for the App, and is not returned here. A refusal is
TOWER\_E\_REFUSED (not listed, not granted), TOWER\_E\_RANGE,
TOWER\_E\_TOO\_SOON, TOWER\_E\_BAD\_ARG (not a number, a bad buffer) or
TOWER\_E\_FULL (16 writes in this tick). Every write within the tick's 16,
sent or refused, is in that log, and the first refused past them; the
rest of that tick's are only answered.

### `read_now`

```c
int tower_read_now_n(const char *use, int len);
```

A fresh read of the \[\[uses\]\] name `use`, which the Modbus module makes
between its polls: an ask's number &gt; 0, answered in app\_on\_reply, or
TOWER\_E\_REFUSED (not a use, a use this router maps to nothing, or no
app\_on\_reply), TOWER\_E\_TOO\_SOON (this use's read is not answered yet, or
was asked less than 500 ms ago), TOWER\_E\_FULL (two reads unanswered,
eight this tick, or sixteen asks of every kind) or TOWER\_E\_BAD\_ARG. A
read holds the Modbus module for one transaction - a drive that does
not answer, for its whole timeout - so ask only what you need. Its value
is yours alone: tag\_get and app\_on\_tag go on serving the polls.

### `write_req`

```c
int tower_write_req_n(const char *use, int len, double value);
```

tower\_write\_use with the Modbus module's answer: the same gates, the
same write log, and an ask's number &gt; 0 that app\_on\_reply answers with
the module's read-back of the register - or a refusal as
tower\_write\_use's, or TOWER\_E\_FULL when sixteen asks are unanswered.

### `store_get`

```c
int tower_store_get_n(const char *key, int len, double *out);
```

A number this App stored under `key` (1 to 31 of A-Z a-z 0-9 \_ . -): 0
with \*out set, or TOWER\_E\_NONE when it stored none.

### `store_set`

```c
int tower_store_set_n(const char *key, int len, double value);
```

Store `value` under `key` for every later start of this App - a restart,
a reboot, a new version: it is on the router's storage before this
returns. 0, TOWER\_E\_FULL (sixteen keys, four changes this tick, or the
storage failed - logged), TOWER\_E\_TOO\_SOON (this key's value changed
less than a minute ago in this run: nothing stored, try again later)
or TOWER\_E\_BAD\_ARG (a bad key, or not a finite number). Storing the
value a key already holds writes nothing and is never too soon, so
calling it every tick costs nothing; a key changes at most once a
minute, so the router's flash is not worn - store a state, not a
measurement.

## Constants

### Quality of a value

| Name | Value | Meaning |
|---|---|---|
| `TOWER_GOOD` | 0 |  |
| `TOWER_STALE` | 1 |  |
| `TOWER_BAD` | 2 |  |

### Refusals

| Name | Value | Meaning |
|---|---|---|
| `TOWER_E_NONE` | -1 | no value yet, no such config key |
| `TOWER_E_REFUSED` | -2 | outside reads, or outside app.&lt;name&gt;. |
| `TOWER_E_NOT_NUMBER` | -3 | the tag holds a string |
| `TOWER_E_FULL` | -4 | a host limit was reached |
| `TOWER_E_BAD_ARG` | -5 | not a tag name, or a bad buffer |
| `TOWER_E_RANGE` | -6 | a write outside its allowed range |
| `TOWER_E_TOO_SOON` | -7 | a write inside its min\_interval\_ms |
| `TOWER_E_FAILED` | -8 | app\_on\_reply: the module said no |
| `TOWER_E_NO_ANSWER` | -9 | app\_on\_reply: no answer in 10 s |

### Log levels

| Name | Value | Meaning |
|---|---|---|
| `TOWER_DEBUG` | 0 |  |
| `TOWER_INFO` | 1 |  |
| `TOWER_WARN` | 2 |  |
| `TOWER_ERROR` | 3 |  |

## Helpers

An App links no C library, so `tower.h` carries the few helpers the samples need.

### `tower_strlen`

```c
static inline int tower_strlen(const char *s)
```

### `tower_write_use`

```c
static inline int tower_write_use(const char *use, double value)
```

api 2: write `value` through the \[\[uses\]\] name `use`, one with access =
"write". The same import as api 1's write, with the register empty: the
router finds the register this use maps to on its equipment. 0 means the
write was SENT, as above; a refusal is TOWER\_E\_RANGE (outside the use's
range or this router's narrower one), TOWER\_E\_TOO\_SOON (inside its
min\_interval\_ms), TOWER\_E\_REFUSED (a read use, a name the manifest does
not declare, or a use this router maps to nothing) or TOWER\_E\_BAD\_ARG
(api 1's role and register, at api 2). The write log holds them as
above: every write within the tick's 16, and the first one past them.

### `tower_read_now`

```c
static inline int tower_read_now(const char *use)
```

### `tower_write_req`

```c
static inline int tower_write_req(const char *use, double value)
```

### `tower_store_get`

```c
static inline int tower_store_get(const char *key, double *out)
```

### `tower_store_set`

```c
static inline int tower_store_set(const char *key, double value)
```

### `tower_atof`

```c
static inline double tower_atof(const char *s, int len)
```

A decimal number at s: digits, one '.', a leading '-'. NaN when s is not
one. It reads NO exponent, so "1e-05" is NaN: new code reads a setting
with tower\_strtod below. Kept as it is because the committed pump-guard
1.0.0 packages carry the module built with it, byte for byte (MR !583
review #1).

### `tower_strtod`

```c
static inline double tower_strtod(const char *s, int len)
```

A number at s as config\_get hands one over: digits, one '.', a leading
'-', and an exponent, e or E with an optional sign and its digits -
Tower writes a number setting such as 0.00001 as "1e-05" (MR !583
review #1). NaN when s is not one. Close, not exact: each digit and the
power of ten are rounded as they are taken, so the result can differ
from strtod's by a few units in the last place - up to 3 measured for a
setting of up to 6 significant digits, up to 12 for a long or very large
one (MR !583 round 2). Never compare a setting for equality; past 1e308
it is infinity, below 1e-308 0.

### Macros

| Macro | Expands to |
|---|---|
| `TOWER_WRITE(role, reg, v)` | `tower_write((role), tower_strlen(role), (reg), tower_strlen(reg), (v))` |
| `TAG_GET(name, out)` | `tag_get((name), tower_strlen(name), (out))` |
| `TAG_PUBLISH(name, v, q)` | `tag_publish((name), tower_strlen(name), (v), (q))` |
| `TOWER_LOG(level, text)` | `tower_log((level), (text), tower_strlen(text))` |
