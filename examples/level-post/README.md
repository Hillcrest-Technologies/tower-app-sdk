# level-post

The SDK's network sample, on app.toml **api 3**: every minute it reads a
tank's level by its `[[uses]]` name `level` and sends it as JSON in an HTTPS
POST to the endpoint an administrator types in its settings. `src/main.c`
says what it sends and publishes.

    tower-app check     app.toml, read by the router's own parser
    tower-app build     src/main.c -> build/app.wasm
    tower-app run       under the router's App host, the network on
    tower-app pack      dist/level-post-1.0.0.tar.gz

It needs a router runtime that serves the network calls and TLS:
edge-runtime 1.2~beta.5 or later. Tower installs it nowhere older.

The `[[network]]` entry `endpoint` is a `"tls"` entry whose host comes from
the setting `endpoint_host`: the App opens it by name, the router resolves
the host, refuses an address on the router's own networks or the VPN, does
TLS against its CA bundle and counts the bytes.

With `tower-app run`, map `level` and give the endpoint in `run/grants.conf`:

    [[app]]
    name = "level-post"
    version = "1.0.0"
    roles = ["tank=tank1"]
    uses = ["level:level:::"]
    config = ["endpoint_host=api.partner.example", "path=/readings", "every=10000"]

Put your own endpoint's host and path there (a duration is whole milliseconds,
as Tower sends it). `level` then reads `tank1.level`, which `run/tags.csv` feeds, and the run
prints the status the endpoint answered (`app.level-post.status`) and what
the connection sent and received. The network is on in a run because the App
lists `[[network]]`; `--network off` runs it as a router does before Tower
turns it on.

`level-post.wasm` beside this file is the committed build
(agent-c/apps-sdk/build.sh); `tower-app build` makes the same bytes.
