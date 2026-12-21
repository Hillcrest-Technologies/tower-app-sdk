# {{name}}

A Tower App in Rust.

    tower-app check     app.toml, read by the router's own parser
    tower-app build     cargo, for wasm32-unknown-unknown -> build/app.wasm
                        (rustup target add wasm32-unknown-unknown, once)
    tower-app run       the App under the router's own App host, fed the
                        field tags in run/tags.csv (a header of tag names, a row
                        per tick), printing what it publishes, logs and writes
    tower-app pack      dist/{{name}}-<version>.tar.gz, the bundle you submit:
                        the source, Cargo.lock, app.toml, the built app.wasm,
                        SHA256SUMS

`vendor/tower-app/` is the SDK's crate this project was made with - the only
functions an App can call. `src/lib.rs` is a starter; replace it. The App is
`no_std` with no allocator: it starts with two 64 KiB pages, 8 KiB of them
stack.

`vendor/tower-app/` and `vendor/tower.h` came from the Tower App SDK and are licensed under the Apache License 2.0
(each says so in its first line); `vendor/LICENSE` and `vendor/NOTICE` are that license and its
notice, and travel with them. The rest of this project is yours.

An App imports nothing but module `tower`, has no start function and starts
with no more memory than `memory_pages`: `tower-app build` refuses a module
that does not, as the router would.
