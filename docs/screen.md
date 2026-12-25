# Your App's screens: screen.toml

!!! info "Since SDK 0.3.4"
    New in SDK 0.3.4 ([Changelog](changelog.md#034-2026-12-23)), `done` on a `[[say]]`
    included. Tower takes, keeps and draws the file. An older SDK sends it only with your
    source, never with `--no-source`, and checks nothing in it: Tower checks it when you send
    it.

`screen.toml` sits beside `app.toml` and says how people meet your App in Tower: a button that
starts it, the values at the top, a sentence for each state it can be in, and the tags that fit
the equipment you know. Tower reads it. **No router does**, and it is never in the package a
router installs, so it needs no runtime version and a mistake in it never stops your App.

The file is optional, and so is every part of it. An App without one gets the screens every App
has: its settings, what it uses, and whether it runs. It needs `app.toml` to say api 2 or 3.

`tower-app new` writes one that is all comments, and [`tower-app check`](testing.md) reads
yours with the rules Tower holds it to:

```console
$ tower-app check
app.toml: mixer 1.0.0, api 3, ... - the router takes it
screen.toml: a start switch, 1 advanced setting, 1 limit, 2 values at the top, 4 state sentences, 1 profile - Tower takes it
```

A whole one:

```toml
[start]
setting = "enable"
start = "Start mixing"
stop = "Stop mixing"
question = "Start mixing now?"
lists = ["target"]

[settings]
advanced = ["settle"]

[[limit]]
setting = "target"
min = "lowest"
max = "highest"

[show]
uses = ["speed", "speed_set"]

[status]
key = "state"

[[say]]
value = 0
text = "Ready to start."

[[say]]
value = 2
text = "Mixing at {speed}, target {target}, {left_s} left."
tone = "good"

[[say]]
value = 3
text = "Done. Mixed at {target}."
tone = "good"
done = true

[[say]]
value = 9
text = "Waiting: the motor isn't in automatic."
tone = "problem"
hint = "Set the motor's operation mode to automatic."

[profile_setting]
setting = "kind"
equipment = "motor"

[[profile]]
stem = "acme-2"
equipment = "motor"
choice = "BIG-2"
tags = ["speed=Trends.Speed", "speed_set=Drive.SpeedSet"]
not_needed = ["mode"]
```

## `[start]`

The setting that starts and stops your App. With it Tower shows a start and a stop button in
place of the switch, for an App that has at least one [`[[uses]]`](named-io.md). The stop button
stands at the top, beside what your App says, for as long as the switch is on.

| Key | Value |
|---|---|
| `setting` | the key of a [`[[config]]`](settings.md) of type `switch`, scope `router`, default `false`: an App starts when a person starts it |
| `start`, `stop` | the buttons' words, 1 to 32 bytes each |
| `question` | optional: what Tower asks before it starts, 1 to 120 bytes |
| `lists` | optional: up to 8 setting keys whose values the question repeats |

A start reaches your App in one step where Tower knows your App runs there with the switch off:
the settings as the person left them and the switch, on, arrive together, in one
[`app_on_config`](settings.md#when-a-change-reaches-your-app). So read every setting again when
the switch goes on. Otherwise Tower sends the settings first, with the switch off, and turns the
switch on once the router runs them. A start that the router has not taken 3 minutes after
the press is dropped, and Tower does not turn the switch on later by itself. Where your App has
a write use, Tower asks before it starts and before it stops.

The start setting has no fleet value: it is on only where a person started your App, or
software of the customer's turned it on through
[the settings API](settings-api.md).

Your App must do nothing to the equipment while the switch is off, and stop when it goes off.
Export [`app_on_config`](settings.md#when-a-change-reaches-your-app) so a change reaches it
without a restart. An App that stops itself for safety keeps
[a latch](settings.md#a-latch-tower-turns-off), which turns the switch off in Tower too.

## `[settings]`

!!! info "Since SDK 0.3.5"
    New in SDK 0.3.5 ([Changelog](changelog.md#035-2026-12-25)). An SDK up to 0.3.4 refuses
    `[settings]` and `[[limit]]`.

`advanced` lists the keys of the [`[[config]]`](settings.md) settings few people change, 1 to 32
of them. Tower puts them in a closed fold, **Advanced settings (8)**, under the others. They
are saved with the rest whether the fold is open or not, and it opens by itself when a value in
it is refused. The start setting can't be one: it is a button.

## `[[limit]]`

The range in your `app.toml` is one for every router. The equipment on one router often takes
less: a drive set up for 35 to 60 Hz. When your App reads those two ends, name them here, and
the setting's field shows them:

```toml
[[limit]]
setting = "target"
min = "lowest"
max = "highest"
```

| Key | Value |
|---|---|
| `setting` | the key of a [`[[config]]`](settings.md) of type `number`, scope `router`, in one `[[limit]]` only |
| `min`, `max` | the [`[[uses]]`](named-io.md) names whose readings are the lowest and highest value here. One of them may be left out |

Two different uses, on one `[[equipment]]`, and in the setting's own unit where both say one. At
most 32 tables.

Under the field Tower says "35 to 60 Hz on this" and your equipment's `label`, and refuses a
save or a start with a value outside it. The readings only narrow the setting's own `min` and
`max`, never widen them. When a reading is missing or old, or the two leave no range, Tower
shows and holds the range in your `app.toml`.

This is help for the person at the page, not a safeguard. A reading can be a poll interval
old, and the fleet's values and [the settings API](settings-api.md) are held to your `app.toml`
alone. So your App still checks the value against the equipment before it writes.

## `[show]`

`uses` lists up to four [`[[uses]]`](named-io.md) names, reads or writes. Their newest readings
stand at the top of your App's screen, each with its age. They are the readings the platform
has, so they can be a poll interval old, and more on a router that is offline. For a write,
Tower shows what your App last wrote, "written 12 s ago", when that is newer than the reading.

While your App is started, or runs and has no start switch, an open screen reads them and the
state again every 10 seconds.

## `[status]` and `[[say]]`

`[status]` names a [`[[publish]]`](manifest.md#publish) key, and each `[[say]]` is the sentence
for one of its values. Your App sends the number; Tower holds the words.

| Key | Value |
|---|---|
| `[status]` `key` | a `[[publish]]` key with an `every` of `"5m"` or less |
| `[[say]]` `value` | a whole number from 0 to 999999, once in the file |
| `[[say]]` `text` | the sentence, 1 to 160 bytes |
| `[[say]]` `tone` | optional: `info` (the default), `good`, `warning` or `problem` |
| `[[say]]` `hint` | optional: what a person can do about it, up to 200 bytes |
| `[[say]]` `done` | optional: `true` when your App has finished what a start asked for. The default is `false`. Needs `[start]` |

At most 32 `[[say]]` tables. `text` and `hint` are plain text, and may name values in braces:
`{target}` is a setting, a use or a `[[publish]]` key, shown with its unit. A name that is more
than one of the three is refused, and so is a brace around anything else. A `[[publish]]` key
named in a sentence needs an `every` of `"5m"` or less too, so Tower can tell a value that has
not changed from one that stopped coming.

Call `publish` with the state on every tick: the router sends it once per `every`. When the
newest state is old, or is a number no `[[say]]` has, Tower says only that your App is running
and how old the last state is. It never shows an old sentence as the current one. A state your
App sent before the router took its newest settings is an old one too: Tower says "Settings
sent" and waits up to a minute for the next.

Tower shows the sentences for an App that has at least one [`[[uses]]`](named-io.md).

`done = true` is for a job that ends while the switch is still on. While that sentence is the
current one, Tower shows the start button again, and **Save without starting** beside it, in
place of the stop button. Either press turns the switch off first: a start then turns it on
again with the new values, and Save without starting leaves it off. An App whose only setting
is its start switch has nothing to save, so it keeps the stop button. Your App sees the switch go
off and on, and begins again. When the state is old, unknown or not marked, the stop button
stays, so mark only a state in which your App writes nothing more. New values from the fleet or
from [the settings API](settings-api.md) do not turn the switch off: your App gets them with
the switch on, and decides itself whether to begin again.

This part needs what [`[[publish]]`](manifest.md#publish) needs: api 3, edge-runtime 1.2.0 and
Edge Light 13.7 on the router. An App on api 2 can ship every other part.

## `[profile_setting]` and `[[profile]]`

What you already know about equipment your App runs on. A customer's administrator approves
your App once for each equipment profile, and starts from what you write here.

`[profile_setting]` is for an App with a setting that says which equipment it is talking to. It
names the `setting` (type `choice` or `text`, scope `router`) and the
[`[[equipment]]`](named-io.md) key it is about. Tower fills it in from the router's own
equipment once the profile is approved, over the fleet's value, and a person can change it on
one router.

Each `[[profile]]` is about one profile on one of your `[[equipment]]` keys:

| Key | Value |
|---|---|
| `stem` | the profile's name as Tower's equipment list spells it, such as `acme-2` |
| `equipment` | one of your `[[equipment]]` keys |
| `choice` | optional: the value for `[profile_setting]`, which must be on the same equipment |
| `tags` | optional: a list of `"<use>=<tag>"`, the tag to suggest for each use |
| `not_needed` | optional: read uses this equipment has no tag for |

At least one of the last three, at most 64 tables, and a stem once per equipment. Suggestions
grant nothing: the administrator sees each tag, can pick another, and approves. For a new
version Tower shows them what changed since the last approved one: a tag, a write's range or
how often it may go out, and uses added or removed. A tag the
profile does not have is not filled in. A use in `not_needed` can be approved with no tag, and
`tag_get` then answers `TOWER_E_NONE` for it as for
[any use mapped to nothing](named-io.md#using-them-from-your-code), so your App must work
without it. A write can never be left out this way.

## Read it before you send it

`tower-app preview` prints the screens as text, from your `app.toml` and `screen.toml`. It
refuses what `tower-app check` refuses. Part of what the file above prints:

```console
$ tower-app preview
...
  One of these, by the number you publish as "state":
         0  Ready to start.
         2  Mixing at <Motor speed>, target 42.5 Hz, <Time left> left.
         3  Done. Mixed at 42.5 Hz.
            Finished: the start button is back.
         9  [problem] Waiting: the motor isn't in automatic.
            Set the motor's operation mode to automatic.
...
AFTER [Start mixing...]
  Start mixing now?
    Router                    <router>
    Writes to                 Speed setpoint
    Target speed              42.5 Hz
    [Start mixing]  [Cancel]
```

It is a sketch: it asks no router and no Tower, so a reading is `-`, each setting has your
default, and a value in a sentence is its label in `<>`. It draws an App that runs and is
approved, not one that waits or a router that is offline.

## Rules for the file

`screen.toml` is read like `app.toml`: UTF-8, at most 16384 bytes, `key = value` lines, `#`
comments, quoted strings, and lists that may span lines. An unknown section or key is refused,
and so is a key given twice. A version's `screen.toml` is fixed once Tower has it: to change a
word, send a new version. When it changes, a person reviews that version, even for a partner
whose updates the automatic review may add.
