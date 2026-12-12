# tank-alarm-py

The SDK's Python sample: [tank-alarm](../tank-alarm) written in Python, so the
two can be read side by side. A high and a low alarm on a tank's level, read
by its `[[uses]]` name `level`, with the thresholds and a deadband as
`[[config]]` settings. `app.py` says what it publishes and when.

    tower-app check     app.toml, read by the router's own parser
    tower-app build     app.py -> build/app.wasm (in the SDK's image)
    tower-app run       under the router's App host (needs a run/ grants file)
    tower-app pack      dist/tank-alarm-py-1.0.0.tar.gz

It needs edge-runtime 1.1~beta.2 or newer on the router, as every Python App
does: its interpreter uses WebAssembly exception handling.

With `tower-app run`, map `level` yourself in `run/grants.conf`:

    [[app]]
    name = "tank-alarm-py"
    version = "1.0.0"
    roles = ["tank=tank1"]
    uses = ["level:level:::"]

`level` then reads the tag `tank1.level`, which `run/tags.csv` feeds.

`tank-alarm-py.wasm` beside this file is the committed build
(agent-c/apps-sdk/build.sh); `tower-app build` makes the same bytes from the
same SDK image. `licenses/` is what every Python App carries: MicroPython's,
wasi-libc's and musl's licences, and the SDK's.
