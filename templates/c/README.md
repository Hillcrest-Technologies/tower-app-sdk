# {{name}}

A Tower App in C.

    tower-app check     app.toml, read by the router's own parser
    tower-app build     src/*.c -> build/app.wasm (wasi-sdk; set WASI_SDK if
                        it is not at /opt/wasi-sdk)
    tower-app run       the App under the router's own App host, fed the
                        field tags in run/tags.csv (a header of tag names, a row
                        per tick), printing what it publishes, logs and writes
    tower-app pack      dist/{{name}}-<version>.tar.gz, the bundle you submit:
                        the source, app.toml, the built app.wasm, SHA256SUMS

`include/tower.h` is the host API this project was made with - the only
functions an App can call. `src/main.c` is a starter; replace it.

`include/tower.h` came from the Tower App SDK and are licensed under the Apache License 2.0
(each says so in its first line); `include/LICENSE` and `include/NOTICE` are that licence and its
notice, and travel with them. The rest of this project is yours.

An App imports nothing but module `tower`, has no start function and starts
with no more memory than `memory_pages`: `tower-app build` refuses a module
that does not, as the router would.
