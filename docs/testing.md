# Testing with run

!!! info "Changed in SDK 0.3.0"
    The stand-in's answers to `read_now` and `--writes` came with `tower-app` 0.3.0
    ([Changelog](changelog.md#030-2026-12-17)).

`tower-app run` runs your App on your computer under **the router's own runtime and App host**,
not a simulation of them: the same sandbox, the same limits, the same answers to every call.
What it replaces is the field. The values come from a file you write, and the equipment is a
stand-in: it holds the values your file gives it, answers `read_now` with them, and takes
each write (`--writes take`, the default: it reads back what was written, and the next
row that changes that tag moves it again), ignores it (`--writes ignore`: it answers and
reads back the value it held, a drive that did not move) or refuses it (`--writes
refuse`). Nothing reaches a drive or a port; an App that lists `[[network]]` reaches the
places it lists for real ([The network](#the-network)).

```sh
tower-app run                       # build, then run with run/tags.csv and run/grants.conf
tower-app run --tags my-day.csv     # another tags file
tower-app run --hold 3 --ticks 40   # each row for three ticks; stop 40 ticks in
tower-app run --no-build            # run build/app.wasm as it is
tower-app run --writes ignore       # a drive that answers each write and does not move
tower-app run --network off        # as a router before Tower turns the network on
```

On macOS and Windows, and on Linux without the host installed, `run` runs inside the SDK's
Docker image by itself. Files you pass must be inside the project directory, which is all the
container sees. `run` looks for the image `tower-app-sdk:<SDK version>` (tag the image you pulled,
`ghcr.io/hillcrest-technologies/tower-app-sdk:<SDK version>`, with that name, or set `TOWER_APP_IMAGE` to
use another), and tells you if Docker or the image is missing. The image builds for 64-bit
Intel and AMD machines (x86-64) and for 64-bit Arm (arm64, such as Apple silicon); the arm64
build has not been tried yet.

## What it shows

```
tower-app run: tank-alarm 2.0.0, tick 1000 ms, grants run/grants.conf
   0.000s  tags     tank1.level = 50
   0.011s  host     tank-alarm 2.0.0 started
   0.012s  log      info: watching the level
   0.012s  publish  app.tank-alarm.high = 0
   0.012s  publish  app.tank-alarm.low = 0
   1.511s  tags     tank1.level = 95
   2.011s  publish  app.tank-alarm.high = 1
...
--- tank-alarm published (each value in order, repeats folded):
  app.tank-alarm.high  0, 1, 0
  app.tank-alarm.low   0, 1, 0
--- writes: 0 sent, 0 refused; rows played: 10 of 10
```

- **tags**: a row of your file, as it reaches the router.
- **publish**: every value your App publishes, with its quality when it is not good.
- **log**: your App's log lines.
- **host**: what the App host says about your App: started, refused, ended, and why.
- **write**: every write your App asks for, **REFUSED** with the router's reason, or
  **sent**, then answered by the stand-in, as `--writes` says.
- **modbus**: each read and write the stand-in answered, and what it answered.

An App with [`[[publish]]`](manifest.md#publish) gets one more block at the end, *sends to the
platform*: each key's tag, the platform key it goes as, and whether anything was sent. A value
the router would drop, inside `every` or a second, is not shown.

The summary folds each tag's values so you can compare a run with what you expected at a
glance.

`run` exits **0** when the run went as described, **1** when the router's host refused your App
or it ended (crashed, or ran past its time) during the run, or `run` refused your tags file, and **2** when the run could not
happen: the App host itself stopped part way (`run` gives its exit status and stops there), or
never started your App.

## When the run starts counting

`--ticks` and the rows of your tags file count from your App's **first tick**, not from the
moment the host starts it: loading your module and running `app_init` take time, and a slow
`app_init` must not eat the run. `run` takes the first tick as the first sign of it it can see:

1. on a router host that reports it, the host's own line that your App has ticked;
2. otherwise, the first thing your App publishes, logs or writes;
3. for a **quiet App**, one that says nothing at all until something happens, `run` waits
   `tick_ms` plus 3 seconds, then times the run from the App's start and says so:
   `(tower-app) the App has said nothing since it was started: timing the run from its start`.

While `run` waits, the rows of your tags file after the first are held. A quiet App then gets
them one per tick (or per `--hold` ticks) from the next tick on, never all at once to catch up.

## The tags file

A CSV file, `run/tags.csv` unless you pass `--tags`. The header names the tags, and each row
is one tick (or `--hold N` ticks):

```
# a comment line
tank1.level,pump1.freq
50,55.2
95,
89,null
5@stale,"n/a"
```

| Cell | Becomes |
|---|---|
| a number | that value, good |
| empty | nothing published for that tag in that row |
| `null` | a null value |
| anything else, quoted or not | a text value (`tag_get` answers `TOWER_E_NOT_NUMBER`) |
| `...@stale`, `...@bad` | that value with that quality |

The first row is in place before your App starts, so its first tick already sees it. Each
later row arrives between two ticks. Rows are paced from your App's start, not locked to its
ticks, so a row held for a single tick can occasionally be seen twice or missed. Use
`--hold 2` or more when every row matters.

### Replaying a recording

When the first column is `t_ms`, the file is a replay: each row is published that many
milliseconds after the App starts, whatever the tick.

```
t_ms,tank1.level
0,50
350,95@stale
700,96
```

## Grants and mappings

What a router's Tower-written section gives your App, `run` takes from a file of your own:
`run/grants.conf` unless you pass `--grants`, in the format Tower writes on a router.

### api 2: mapping your uses

An api 2 App's file maps each `[[equipment]]` to an equipment key, each `[[uses]]` name to a
register of that equipment, and may set Tower's value for a setting:

```toml
[[app]]
name = "tank-alarm"
version = "2.0.0"
roles = ["tank=tank1"]                 # [[equipment]] key = the router's equipment key
uses = ["level:level:::"]              # use:register:min:max:min_interval_ms
config = ["high=85"]                   # Tower's value instead of the default
```

A read use reads the tag `<equipment key>.<register>`, here `tank1.level`, which your tags
file feeds. A write use is sent to that register. An empty field means no limit from the
mapping, and a mapping can only narrow your manifest's range and interval. A use the file
does not map reads as missing and its writes are refused: with no file at all, that is every
use, which is how an App runs on a router Tower sends no mapping to
([Equipment and named values](named-io.md)).

### api 1 (deprecated): grants

An App that writes needs a grant, as it would on a router. Put one in `run/grants.conf` (or
pass `--grants`), in the format Tower writes on a router:

```toml
[[app]]
name = "my-app"
version = "0.1.0"
roles = ["drive=vsd1"]                  # role = the equipment it stands for
grants = ["drive:VSD.FreqSet:30:60:1000"]   # role:register:min:max:min_interval_ms
```

An empty field means no limit from the grant: `"drive:VSD.Run:::"`. With no grants file,
every write is refused, and `run` says so. That is also what happens on a router where your
App's writes were not approved.

Settings come from your `app.toml`'s `[config]`, read by the router's host exactly as on a
router. To try other values, edit them there.

## The network { #the-network }

!!! info "Since SDK 0.3.2"
    The network in `run` came with SDK 0.3.2 ([Changelog](changelog.md#032-2026-12-20)).

An App that lists [`[[network]]`](manifest.md#network) connects for real in a run: the router's
own network engine opens its connections, with the same checks a router makes - only the
entries `app.toml` lists, never this computer, its local networks or a VPN, the limits, and
TLS against the router's CA bundle. Each refusal is a line in the App's log.

Whether the network is on is a router's `network` setting, which Tower writes. In a run it is,
in order:

| From | Values |
|---|---|
| `--network` | `on`: the entries `app.toml` lists. `dev`: a dev build's network, any public host and no data limit (never a private address, this computer, its local networks or a VPN). `off`: every connect is refused with `OFF` |
| your grants file | `network = "on"` (or `"dev"`, `"off"`) in your App's `[[app]]` section, and `data_limit_mb = 500` for a monthly limit |
| neither | `on` for an App that lists `[[network]]`, and `run` says so |

When the run ends it prints what each entry sent, received, opened and was refused:

```
--- level-post's network (this run):
  endpoint: sent 792 bytes, received 10351, 2 connections opened, 0 failed, 0 refused
```

and with `--network off`:

```
   0.003s  log      warn: net_connect endpoint refused: the network is off for this App on this router
--- level-post's network (this run):
  endpoint: sent 0 bytes, received 0, 0 connections opened, 0 failed, 1 refused; last error: network off
```

Inside the SDK's Docker image (macOS, Windows) the checks read the container's own network, so
your computer's LAN looks like the internet from there. With `--network dev` a private address
is refused anyway, as on a router; with `on`, an entry that names an address on your LAN
reaches it, where a router refuses it.
