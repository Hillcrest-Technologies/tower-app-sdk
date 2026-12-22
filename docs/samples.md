# Samples

The SDK carries four complete Apps in `examples/`: tank-alarm (C, api 2), tank-alarm-py (the
same App in Python), level-post (C, api 3, connects to the internet) and pump-guard, the
first sample, which is still on the deprecated api 1. Each is short enough to read in a few
minutes, and each shows the habits a field App needs.

## tank-alarm

`examples/tank-alarm/` is a complete project on api 2: `app.toml`, `src/main.c` and a
README. It raises a high and a low alarm on a tank's level, which it reads by its
[`[[uses]]` name](named-io.md) `level`, with thresholds and a deadband from its
[settings](settings.md).

```toml
name = "tank-alarm"
version = "2.0.0"
api = 2
description = "A high and a low alarm on one tank's level."
memory_pages = 2
tick_ms = 1000

[[equipment]]
key = "tank"
label = "Tank level sensor"

[[uses]]
name = "level"
label = "Tank level"
equipment = "tank"
access = "read"

# In the level's own unit. The alarm turns off only past the deadband.
[[config]]
key = "high"
label = "High alarm at"
type = "number"
default = 90
scope = "router"

[[config]]
key = "low"
label = "Low alarm at"
type = "number"
default = 10
scope = "router"

[[config]]
key = "deadband"
label = "Deadband"
type = "number"
min = 0
default = 2
scope = "router"
```

It publishes `app.tank-alarm.high` (1 at or above `high`, back to 0 once below
`high - deadband`) and `app.tank-alarm.low` (1 at or below `low`, back to 0 once above
`low + deadband`).

What to notice:

- **A deadband.** A level resting on the threshold would flip a plain comparison every tick.
  The alarm turns on at the threshold and turns off only past the deadband.
- **Settings that don't make sense are refused, not guessed.** A missing setting keeps its
  default. A setting that is there but isn't a number, or `high` not above `low`, or a
  negative deadband, refuses the settings: the App logs an error and publishes both alarms
  with quality **bad**. An alarm that can't be judged must never read as "no alarm".
- **A setting is read whole.** The buffer is 256 bytes, enough for the longest value
  `app.toml` can hold, so a long but valid number is never cut and misread.

- **No mapping is no reading.** On a router, Tower maps `level` to the tank sensor's tag.
  Until a router has that mapping, `level` reads as missing and both alarms go out bad.
