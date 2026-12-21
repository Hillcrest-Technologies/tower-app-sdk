# Tower App SDK

The SDK for building Apps that run on Tower-managed routers: the host API in C (`tower.h`), the
`tower-app` Rust crate (`rust/`), the `tower-app` command line (`cli/`), the starters
`tower-app new` writes (`templates/`), the samples (`examples/`) and the developer docs
(`docs/`). `SDK.md` describes each part and every `tower-app` command.

**This repository is a mirror.** It is written by Hillcrest's own CI from the repository where
the SDK is developed, beside the router software it must match, one commit here for each commit
there that changed it ("Tower <commit>"). Changes made here are overwritten by the next one;
send them to Hillcrest instead. Issues and pull requests here are not monitored: send a change,
a question or a bug to Hillcrest, and a security problem as `SECURITY.md` says.

## Building and testing

    cargo build --release        # target/release/tower-app
    cargo test

On Linux or macOS. On musl (Alpine) the binary is static. For Windows, build with
`--target x86_64-pc-windows-gnu` and MinGW-w64; `tower-app run` goes through Docker there.

`tower-app check` reads `app.toml` with the router's own parser, compiled into the binary from
`router/src/` by `cli/build.rs`, so a manifest it takes is one a router takes.
`router/tests/apps/` holds the router's manifest cases the tests are held to. Where `SDK.md`
names `../src` and `../tests/apps`, they are `router/src` and `router/tests/apps` here.

Some tests skip here, and say so: the ones that build a C App need wasi-sdk (`WASI_SDK`), the
Rust ones the `wasm32-unknown-unknown` target, and the `tower-app run` ones the router's bus and
App host built for this machine (`TOWER_RUNTIME_DIR`), which are not part of this repository.
`build.sh` and `docker/` are kept as the SDK has them and expect the development repository's
layout; they do not run from this tree.

## CI for App repositories

`.github/workflows/app.yml` is a workflow an App's own repository calls: it builds, checks,
tests and runs the App in the SDK image and, on a tag `v<version>`, submits it to Tower
(`docs/ci.md`). `.github/workflows/sdk-image.yml` keeps that image in this organisation's
GitHub registry as `tower-app-sdk:<version>`; it needs the repository variables
`SDK_IMAGE_SOURCE` and `SDK_IMAGE_SOURCE_USER` and the secret `SDK_IMAGE_SOURCE_TOKEN`.

## License

Apache License 2.0 - see `LICENSE` and `NOTICE`. The files `tower-app new` copies into a
project say so in their first line; an App's own source is its author's.
