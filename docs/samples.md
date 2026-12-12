# Samples

The SDK carries three complete Apps in `examples/`: two in C, and the second of them again
in Python. Each is short enough to read in a few minutes, and each shows the habits a field
App needs.

## pump-guard

`examples/pump_guard.c` watches one pump's frequency and raises an alarm when it runs above a
limit. It is the smallest App that reads a field value, takes a setting and publishes a
result.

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
