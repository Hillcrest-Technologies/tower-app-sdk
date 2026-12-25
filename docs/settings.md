# Settings

At api 2 an App declares each of its settings as a typed `[[config]]` entry. Tower draws the
settings form from them and checks every value an administrator sets before it reaches a
router, the same way it checks writes. Your App reads a setting with `config_get`: Tower's
value for that router or the fleet when one is set, otherwise the entry's `default`.

```toml
[[config]]
key = "low_level"
label = "Low level alarm"
type = "number"
unit = "m"
min = 0.5
max = 10
default = 1.5
scope = "router"

[[config]]
key = "mode"
label = "Pump mode"
type = "choice"
choices = ["auto", "manual"]
labels = ["Automatic", "Manual"]
default = "auto"
scope = "fleet"

[[config]]
key = "hold"
label = "Hold before alarm"
type = "duration"
min = "5s"
max = "10m"
default = "30s"
scope = "router"
```

## Every entry

| Key | Required | Value |
|---|---|---|
| `key` | yes | a quoted word of letters, digits, `_` and `-`, up to 63 characters: what your code passes to `config_get`; each key once |
| `label` | yes | quoted, 1 to 64 bytes: the form's label |
| `type` | yes | `"number"`, `"choice"`, `"switch"`, `"text"` or `"duration"` |
| `scope` | yes | `"fleet"`: one value, set on the fleet approval. `"router"`: the fleet's value, which an administrator may change for one router |
| `default` | yes | the value until Tower sets one, in the type's own form (below) |

At most 32 entries.

## The types

!!! danger "A setting is not a place for a secret"
    There is no secret setting type. Every setting's value is shown in Tower to anyone who can
    see the App, and stored and delivered as plain text. Never declare a password, a token or
    a key as a setting, and never ask an administrator to type one into a setting's form.

| `type` | Also takes | `default` | `config_get` hands over |
|---|---|---|---|
| `number` | `unit` (1 to 15 bytes), `min`, `max` | a bare number within `min` and `max` | the number as written |
| `duration` | `min`, `max` | a quoted `"<n>ms"`, `"<n>s"`, `"<n>m"` or `"<n>h"`, at most a day, within `min` and `max` | whole milliseconds |
| `choice` | `choices` (1 to 16 quoted words of up to 31 characters), `labels` (one quoted label per choice) | one of its choices, quoted | the choice |
| `switch` | nothing more | `true` or `false` | `true` or `false` |
| `text` | nothing more | a quoted string of at most 255 bytes | the text |

A key the type doesn't take is refused by name: a `switch` with a `unit`, a `number` with
`choices`. `min` must not be above `max`, and the default must lie between them.

