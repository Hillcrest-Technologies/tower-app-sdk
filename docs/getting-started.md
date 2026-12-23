# Getting started

This guide takes you from nothing to an App that runs on your computer under the same host a
router uses. It takes about fifteen minutes.

## What you need

| | Linux | macOS | Windows |
|---|---|---|---|
| `tower-app` | native | native, `run` uses Docker | native (`tower-app.exe`), `run` uses Docker |
| C Apps | [wasi-sdk 34](https://github.com/WebAssembly/wasi-sdk/releases) | wasi-sdk 34, or the SDK image | the SDK image |
| Rust Apps | Rust with `rustup target add wasm32-unknown-unknown` | the same | the same |
| Python Apps | wasi-sdk 34 and the SDK's MicroPython, or the SDK image | the SDK image | the SDK image |
| `tower-app run` | the SDK's host binaries, or Docker | Docker | Docker |

The simplest setup on every system is **Docker with the SDK image**: it holds wasi-sdk, Rust
with the WebAssembly target, the SDK's MicroPython for Python Apps, `tower-app` and the
router host `run` needs. Everything below
works the same inside it:

```sh
docker run --rm -it -v "$PWD:/work" -w /work ghcr.io/hillcrest-technologies/tower-app-sdk:0.3.4 bash
```

On Linux, run it as yourself, so that what `tower-app new` and `build` write in your project
is yours and not root's (`tower-app run` does the same):

```sh
docker run --rm -it -v "$PWD:/work" -w /work --user "$(id -u):$(id -g)" \
  -e HOME=/tmp -e CARGO_HOME=/tmp/cargo-home ghcr.io/hillcrest-technologies/tower-app-sdk:0.3.4 bash
```

On macOS and Windows, `tower-app run` uses that image by itself when Docker is installed
(see [Testing with run](testing.md)). It looks for it as `tower-app-sdk:<version>`, where
`<version>` is the one `tower-app --version` prints (`tower-app 0.3.4 (host api 1)` is
0.3.4; "host api 1" is the version of the host functions, which every manifest `api` uses), so tag the image you pulled with that name once, or set `TOWER_APP_IMAGE` to its
full name:

```sh
docker pull ghcr.io/hillcrest-technologies/tower-app-sdk:<version>
docker tag ghcr.io/hillcrest-technologies/tower-app-sdk:<version> tower-app-sdk:<version>
```

!!! note "Getting the SDK"
    The SDK's source is at
    [github.com/Hillcrest-Technologies/tower-app-sdk](https://github.com/Hillcrest-Technologies/tower-app-sdk),
    and the SDK image is `ghcr.io/hillcrest-technologies/tower-app-sdk:<version>`, one tag for each SDK version.
    `tower-app` is in the image. To run it outside the image, build it from the source (below).

### Installing tower-app

Build it from the SDK's source: you need Rust and a C compiler (the manifest checker is
compiled into it), then `cargo build --release` at the SDK's root. The result,
`target/release/tower-app` (`tower-app.exe` on Windows), is one file with no dependencies. Put
it anywhere on your `PATH` and check it:

```sh
tower-app --version
```

Every `tower-app` command exits with **0** when it is done, **1** when it refused something
(your manifest or module is not one a router would run), and **2** when it could not do the
job (no project there, a missing toolchain).

## Your first App in C

```sh
tower-app new my-app            # a C project in ./my-app
cd my-app
tower-app build                 # src/*.c -> build/app.wasm
tower-app check                 # app.toml and build/app.wasm, as a router reads them
tower-app preview               # your App's screens in Tower, as text
tower-app run --ticks 5         # five ticks under the router's own host
```

`new` writes:

```
my-app/
  app.toml          the manifest
  screen.toml       optional: how people meet the App in Tower (all comments)
  src/main.c        the App: app_init and app_tick
  include/tower.h   the host API, copied from this SDK
  README.md
  .gitignore
```

The starter publishes how long it has been running and logs a line now and then. `run` shows
you both:

```
   0.012s  host     my-app 0.1.0 started
   0.012s  log      info: started
   0.013s  publish  app.my-app.uptime_s = 0
   1.013s  publish  app.my-app.uptime_s = 1
```

`build` compiles with wasi-sdk's clang (it looks in `/opt/wasi-sdk`; set `WASI_SDK` if yours
is elsewhere) with no C library and the memory layout the router expects. Then it checks the
module the way the router will: it refuses anything that imports something other than the
host API, that has a start function, or that starts with more memory than `app.toml`
allows.

