# {{name}}

A Tower App in Python (MicroPython 1.26.1).

    tower-app check     app.toml, read by the router's own parser
    tower-app build     app.py -> build/app.wasm: mpy-cross compiles it and
                        it is linked with the SDK's MicroPython (in the SDK's
                        image; elsewhere set TOWER_PY, see the SDK's
                        python/build.sh)
    tower-app run       the App under the router's own App host, fed the
                        field tags in run/tags.csv (a header of tag names, a row
                        per tick), printing what it publishes, logs and writes
    tower-app pack      dist/{{name}}-<version>.tar.gz, the bundle you submit:
                        the source, app.toml, the built app.wasm, SHA256SUMS

`app.py` is a starter; replace it. It is one file: an App imports `tower`
and MicroPython's built-in modules, and nothing from other files.

Every app.wasm this project builds carries MicroPython, wasi-libc and the
Tower App SDK's Python glue. `licenses/` holds their licenses - MicroPython's
and wasi-libc's (MIT, with musl's notice) and the SDK's (the Apache License
2.0, and its NOTICE) - and travels with the App. The rest of this project
is yours.

A Python App needs edge-runtime 1.1~beta.2 or newer on the router: its
interpreter uses WebAssembly exception handling, which older runtimes do not
run. `tower-app check` says so, and Tower installs it only where it runs.
