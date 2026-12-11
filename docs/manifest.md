# app.toml reference

`app.toml` sits beside your source and says what your App is and everything it may touch.
`tower-app check` reads it with the **same parser the router uses**, so a manifest `check`
accepts is one a router accepts, and when it refuses one, you read the router's own sentence.

There are two versions of the manifest, chosen by its `api` key:

- **api 2**, for every new App. The App names the equipment it works with and the values it
  uses **by meaning** (`[[equipment]]`, `[[uses]]`), and declares typed settings Tower draws
  as a form (`[[config]]`). Each router maps those names to its own equipment, so one App
  works across equipment makes.
- **api 1, deprecated.** The App names tags and registers directly (`reads`, `[[writes]]`, a
  flat `[config]`). Routers still run it and `check` still accepts it, with a note; it is
  [described at the end](#api-1-deprecated).

A manifest of one api refuses the other's sections. api 2 needs a router runtime that reads
it; an older one refuses the manifest with "asks for api 2".

```toml
name = "tank-alarm"
version = "2.0.0"
api = 2
description = "A high and a low alarm on one tank's level."
tick_ms = 1000

[[equipment]]
key = "tank"
label = "Tank level sensor"

[[uses]]
name = "level"
label = "Tank level"
equipment = "tank"
access = "read"

[[config]]
key = "high"
label = "High alarm at"
type = "number"
default = 90
scope = "router"
```

The parser is strict on purpose: an unknown key, an unknown section, a key given twice or a
value out of range is refused with a sentence naming it. Each table is checked whole when the
next one starts. Comments start with `#`. An array may span lines.

## Top-level keys

| Key | Required | Value |
|---|---|---|
| `name` | yes | 1 to 59 letters, digits, `_`, `@`, `+` and `-`, quoted. Your tags are published under `app.<name>.` |
| `version` | yes | quoted, 1 to 32 characters |
| `api` | yes | `2` (or `1`, deprecated) |
| `description` | no | quoted, at most 200 bytes: what the App does, shown to administrators |
| `memory_pages` | no | 1 to 64 pages of 64 KiB the App may use; default 16. The SDK's builds start with 2 |
| `tick_ms` | no | 100 to 60000, how often `app_tick` runs; default 1000 |

## `[[equipment]]`, `[[uses]]` and `[[config]]`

| Section | What it declares | At most | Page |
|---|---|---|---|
| `[[equipment]]` | each piece of equipment the App works with: a key, a label, a description | 8 | [Equipment and named values](named-io.md) |
| `[[uses]]` | each value the App reads or writes, by its meaning | 32 | [Equipment and named values](named-io.md) |
| `[[config]]` | each setting, typed: number, choice, switch, text or duration | 32 | [Settings](settings.md) |

An App may declare none of them: the SDK's starter reads nothing and has one setting.

## Limits on the file

At most 16384 bytes, no line longer than 4095 bytes, and text only.

## api 1 (deprecated)

An api 1 manifest names tags and registers directly. Routers still run it, and
`tower-app check` accepts it, says `api 1` in its summary and adds a note that api 1 is
deprecated. New Apps use api 2.

```toml
name = "pump-guard"
version = "1.0.0"
api = 1
memory_pages = 2
tick_ms = 1000
reads = ["pump1.>"]

[config]
limit = 55.0

[[writes]]
role = "drive"
register = "VSD.FreqSet"
min = 30
max = 60
min_interval_ms = 1000
```

- **`reads`**: up to 16 quoted tag patterns the App may read. A pattern is a dot-separated tag
  name where `*` stands for exactly one part and `>`, last, for all the rest: `"pump1.freq"`,
  `"pump1.>"`, `"*.freq"`.
- **`[config]`**: up to 32 keys of letters, digits, `_` and `-` (up to 63 characters), each a
  quoted string of up to 255 bytes or a single bare number or word. `config_get` hands a
  quoted string over without its quotes and with its escapes decoded (`\"`, `\\`, `\n`,
  `\t`), and a bare number or word as written.
- **`[[writes]]`**: each register write the App may ever ask for, at most 16. `role` is a
  quoted word of up to 31 characters, `register` a quoted name of up to 95, `min` and `max`
  numbers, `min_interval_ms` 0 to 86400000. A grant can narrow the range and lengthen the
  interval, never the reverse.