How the form looks is [`screen.toml`](screen.md)'s: which settings are
[advanced](screen.md#settings), in a closed fold, and which numbers have
[limits of the equipment's own](screen.md#limit), read on each router.

Your own software can read and change router settings through Tower's API too:
[Settings from your software](settings-api.md).

## A latch Tower turns off

!!! info "Since SDK 0.3.1"
    New with edge-runtime 1.2.0 on the router ([Changelog](changelog.md#031-2026-12-19)).
    On an older runtime nothing below happens, and nothing refuses the App.

An App cannot change its own settings. An App that stops itself for safety and must not start
again until a person says so - a ramp after a run or a safety stop, say - holds a latch, and
keeps it in its store so a restart does not clear it. A router whose storage refuses the
store loses that latch when it reboots, and the App would start again with its setting still
on.

So Tower keeps the latch for it. When your App:

- declares a `switch` setting with `key = "enable"` and `scope = "router"`, and
- publishes `app.<name>.latched` as `1` (any value but `0`) while it holds the latch, and `0`
  when it does not,

the router tells Tower at its next check-in, and Tower turns `enable` off for that router, as
if a person had saved it, with a History entry saying Tower did it because the App latched.
The router gets the value in its next settings delivery, which
[reaches your running App](#when-a-change-reaches-your-app), and `config_get` hands over
`false` from then on - after a reboot too, which is the point. A person turns `enable` on
again when it is safe, and that save reaches your App the same way.

Tower acts once each time `latched` goes to `1`, never turns `enable` on, and leaves a
`fleet` scope `enable` alone. Publish `latched` as often as you like: only a change reaches
Tower. A router that reboots before its next check-in has not told Tower, so keep the latch in
your store as well.

## Reading a setting

```c
char buf[256];
int n = config_get("hold", 4, buf, sizeof buf);   /* "30000": whole milliseconds */
```

In Rust, `config_get` hands over the text, `config_f64` parses a number, `config_duration_ms`
a duration's whole milliseconds and `config_switch` a switch's `true` or `false`. Each of the
three is `Ok(None)` for a key that is not there and an error for a value it cannot read. A text value
arrives without its quotes, its escaped quotes and backslashes decoded. A value is at
most 255 bytes, so a 256-byte buffer always takes it whole.

Tower checked the value against your entry before it reached the router, but your App should
still treat a value it cannot read as a refused setting, not fall back silently to its
default: the [tank-alarm sample](samples.md#tank-alarm) shows how.

## When a change reaches your App

!!! info "Since SDK 0.3.1"
    Needs edge-runtime 1.2.0. Before it, a delivered change reached a running App only
    when the router rebooted or its runtime or the App was reinstalled. An older runtime never
    calls `app_on_config`, and an App that exports it still runs there. A Python App has no
    `on_config`: it is restarted onto its new settings.

When the router applies a settings delivery that changes your App's settings, your App gets
the new values within a second or two, in one of two ways:

- **Live, if your App exports `app_on_config`.** `config_get` hands over the new values from
  then on, and the router calls `app_on_config()` once, between your App's other calls and
  never inside one. Your App keeps running and keeps everything in memory.
- **By a restart, if it does not.** `app_init` runs again and `config_get` hands over what
  Tower sent. The restart is not counted as a crash.

A change to anything else in your App's section - a mapping or its range, its equipment, the
section added or taken away - always restarts your App, even when it exports `app_on_config`:
those are what an administrator approved, and your App starts again on them. Every other App
on the router keeps running.

```c
TOWER_EXPORT(app_on_config) void app_on_config(void)
{
    char buf[256];
    int n = config_get("hold", 4, buf, sizeof buf);
    /* read it as app_init does, and act on the new value */
}
```

In Rust, export `#[no_mangle] pub extern "C" fn app_on_config()`. Keep what must outlive a
restart in your [store](#a-latch-tower-turns-off).

!!! info "Where settings reach the router"
    Tower sends your App's settings, with each router's mapping, in the router's config
    package, by itself, to every router whose collector Tower configures, with Edge Light 12.6
    or newer polling in bus mode - nearly every router. On any other router your App runs on
    its defaults. [`tower-app run`](testing.md#grants-and-mappings) lets you try Tower's values.

## When a new version of your App arrives

!!! info "Since edge-runtime 1.2.4"
    Before it, installing, updating or removing any App restarted every App on the router, and
    an updated App started on its defaults until Tower's settings for the new version arrived.

When a router installs, updates or removes your App, only your App starts, restarts or stops.
Every other App keeps running, with what it holds in memory, and the router's readings and
writes carry on. The old version is stopped before the new one starts, so two versions never
run at once.

An update keeps the settings the old version had, until Tower's settings for the new version
reach the router (usually seconds later). A setting is kept when the new version still
declares it, with the same type, and the old value passes the new version's checks (`min`,
`max`, its `choices`). Otherwise that setting starts on its new default, and the router's
Apps log says which one and why. So:

- Renaming a key, or changing its type (for example from `number` to `text`), starts it on
  its default, even when the old value would read as the new type.
- Narrowing a range or removing a choice starts a value outside it on its default.
- Changing a default moves every setting that stood at the old one, saved or not, to the new
  one. A value somebody had saved is back when Tower's settings arrive. The log does not name
  these.

Until Tower's settings for the new version arrive, the new version **reads none of its uses,
writes nothing and opens no network connection**: those are approved for each version, and an
approval for the old one does not carry. Your App should cope with a use that answers nothing
for a few seconds after an update, as it would with a missing reading.

What still restarts every App:

- An update of the router runtime itself (`edge-runtime`), and a router reboot. An App
  started then runs on its defaults until Tower's settings arrive, as before.
- Removing an App whose package Tower built before this release: its removal step is the old
  one. Installing and updating are not affected.
- A router runtime older than 1.2.4: every install, update or removal restarts every App.
