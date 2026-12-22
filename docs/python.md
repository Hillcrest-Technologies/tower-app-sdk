# Python Apps

!!! info "Since SDK 0.2.0"
    Python Apps came with `tower-app` 0.2.0 and need edge-runtime 1.1 or newer on the
    router ([Changelog](changelog.md#020-2026-12-12)).

A Python App is one file, `app.py`, run by the MicroPython 1.26.1 interpreter that the SDK
links into the App. The router runs a Python App the same way it runs a C or Rust App: as one
WebAssembly module, `app.wasm`, held to the same [limits](limits.md) and the same
[app.toml](manifest.md). The only difference is what is inside the module.

```sh
tower-app new my-app --lang python
cd my-app
tower-app build                 # app.py -> build/app.wasm
tower-app run --ticks 5
```

## What a Python App is

- **`app.py` runs once when the App starts.** That is where you read settings and set up
  state.
- **`tick()` runs every `tick_ms`.** A Python App must define it; `build` cannot check this,
  so an App without it stops when it starts and says why in the log.
- **`init()`**, if you define one, runs after the top level. You don't need it: the top level
  already does the same job.
- **The `tower` module is the host API in Python, with three things missing.** A Python App
  has no `tag_subscribe` (read with `tower.tag_get` each tick), no asks and no store (below),
  and no `on_config`: from edge-runtime 1.2.0 a settings change restarts a Python App, and
  its top level runs again with the new values; before it, a change reaches the App only as
  [When a change reaches your App](settings.md#when-a-change-reaches-your-app) says. There is no file and no clock other than `tower.now_ms()`, as in C.

`tower-app build` compiles `app.py` to bytecode with `mpy-cross` (a syntax error stops the
build, naming the line) and links the result with the interpreter. The router never compiles
Python: the compiler is not inside the App.

## The `tower` module

| Function | Returns | What it does |
|---|---|---|
| `tower.log(text, level=tower.INFO)` | `None` | Writes one line to the App's log. The levels are `tower.DEBUG`, `INFO`, `WARN` and `ERROR`. |
| `tower.tag_get(name)` | `float` or `None` | The value a `[[uses]]` name reads. Returns `None` when there is no value, it is a null, or its quality is `BAD`; a `STALE` value is returned like a good one, so use `tag_read` when that matters. |
| `tower.tag_read(name)` | `(value, quality)` or `None` | The value and its quality, so you can tell a `STALE` reading from a `GOOD` one. The value is `None` for a null. Returns `None` when the router has no value for the name. |
| `tower.tag_publish(name, value, quality=tower.GOOD)` | `None` | Publishes a value. If the value is `None`, it publishes a null. |
| `tower.config_get(key)` | `str` or `None` | A `[[config]]` setting: the value Tower set, else your `default`. `None` only for a key `app.toml` does not declare. A duration arrives as whole milliseconds; read a number with `float()`. |
| `tower.write_use(use, value)` | `True` or `False` | Writes to a write `[[uses]]` name. Returns `True` when the write was sent and `False` when it came too soon after the last one (the use's `min_interval_ms`). Any other refusal raises an exception. |
| `tower.now_ms()` | `int` | The router's clock in milliseconds. |

The qualities are `tower.GOOD`, `tower.STALE` and `tower.BAD`, with the same numbers as
`tower.h`.

A Python App cannot ask: the fresh reads, a write's answer and the store (`read_now`,
`write_req`, `store_get`, `store_set` in the [host API](host-api.md)) are for C and Rust Apps.

A Python App whose `app.toml` (at `api = 3`) lists `[[publish]]` also has `tower.publish(key, value)`: `True`
when the value went (or a key with no `every` was given the value it last sent), `False` when
it came too soon and was dropped. A key app.toml does not list, NaN or an infinity raises
`ValueError`, and a value that is not a number `TypeError` ([app.toml](manifest.md#publish)). One that lists none has no
`tower.publish`.

A Python App whose `app.toml` lists `[[network]]` also has `tower.net_connect`, `net_send`,
`net_recv` and `net_close`, and the router calls its `on_net(handle, event, why)`: see
[Network](network.md). One that lists none has no network calls, and so installs on routers
with an older runtime.

When the router refuses a call, it raises an exception:

| The router said | Python raises |
|---|---|
| refused (not in your app.toml), a bad argument, out of range | `ValueError` |
| not a number | `TypeError` |
| full (too many publishes or writes this tick), and anything else | `RuntimeError` |

The exception's message is the router's own reason.

## Exceptions end a call, not the App

When an exception escapes `tick()`, the router logs its traceback at `ERROR` level, with
`app.py`'s line numbers, and runs `tick()` again at the next tick. Your module-level state is
kept. An exception at the top level of `app.py` (or in `init()`) means the App could not
start. It is logged the same way, and the router [ends the App](limits.md#when-an-app-is-ended)
and starts it again later.

## How deep calls may nest

Every Python call nests the interpreter's own frames on the router's engine stack, which is
256 KiB for a Python App. That is room for **about 60 function calls nested inside `tick()`**
(65 measured on x86_64, 100 on a MIPS router), and the next level traps and
[ends the App](limits.md#when-an-app-is-ended). MicroPython's own recursion check does not fire
first: the engine runs out before it. Ordinary helpers never come near it; a recursion whose
depth depends on your data can, so write it as a loop.

## Memory

All of `memory_pages` is the App's from the start. 64 KiB is the stack, a little goes to the
interpreter, `app.py`'s bytecode is kept beside it, and the rest is the Python heap. The heap
is the table's figure less the bytecode, rounded up to 4 KiB; `tower-app build` refuses a
`memory_pages` that would leave less than 64 KiB, and says how much bytecode it counted.

| `memory_pages` | Heap, before the bytecode |
|---|---|
| 4 (the smallest `build` takes for an `app.py` of up to 64 KiB of bytecode) | 128 KiB |
| 8 (the starter) | 384 KiB |
| 16 | 896 KiB |
| 64 (the most) | 3.9 MiB |

A bigger `app.py` needs more pages, not a different layout: raise `memory_pages` and the heap
grows by 64 KiB a page.

The heap is collected **between calls, never during one**. A collection runs after a call that
allocated a quarter of the heap since the last one, and after a call that ran out. This
matters in two ways:

- **Garbage only builds up within one tick.** An App can make lots of short-lived objects
  across ticks and keep running.
- **A single call cannot use more than the heap.** A call that tries gets `MemoryError`. It
  ends that call like any other exception, and the next tick has the whole heap again. If
  your App needs more in one tick, raise `memory_pages`.

The `gc` module is not available, because the router decides when to collect.

## What Python you get

The interpreter is MicroPython, which is Python 3 with a smaller standard library. The
modules an App can import are `math`, `cmath`, `struct`, `collections`, `array`, `errno`,
`sys` and `micropython`. Anything that would reach outside the App (`os`, `io`, `time`,
`select`, `socket`) is not there. `json`, `re`, `random` and the rest of MicroPython's
optional modules are also left out. An App is one file, so `import` of another file of yours
does not work.

Floats are 64-bit (Python's usual `float`). **Integers are 64-bit too**: a result outside
-2<sup>63</sup> to 2<sup>63</sup>-1 raises `OverflowError` rather than growing as it would
in Python on a computer. A constant that does not fit stops the App at start.

## Size and the router

A Python App's module is about 200 KiB, most of it the interpreter, against a few KiB for a
C App. Every Python App carries its own copy. It runs on every router family Tower manages
that has **edge-runtime 1.1 or newer**. MicroPython uses WebAssembly's exception
handling, and older runtimes cannot load a module that uses it. `tower-app build` and `check`
tell you so, and Tower holds the App back from a router with an older runtime.

A Python App's bundle carries the licenses of what its module holds: `licenses/micropython.txt`,
`licenses/wasi-libc.txt` and `licenses/musl.txt`, beside the SDK's own `LICENSE` and `NOTICE`.
`tower-app new` writes them, and `pack` includes them, as `submit --no-source` does.

## Building without the SDK image

The SDK image has everything a Python App needs (`TOWER_PY=/opt/tower-py`). To build
elsewhere, you need wasi-sdk 34 and the SDK's MicroPython, which the SDK's `python/build.sh`
builds from the MicroPython release it pins (and checks by digest):

```sh
bash python/build.sh ~/tower-py      # needs wasi-sdk 34, a C compiler, make, python3, curl
export TOWER_PY=~/tower-py
```

The sample [tank-alarm-py](samples.md#tank-alarm-py) is the C sample tank-alarm written in
Python.
