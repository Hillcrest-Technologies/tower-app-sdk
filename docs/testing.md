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
refuse`). Nothing reaches a drive, a port or a network.

```sh
tower-app run                       # build, then run with run/tags.csv and run/grants.conf
tower-app run --tags my-day.csv     # another tags file
tower-app run --hold 3 --ticks 40   # each row for three ticks; stop 40 ticks in
tower-app run --no-build            # run build/app.wasm as it is
tower-app run --writes ignore       # a drive that answers each write and does not move
```

On macOS and Windows, and on Linux without the host installed, `run` runs inside the SDK's
Docker image by itself. Files you pass must be inside the project directory, which is all the
container sees. `run` looks for the image `tower-app-sdk:<SDK version>` (set `TOWER_APP_IMAGE` to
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
use, which is how an App runs on a router until Tower delivers its mapping.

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
