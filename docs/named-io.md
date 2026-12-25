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
| `key` | yes | quoted, up to 31 printable ASCII characters, none of `. " ' : = , * > [ ] { } # \` and no spaces; each key once |
| `label` | yes | quoted, 1 to 64 bytes: what an administrator reads |
| `description` | no | quoted, at most 200 bytes |

At most 8. Declare one for each piece of equipment your App tells apart: three tanks are
three `[[equipment]]` keys. On each router Tower binds each key to the one equipment whose
model the approval covers; where two fit, the customer's administrator picks which is which
on that router. A key bound to nothing reads every use on it as missing, and the others work.

## `[[uses]]`

| Key | Required | Value |
|---|---|---|
| `name` | yes | quoted, the same rule as an equipment key: the name your code passes; each name once |
| `label` | yes | quoted, 1 to 64 bytes |
| `equipment` | yes | the `key` of an `[[equipment]]` this manifest declares |
| `access` | yes | `"read"` or `"write"` |
| `unit` | no | quoted, 1 to 15 bytes, shown beside the value |
| `min`, `max` | no | numbers; `min` no higher than `max`. For a write, the range it may ever ask for |
| `min_interval_ms` | no | a write only: 0 to 86400000, at least this long between two writes |

At most 32. At api 2 and 3 an App reads only its own uses and its own `app.<name>.` tags,
never another App's, and a use is always a register of the router's equipment. Tower's approval of each
router can narrow a write's range and lengthen its
interval, never the reverse.

A write use may be any register or coil the equipment's profile lets Modbus write: a
setpoint, a mode, or a command such as start or stop, on any kind of equipment. Every write
use gets the same review and approval; none is refused or limited for being a command.

## How Tower maps your uses

When an App is approved, a Hillcrest administrator maps each of its uses to a register, once
for each equipment model (Tower's Modbus profile for it) the App supports. Every router with
that model then uses the same mapping, and so does your App's next version. Tower suggests a register for each use: one whose name
holds every word of the use's name (`motor_freq` suggests `MotorFreq`, never
`DriveFreqSet`), the one that shares most words with the use's label and unit where several
do, and for a write use only a register Modbus can write. The administrator checks each
suggestion and picks the rest by hand.

So name and label your uses in the words the equipment's registers use. If you know which
register each use means on a model, send Hillcrest that table with your first version: it is
what the administrator maps from.

## Reading and writing on the router

**How often a use is read.** The router polls each piece of equipment on two intervals of its
own, fast and slow, that the customer sets in Tower for that router; a use is read on its
register's interval. There is no interval per App or per use. Every polled value is also sent
to the platform, so a faster poll costs the router's data too. When your App needs a value
more often than its poll, ask for it with [`read_now`](host-api.md#read_now): a fresh read of
one use, answered in `app_on_reply`, at most every 500 ms per use, two at a time and eight a
tick ([Limits](limits.md)). Its value is your App's alone and is not sent to the platform.

**What a value says.** `tag_get` answers a use's last polled value and its quality: a value
from the equipment is good or bad, never stale. It carries no time: to know how old a value
is, note `now_ms()` when `app_on_tag` hands you each new one, or ask `read_now`.

**How many digits a value has.** A register with a scale or an offset, and a float register,
gives a number rounded to six significant digits: `54.96`, never `54.959999084`, and `1234567.8`
arrives as `1234570`. A whole-number register with neither gives its number exactly (a 64-bit one
only up to 2^53, as a value is a double), and a coil gives 0 or 1. It is the same for a polled
value, for `read_now` and for the value `write_req` reads back. Nothing is rounded after that:
sums and differences of readings carry the usual floating-point error, so compare them with a
tolerance. A value read back can also differ from the one you wrote by the register's own step.
[Settings](settings.md) and stored values are not rounded.

**How a write goes out.** A write is sent at once, not on the next poll, whatever the
register's interval: a holding register with function 06 (16 when the value takes more than
one register), a coil with function 05. `write_req` hands the register's value read back
after the write in `app_on_reply`; `tower_write_use` does not wait for it.

**Nothing arbitrates writers.** Another App, or a person in Tower, may write the same
register: the last write wins, and the router does not tell your App. Write as if the value
can change under you, and read it back when it matters. When your App ends, is stopped or is
removed, the router writes nothing on its behalf: the equipment keeps the last value written.

## Using them from your code

The host functions are the same at every api; what changes is what a name means. In C:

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

!!! info "Where the mapping reaches the router"
    Tower sends each router's mapping, with your App's settings, in the router's config
    package, by itself, to every router whose collector Tower configures, with Edge Light 12.6
    or newer polling in bus mode - nearly every router. On any other router your App reads
    every use as missing, has every write refused, and runs on its settings' defaults. Write
    your App so that "no reading" is safe, and test the mapped case with
    [`tower-app run`](testing.md#grants-and-mappings).
