# The Tower App SDK

Everything an App author needs, built here beside the runtime so the host API and the
manifest rules cannot drift from what a router runs.

| Path | What it is |
|---|---|
| `tower.h` | the host API in C (host API version 1, the same for every manifest `api`) - the one source of its numbers |
| `rust/` | the `tower-app` crate: safe, `no_std` Rust over the same host calls; its test reads `tower.h` and fails when a number differs |
| `cli/` | `tower-app`, the command line (below) |
| `templates/` | the starters `tower-app new` writes, embedded in the binary |
| `examples/` | `tank-alarm/` (an api-2 project: thresholds from `[[config]]`), `tank-alarm-py/`, `level-post/` (api 3) and `pump_guard.c` (the first sample, still api 1, deprecated), each with its committed module |
| `python/` | what a Python App is linked from: `build.sh` builds MicroPython 1.26.1 (pinned by digest) for wasm32 with `tower_py.c`, the `tower` module, and `mpy-cross`; `licenses/` is what every Python App carries |
| `docker/` | the SDK's image: wasi-sdk 34, Rust with the wasm32 target, the SDK's MicroPython (`/opt/tower-py`), `tower-app`, and the router's bus and App host built for Linux |
| `.github/workflows/` | `app.yml`, the workflow an App's GitHub repository calls to build, check, test, run and submit it (docs/ci.md), and `sdk-image.yml`, which copies the SDK image to the organisation's GitHub registry for it. They run on the mirror; in this repository they are files |
| `LICENSE`, `NOTICE` | the SDK is licensed under the Apache License 2.0, Copyright 2026 Hillcrest. The files `tower-app new` copies into a project (`tower.h`, the `tower-app` crate) say so in their first line; a partner's own source is theirs |
| `build.sh` | builds every committed module - the samples and `../tests/apps/` - with wasi-sdk 34, or `--check`s them |

## Where the source lives

Here, in Tower, beside the router's parser and runtime it must match: this is the one place
the SDK is edited. Partners get it from a GitHub mirror, `Hillcrest-Technologies/tower-app-sdk`
(private until Hillcrest opens it), which only CI writes: `mirror:sdk` runs
`tools/sdk-mirror/export.sh` on every main commit that changes the SDK and commits the tree
there as "Tower <sha>". The mirror holds this folder at its root (this file as `SDK.md`),
`docs/apps/docs/` as `docs/`, and the router files `cli/build.rs` links under `router/`;
`tools/sdk-mirror/allowlist.txt` is the whole list, and `check.sh` refuses anything else. A new
file here that partners should have needs a line there; a change made on GitHub is overwritten.

## tower-app

    tower-app new <name> [--lang c|rust|python] [--dir PATH]
    tower-app build [DIR]     app.wasm into DIR/build/
    tower-app check [DIR]     app.toml, and screen.toml and build/app.wasm when they are there
    tower-app pack  [DIR]     DIR/dist/<name>-<version>.tar.gz to submit
    tower-app run   [DIR] [--tags FILE] [--grants FILE] [--hold N] [--ticks N]
                          [--no-build] [--docker]
    tower-app submit [DIR] [--tower URL] [--no-source]  pack, then send to Tower with TOWER_APP_KEY
    tower-app preview [DIR]               the App's screens in Tower, as text

Exit codes: 0 done, 1 refused, 2 could not.

- **check** reads `app.toml` with the router's own parser:
  `cli/build.rs` compiles `../src/runtime/apps_manifest.c` (and `subject.c`, `util.c`) into
  the binary, so a manifest `check` takes is one a router takes, and the sentence that
  refuses one is the router's. It reads every manifest shape: **api 3**, api 2 with
  `[[network]]` and `[[publish]]`; **api 2**, which names
  equipment and the values an App uses by meaning (`[[equipment]]`, `[[uses]]`) and declares
  typed settings (`[[config]]`), and **api 1** (`reads`, `[[writes]]`, a flat `[config]`),
  still run by routers and reported as deprecated. `cli/tests/cli.rs` holds `check` to
  `../tests/apps/manifest_cases.txt`, the cases the router's parser and Tower's port are
  held to too. The starters `new` writes are api 2, and so is `tank-alarm`, which reads its
  level by its `[[uses]]` name (edge-runtime 1.0 and later); `pump_guard.c` stays
  api 1. For `run`, an api-2 App's grants file is the router's `[[app]]` section: `roles`
  binds each `[[equipment]]` key to an equipment key, `uses = ["use:register:min:max:iv"]`
  maps each use (a read use reads the tag `<equipment key>.<register>`), and
  `config = ["key=value"]` is Tower's value for a setting. Tower sends that section in each
  router's config package, to routers whose collector Tower configures; elsewhere an api-2 App
  runs on its defaults and reads no use.
  It reads **screen.toml** too, when the project has one: what Tower draws for the App,
  which no router reads. `cli/src/screen.rs` is the reader, the twin of Tower's own, and
  `cli/tests/screen.rs` holds it to the cases Tower's is held to (`screen_cases.txt`).
