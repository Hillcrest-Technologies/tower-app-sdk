# Settings from your software

!!! info "Since SDK 0.3.1"
    This page came with SDK 0.3.1 ([Changelog](changelog.md#031-2026-12-19)). The API it
    describes is Tower's, so it works with any App at api 2 whatever SDK built it.

Your own software can read an App's [settings](settings.md) on one router and change the
ones declared `scope = "router"`, through Tower's API. It can also [read whether the App
runs](#whether-the-app-runs) there. It is the same change an administrator
makes in the App's settings form, checked the same way, and the router gets it the same way.

## The key

Every call carries an API key from Tower:

```
Authorization: Bearer <key>
```

A Hillcrest superuser makes the key for your customer's organisation and ticks **App
settings** on it. When they share it with your organisation, your tenant administrator gets
it once from **API keys** in Tower's menu. A key without the tick is refused with a 403. The key reaches only the
routers of that organisation it is limited to. Its **Writes on** switch pauses every change the key makes: while it
is off, a `GET` still works and a `PUT` answers 403.

Keep the key out of your App and out of its settings. It belongs to the software that calls
Tower, never to a router.

## Read the settings

```
GET https://tower.example/api/v1/dispatch/devices/{serial}/apps/{app}/settings
```

`{serial}` is the router's serial and `{app}` the App's name from its `app.toml`. The answer
lists every setting of the App version the router runs:

```json
{
  "serial": "RTR0001",
  "app": "tank-alarm",
  "version": "1.2.0",
  "settings": [
    {
      "key": "low_level",
      "label": "Low level alarm",
      "type": "number",
      "scope": "router",
      "value": 2.0,
      "source": "router",
      "fleet_value": 1.5,
      "default": 1.5,
      "unit": "m",
      "min": 0.5,
      "max": 10,
      "choices": [],
      "changeable": true
    }
  ]
}
```

| Field | What it says |
|---|---|
| `value` | The value on this router. |
| `source` | Where it comes from: `router` (set for this router), `equipment` (the router's equipment says it, by your [`[profile_setting]`](screen.md#profile_setting-and-profile)), `fleet` (the fleet's value) or `default` (your `app.toml`'s). |
| `fleet_value` | The value every router without its own has. |
| `default` | The `default` your `app.toml` declares. |
| `changeable` | `true` for a `scope = "router"` setting, the only kind a `PUT` takes. |

An App that declares no settings answers an empty list.

## Change the settings

```
PUT https://tower.example/api/v1/dispatch/devices/{serial}/apps/{app}/settings
Content-Type: application/json

{"values": {"low_level": 2.5, "hold": 60000}}
```

`values` maps a setting's key to its new value:

| `type` | Send |
|---|---|
| `number` | a number within `min` and `max` |
| `duration` | whole milliseconds, within `min` and `max` |
| `choice` | one of its `choices`, as a string |
| `switch` | `true` or `false` |
| `text` | a string of at most 255 bytes |

`null` takes a setting back to the fleet's value. A key you leave out is not changed. A value
equal to the fleet's is not kept, so that router follows the fleet again when the fleet's value
changes.

The answer is the same as a `GET`'s, with the new values. Tower sends them to the router
at once in a config package, or when the package already on its way has landed, unless an
administrator has switched sending off or held it for that router. Two changes made before the
first is sent reach the App as one: it reads the last value only. The App reads them with `config_get` from then on.
Each change is written to the router's history in Tower under the key's name.

### All or nothing

Tower checks every value before it saves any. One refused value refuses the whole `PUT`, and
the 400 names each key it refused:

```json
{
  "detail": "Nothing was saved.",
  "errors": {
    "pump_mode": "This App has no setting called pump_mode.",
    "mode": "Pump mode is set for the whole fleet, not per router."
  }
}
```

A `PUT` with no `values` is a 400 too.

## Whether the App runs

```
GET https://tower.example/api/v1/dispatch/devices/{serial}/apps/{app}
```

The same key and tick read whether the App runs on that router, as Tower shows it on the
router's page:

```json
{
  "serial": "RTR0001",
  "app": "tank-alarm",
  "version": "1.2.0",
  "state": "running",
  "word": "Running",
  "since": "2026-12-21T08:00:00+00:00",
  "reason": "",
  "restarts": 1,
  "window_s": 600,
  "last_end": "It missed its tick and the watchdog stopped it.",
  "last_end_at": "2026-12-21T09:55:10+00:00",
  "reported_at": "2026-12-21T09:55:12+00:00",
  "last_check_in": "2026-12-21T10:01:40+00:00"
}
```

| Field | What it says |
|---|---|
| `version` | The App version the router says it runs. |
| `state` | `running`; `starting`; `restarting` (it ended and is being started again); `parked` (ended five times in ten minutes, and stopped until it is restarted); `refused` (the router will not load it); `unknown`; `not_reported` (the router has said nothing about its Apps); or `not_listed` (the router runs more Apps than it reports). |
| `word` | The word Tower shows for `state`. |
| `since` | When it entered `state`, or `null` when the router's clock was not set. |
| `reason` | Why it is parked or refused, or empty. |
| `restarts` | How many times it ended in the last `window_s` seconds. |
| `last_end`, `last_end_at` | Why and when it last ended, or empty and `null`. |
| `reported_at` | When the router last wrote down its Apps' state. |
| `last_check_in` | When the router last checked in with Tower. |

The answer is what the router said at its last check-in: Tower never asks a router, so an App
that stopped since then still reads as it was. Compare `last_check_in` with the time now.

## When Tower says no

| Status | Why |
|---|---|
| 400 | A value was refused (above), or the body named no setting. Nothing was saved. |
| 403 | The key has no **App settings** tick, or (on a `PUT`) its **Writes on** is off. |
| 404 | No router with that serial among the routers the key reaches. |
| 409 | The router does not report that App, or (for its settings) runs a version of it Tower does not have. |

Every answer but a 200 carries `detail`, a sentence you can show a person as it is.

## What it does not do

- It changes router settings only. A `scope = "fleet"` setting is set on the App's fleet
  approval in Tower, by a person.
- It changes one router per call.
- It does not start, stop or restart an App: a person does that on the router's page in Tower.
- It does not wait for the router. A `200` means Tower saved the values; the router has them
  once it collects the config package, which an offline router does when it is back.