- **The alarms stay on the router.** `app.tank-alarm.high` and `.low` are tags on the router;
  they reach no dashboard and notify nobody. To get an alarm to a person,
  list it in [`[[publish]]`](manifest.md#publish) (api 3) and set an alarm rule on the
  platform's dashboard: Tower does not set one up.

Run it from its directory. `run/grants.conf` maps `level` the way Tower would on a router
([mapping your uses](testing.md#grants-and-mappings)), to the tag `tank1.level` that the
tags file feeds:

```sh
cd examples/tank-alarm
mkdir -p run
printf '[[app]]\nname = "tank-alarm"\nversion = "2.0.0"\nroles = ["tank=tank1"]\nuses = ["level:level:::"]\n' > run/grants.conf
printf 'tank1.level\n50\n95\n89\n95\n87\n50\n5\n11\n5\n13\n' > run/tags.csv
tower-app run --hold 2
```

The levels 89 and 11 sit inside the deadbands, so each alarm turns on once and off once:

```
  app.tank-alarm.high  0, 1, 0
  app.tank-alarm.low   0, 1, 0
```

## tank-alarm-py { #tank-alarm-py }

`examples/tank-alarm-py/` is tank-alarm in Python: the same `[[uses]]`, the same three
settings and the same alarms, with the same deadband. It is a `tower-app` project, so
`tower-app build`, `run` and `pack` work in its folder. Its committed `tank-alarm-py.wasm` is
what `build` makes there.

The parts that differ from C are the reading and the settings:

```python
reading = tower.tag_read("level")
if not settings_ok or reading is None or reading[0] is None or reading[1] != tower.GOOD:
    publish(0, 0, tower.BAD)
    return
```

`tag_read` returns `None` until the router maps `level` to a tag. Otherwise it returns the
value and its quality, so a stale reading is judged as stale. A setting that is there but is
not a number reads as `None`, and the App refuses to judge the tank, just as the C sample
does.

## level-post { #level-post }

!!! info "Since SDK 0.3.2"
    level-post came with SDK 0.3.2 and runs on edge-runtime 1.2.0 or newer.

`examples/level-post/` is a complete project on api 3. Every `every` (60 seconds unless an
administrator sets another) it reads a tank's level and sends it as JSON in an HTTPS POST to
the endpoint an administrator types in its settings, and it publishes the status the endpoint
answered as `app.level-post.status`.

```toml
[[config]]
key = "endpoint_host"
label = "Endpoint host"
type = "text"
default = ""
scope = "router"

[[network]]
name = "endpoint"
direction = "out"
protocol = "tls"
host = { config = "endpoint_host" }
port = 443
purpose = "Send the tank's level"
```

What to notice:

- **A name, never an address.** `tower_net_connect("endpoint")` opens the entry; the router
  resolves the host the setting holds and refuses it when it is an address no App reaches.
- **The router does TLS.** The App writes the HTTP request in plain bytes and reads the status
  line back; the router checks the server's certificate against its CA bundle and the host.
- **Nothing waits.** The request is sent right after the connect, and the router holds it until
  the connection opens. The answer comes in `app_on_net` as `TOWER_NET_READABLE`.
- **No reading, no post.** While the level is not a good number nothing is sent, and when the
  post fails the status goes out with quality **bad** and the log says why (the network is
  off, the data limit, the name did not resolve, TLS).

Try it with your own endpoint in `run/grants.conf` (its README shows the file):

```
   1.358s  publish  app.level-post.status = 200
  10.208s  publish  app.level-post.status = 200
--- level-post's network (this run):
  endpoint: sent 792 bytes, received 10351, 2 connections opened, 0 failed, 0 refused
```

## pump-guard (api 1, deprecated) { #pump-guard }

`examples/pump_guard.c` is the SDK's first sample, kept on the deprecated
[api 1](manifest.md#api-1-deprecated): it names a tag (`pump1.freq`) and a flat `[config]`
directly, where a new App declares a [`[[uses]]`](named-io.md) name and a typed
[`[[config]]`](settings.md) setting as tank-alarm does. Read it for the habits, not the
manifest. It watches one pump's frequency and raises an alarm when it runs above a limit.

```toml
name = "pump-guard"
version = "1.0.0"
api = 1
memory_pages = 2
tick_ms = 1000
reads = ["pump1.>"]

[config]
limit = 55.0
```

It publishes `app.pump-guard.alarm` (1 above the limit, 0 below) and `app.pump-guard.margin`
(the limit minus the frequency, in Hz).

What to notice:

- **Two ways to get a value.** `app_init` subscribes to `pump1.freq`, so `app_on_tag` judges
  every new reading the moment it arrives. `app_tick` also reads it with `tag_get` every
  tick, so the alarm is refreshed even when the frequency doesn't change.
- **No reading is not "fine".** When the frequency's quality isn't good, or it is null
  (`NaN` in C), or it isn't a number at all (`TOWER_E_NOT_NUMBER`), the App publishes the
  alarm with quality **bad**. It never publishes 0, which would read as "not above the limit".
- **A setting with a default.** `config_get("limit", ...)` replaces the built-in 55.0 only
  when the value parses as a number.

Try it with a tags file:

```
pump1.freq
50
60
n/a
```

```
--- pump-guard published (each value in order, repeats folded):
  app.pump-guard.alarm   0, 1, 0 (bad)
  app.pump-guard.margin  5, -5
```
