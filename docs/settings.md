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

Your own software can read and change router settings through Tower's API too:
[Settings from your software](settings-api.md).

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

!!! warning "In the field today"
    Tower does not deliver settings to routers yet. Until it does, an App on a router runs on
    its defaults. [`tower-app run`](testing.md#grants-and-mappings) lets you try Tower's values.