## Your first App in Rust { #rust }

```sh
tower-app new my-app --lang rust
cd my-app
tower-app build                 # cargo, for wasm32-unknown-unknown -> build/app.wasm
tower-app run --ticks 5
```

A Rust project has a `Cargo.toml`, `src/lib.rs`, and the SDK's `tower-app` crate copied into
`vendor/tower-app/`, so it builds with nothing downloaded. The crate is `no_std` with no
allocator, and gives you the host API as safe functions:

| C (`tower.h`) | Rust (`tower_app`) |
|---|---|
| `tag_get` | `tag_get(name) -> Result<(f64, Quality), Error>` |
| `tag_subscribe` | `tag_subscribe(pattern) -> Result<Subscription, Error>`; `Subscription::name(len, &mut buf)` |
| `tag_publish` | `tag_publish(name, value, Quality) -> Result<(), Error>` |
| `tower_write_use` (api 2) | `write_use(name, value) -> Result<(), Error>` |
| `write` (api 1, deprecated) | `write(role, register, value) -> Result<(), Error>` |
| `log` | `log(Level, text)` |
| `now_ms` | `now_ms() -> i64` |
| `config_get` | `config_get(key, &mut buf) -> Result<&str, ConfigError>`; `config_f64(key)`, `config_duration_ms(key)`, `config_switch(key)` |

The numbers (qualities, refusals, log levels) are the same as `tower.h`'s, and the crate's
own test holds them to it. Your App exports its entry points itself:

```rust
#![no_std]
use tower_app::{log, Level};

#[no_mangle]
pub extern "C" fn app_init() {
    log(Level::Info, "started");
}

#[no_mangle]
pub extern "C" fn app_tick() {}
```

Keep `[lib] name = "app"` and `crate-type = ["cdylib"]` in `Cargo.toml`: that is the file
`tower-app build` takes.

## Your first App in Python { #python }

```sh
tower-app new my-app --lang python
cd my-app
tower-app build                 # app.py -> build/app.wasm, with MicroPython inside
tower-app run --ticks 5
```

A Python project is `app.toml`, `screen.toml`, `app.py`, a `README.md` and `licenses/` (the notices of what
every Python App's module holds). `app.py`'s top level runs once when the App starts, and
`tick()` runs every `tick_ms`:

```python
import tower

tower.log("started")


def tick():
    tower.tag_publish("app.my-app.uptime_s", tower.now_ms() / 1000)
```

The `tower` module is the host API in Python, and a refused call raises an exception rather
than returning a number. A Python App runs on routers with edge-runtime 1.1 or newer.
Its module is about 200 KiB, because it carries the interpreter. [Python Apps](python.md)
covers the module, what happens to an exception, and how memory works.

## Next steps

- Read values from equipment: add an [`[[equipment]]`](named-io.md) and a read
  [`[[uses]]`](named-io.md) to app.toml, then read it by the use's name with `tag_get` or
  `tag_subscribe` ([using them from your code](named-io.md#using-them-from-your-code)). For
  `tower-app run`, map the use to a tag in your [grants file](testing.md#api-2-mapping-your-uses).
- Feed your App the values you expect in the field with a
  [tags file](testing.md).
- Look at the [samples](samples.md): four Apps, one of them in Python, and one that connects to
  the internet.
- Send a value to the customer's dashboards with [`[[publish]]`](manifest.md#publish) (api 3):
  `tag_publish` values stay on the router.
- When it works, choose [how to ship it](shipping.md).
- To try it on a customer's router before any review, send a
  [dev build](ci.md#dev-builds). Three things must be in place first: Hillcrest adds that
  customer to your partner account, and the customer's administrator turns on *Early access*
  and *Partner dev builds* on the router in Tower. Then a person at the customer installs it.
