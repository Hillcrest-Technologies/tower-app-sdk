# tank-alarm

The SDK's second sample, on app.toml **api 2**: a high and a low alarm on a
tank's level, read by its `[[uses]]` name `level`, with the thresholds and a
deadband as `[[config]]` settings. `src/main.c` says what it publishes and
when, and `screen.toml` puts the level at the top of its screen in Tower.

    tower-app check     app.toml, read by the router's own parser
    tower-app build     src/main.c -> build/app.wasm
    tower-app run       under the router's App host (needs a run/ grants file)
    tower-app pack      dist/tank-alarm-2.0.0.tar.gz

It needs a router runtime that reads api 2 names: edge-runtime 1.0 or
later. An older one refuses the manifest.

On a router, Tower maps `level` to the tank sensor's tag when the App is
approved. With `tower-app run` you map it yourself, in `run/grants.conf`:

    [[app]]
    name = "tank-alarm"
    version = "2.0.0"
    roles = ["tank=tank1"]       # [[equipment]] key = the router's equipment key
    uses = ["level:level:::"]    # use:register:min:max:min_interval_ms
    config = ["high=85"]         # optional: Tower's value instead of the default

`level` then reads the tag `tank1.level` (`<equipment key>.<register>`), which
`run/tags.csv` feeds. Without a mapping `level` reads as missing and both
alarms go out bad.

`tank-alarm.wasm` beside this file is the committed build
(agent-c/apps-sdk/build.sh); `tower-app build` makes the same bytes.

In the field, Tower sends a router's `[[app]]` section in its config package,
to routers whose collector Tower configures; on any other router an api-2 App
runs on its `[[config]]` defaults and reads no use.
