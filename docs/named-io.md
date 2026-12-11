# Equipment and named values

At api 2 an App never names a tag or a register. It names the **equipment** it works with
and each **value it uses by its meaning**: a tank's level, a drive's speed setpoint, its run
command. When an administrator approves the App, Tower maps each of those names to the tags
and registers of each equipment model it supports, and each router to its own equipment. One
App then works across makes and models of the same kind of equipment.

```toml
[[equipment]]
key = "drive"
label = "The pump's drive"
description = "The App reads its frequency and sets its speed."

[[uses]]
name = "motor_freq"
label = "Motor frequency"
equipment = "drive"
access = "read"
unit = "Hz"

[[uses]]
name = "speed_set"
label = "Speed setpoint"
equipment = "drive"
access = "write"
unit = "Hz"
min = 30
max = 60
min_interval_ms = 1000
```

## `[[equipment]]`

| Key | Required | Value |
|---|---|---|
| `key` | yes | a quoted word of up to 31 characters, no spaces, dots, quotes or `: = ,`; each key once |
| `label` | yes | quoted, 1 to 64 bytes: what an administrator reads |
| `description` | no | quoted, at most 200 bytes |

At most 8.

## `[[uses]]`

| Key | Required | Value |
|---|---|---|
| `name` | yes | a quoted word of up to 31 characters, no spaces, dots, quotes or `: = ,`: the name your code passes; each name once |
| `label` | yes | quoted, 1 to 64 bytes |
| `equipment` | yes | the `key` of an `[[equipment]]` this manifest declares |
| `access` | yes | `"read"` or `"write"` |
| `unit` | no | quoted, 1 to 15 bytes, shown beside the value |
| `min`, `max` | no | numbers; `min` no higher than `max`. For a write, the range it may ever ask for |
| `min_interval_ms` | no | a write only: 0 to 86400000, at least this long between two writes |

At most 32. Tower's approval of each router can narrow a write's range and lengthen its
interval, never the reverse.

## Using them from your code

The host functions are the same as at api 1; what changes is what a name means. In C:

```c
double level;
int q = tag_get("level", 5, &level);         /* a [[uses]] name, not a tag */
if (q == TOWER_E_NONE) {
    /* no reading: this router maps level to nothing, or it has no value yet */
}

tag_subscribe("motor_freq", 10, namebuf, sizeof namebuf);
/* app_on_tag is handed "motor_freq", never the router's tag */

int rc = tower_write_use("speed_set", 45.0);  /* a write use, by its name */
```

| Call | At api 2 |
|---|---|
| `tag_get(name, ...)` | `name` is a use. Its quality, or `TOWER_E_NONE` when this router maps it to nothing, or `TOWER_E_REFUSED` for a raw tag or a name the manifest does not declare. Your own `app.<name>.` tags read back as at api 1 |
| `tag_subscribe(name, ...)` | `name` is a use; `app_on_tag` is handed the use's name. A use mapped to nothing gives a handle that never fires |
| `tower_write_use(name, value)` | `name` is a use with `access = "write"`. `tower.h`'s helper calls the `write` import with the use's name and an empty register. 0 when sent; `TOWER_E_RANGE` outside the use's range or the router's; `TOWER_E_TOO_SOON` inside `min_interval_ms`; `TOWER_E_REFUSED` for a read use, an undeclared name or a use mapped to nothing; `TOWER_E_BAD_ARG` for api 1's role-and-register form |

In Rust, `tag_get("level")` and `tag_subscribe("motor_freq")` take the use's name the same
way, and `write_use("speed_set", 45.0)` writes through a use. A refused write is in the App's write log with the router's sentence: every write
within a tick's 16, and the first one past them; the rest of that tick's are only answered
(`TOWER_E_FULL`). At start the App's log names the uses this router maps to nothing.

!!! warning "In the field today"
    Tower does not deliver each router's mapping yet. Until it does, an api 2 App on a router
    reads every use as missing, has every write refused, and runs on its settings' defaults.
    Write your App so that "no reading" is safe, and test the mapped case with
    [`tower-app run`](testing.md#grants-and-mappings).