- **build** compiles a C App with wasi-sdk's clang and exactly `build.sh`'s flags (a unit
  test holds the two equal), or a Rust App with cargo for `wasm32-unknown-unknown` with the
  same stack and memory limits, or a Python App by running `mpy-cross` on `app.py` and
  linking the bytecode with `TOWER_PY`'s `libtowerpy.a` and a heap of `memory_pages` less
  two pages and the bytecode (`build.sh`'s `PY_FLAGS`, which a unit test holds equal). A module that uses
  exception handling, as every Python App's does, needs edge-runtime 1.1, and
  `build` and `check` say so. Then it refuses what the router's loader would: an import
  that is not one of module `tower`'s functions with its signature, a start function, an
  export the engine runs at instantiation, more memory at the start than `memory_pages`,
  no `app_init`/`app_tick`. Those checks are a copy of `mod_apps.c`'s (WAMR cannot be
  linked here); `cli/src/module.rs` lists them.
- **pack** builds, then bundles the source, its lock file (Rust), `app.toml`, the built
  `app.wasm` and `SHA256SUMS` - deterministically, so one project packs to one hash.
  Every other `*.wasm` and `*.tar.gz` in the tree is left out as a build output, wherever
  it sits, so a source that needs such a file as an INPUT cannot be packed as it is; and a
  file name that is not UTF-8 is refused. It
  is a submission, not a router package: Tower builds the source itself and makes the
  per-family packages (`apps/provisioning/wasm_app/build_ipk.py`).
- **run** runs the App under the router's own bus and App host - `edge-runtime` and
  `edge-runtime-apps` (`mod_apps.c` on WAMR), built for this machine by
  `agent-c/build.sh runtime apps` - and plays the field from a CSV file (`run/tags.csv`
  by default): a header of tag names, one row per tick (`--hold N`: per N ticks), each
  cell a number, `null` or text, with an optional `@stale` or `@bad`; a first column
  `t_ms` makes it a replay, each row at its own time. It prints what the App publishes,
  its log lines and every write it asks for - refused with the host's sentence, or sent
  and answered by a stand-in for the Modbus module, which holds the rows' values,
  answers a fresh read with them and takes, ignores or refuses a write (`--writes
  take|ignore|refuse`, take by default); nothing reaches a drive. Grants are
  `[[app]]` sections in runtime.conf's format (`run/grants.conf` by default); `[config]`
  values are app.toml's. Where the host cannot run (macOS, Windows, or Linux without
  the binaries) it runs inside the SDK's image, `tower-app-sdk:<version>`, which is built
  once with `docker build -t tower-app-sdk:0.3.5 -f agent-c/apps-sdk/docker/Dockerfile .`
  from the repository's root.

  A tags file for tank-alarm, and a grants file for an api-2 App that writes:

      tank1.level                    [[app]]
      50                             name = "my-app"
      95                             version = "0.1.0"
      89                             roles = ["drive=vsd1"]
      5@stale                        uses = ["speed_set:FreqSet:30:60:500"]

Building it: `cargo build --release` here, on Linux or macOS. On musl (Alpine, as CI does)
the binary is static. For Windows, `--target x86_64-pc-windows-gnu` with MinGW-w64: the
parser builds there unedited (`cli/build.rs` says how), and `run` goes through Docker.

    cargo test                          # in agent-c/apps-sdk

The tests that build Apps from source need wasi-sdk (`WASI_SDK`, default `/opt/wasi-sdk`)
and `rustup target add wasm32-unknown-unknown`, and the `run` tests the host binaries
(`TOWER_RUNTIME_DIR`, default `agent-c/dist`); without one they skip, unless
`TOWER_APP_TEST_REQUIRE=c,rust,run` says it must be there. The Python tests need wasi-sdk and
the SDK's MicroPython (`TOWER_PY`, `python/build.sh`'s output) and skip without them unless
the list names `python`.
