# app.toml reference

`app.toml` sits beside your source and says what your App is and everything it may touch.
`tower-app check` reads it with the **same parser the router uses**, so a manifest `check`
accepts is one a router accepts, and when it refuses one, you read the router's own sentence.

There are three versions of the manifest, chosen by its `api` key:

- **api 3**, api 2 with [`[[network]]`](#network) and [`[[publish]]`](#publish). Use it when
  your App connects to your own systems or sends values to the customer's dashboards;
  otherwise api 2 is enough.
- **api 2**, for every new App. The App names the equipment it works with and the values it
  uses **by meaning** (`[[equipment]]`, `[[uses]]`), and declares typed settings Tower draws
  as a form (`[[config]]`). Each router maps those names to its own equipment, so one App
  works across equipment makes.
- **api 1, deprecated.** The App names tags and registers directly (`reads`, `[[writes]]`, a
  flat `[config]`). Routers still run it and `check` still accepts it, with a note; it is
  [described at the end](#api-1-deprecated).

A manifest of one api refuses the other's sections: api 2 and 3 refuse api 1's, and only
api 3 takes `[[network]]`. api 3 takes everything api 2 does, so one App can write a drive
through a write `[[uses]]` and talk to the internet through `[[network]]`: see
[a drive write and a broker in one App](network.md#drive-and-broker). Each needs a router runtime that reads it; an older one refuses the
manifest with "asks for api 2" or "asks for api 3".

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
| `version` | yes | quoted, 1 to 32 characters; to send it to Tower, digits and dots with at most one `~alpha`, `~beta`, `~pre` or `~rc` suffix (`1.2.0`, `1.2.0~beta.1`), or `-dev.N` for a [dev build](packing.md#submit) (`1.2.0-dev.3`) |
| `api` | yes | `2`, `3` with `[[network]]` or `[[publish]]` (or `1`, deprecated) |
| `description` | no | quoted, at most 200 bytes: what the App does, shown to administrators |
| `memory_pages` | no | 1 to 64 pages of 64 KiB the App may use; default 16. The C and Rust starters use 2, the Python starter 8 |
| `tick_ms` | no | 100 to 60000, how often `app_tick` runs; default 1000 |

## `[[equipment]]`, `[[uses]]` and `[[config]]`

| Section | What it declares | Its key or name | At most | Page |
|---|---|---|---|---|
| `[[equipment]]` | each piece of equipment the App works with: a key, a label, a description | `key`: up to 31 printable ASCII characters, none of `. " ' : = , * > [ ] { } # \` and no spaces | 8 | [Equipment and named values](named-io.md) |
| `[[uses]]` | each value the App reads or writes, by its meaning | `name`: the same rule as an equipment key | 32 | [Equipment and named values](named-io.md) |
| `[[config]]` | each setting, typed: number, choice, switch, text or duration | `key`: letters, digits, `_` and `-`, up to 63 characters | 32 | [Settings](settings.md) |
| `[[network]]` (api 3) | each place on the internet the App may connect to | `name`: letters, digits and `_`, up to 32 characters | 16 | [below](#network), [Network](network.md) |
| `[[publish]]` (api 3) | each value the App sends to the platform | `key`: letters, digits and `_`, up to 32 characters | 32 | [below](#publish) |

Each key or name is given once in its table.

An App may declare none of them: the SDK's starter reads nothing and has one setting.

## `[[network]]`

*Since SDK 0.3.2, api 3.* Each `[[network]]` table is one place your App may open a
connection to. Your App names the entry, never an address, so it cannot reach anything the
manifest does not list. An App with no `[[network]]` has no network.

Tower takes api-3 versions, and its reviewer sees each version's entries. Routers connect from
edge-runtime 1.2.0, once the customer's administrator approves the entries. The
calls that open a connection are on the [Network](network.md) page.

```toml
[[network]]
name = "erp"                  # what the App calls it
direction = "out"             # only "out" for now
protocol = "tls"              # tcp, udp or tls
host = "api.partner.example"  # a DNS name, an address or a network
port = 443                    # one port, or a range "8000-8010"
purpose = "Send run reports"  # shown to reviewers and administrators

[[network]]
name = "historian"
direction = "out"
protocol = "tcp"
host = { config = "historian_host" }  # the customer's administrator types it
port = 502
purpose = "Mirror readings to the site historian"
```

| Key | Value |
|---|---|
| `name` | 1 to 32 letters, digits and `_`, quoted; once in the App |
| `direction` | `"out"`: your App opens the connection. Incoming connections come later |
| `protocol` | `"tcp"`, `"udp"`, or `"tls"`: TCP with the router doing TLS, so your App sends and receives plain bytes |
| `host` | a DNS name such as `"api.partner.example"` (no wildcards), an IPv4 or IPv6 address, or a network no wider than `/24` (IPv6 `/56`) such as `"203.0.113.0/24"`; or `{ config = "<key>" }` naming a `[[config]]` setting of type `text` |
| `port` | 1 to 65535, or a quoted range of at most 100 ports such as `"8000-8010"` |
| `purpose` | quoted, 1 to 120 bytes: what your App sends there, in words a customer reads |
| `ca` | optional, `"tls"` only: `"sha256//"` and the base64 of the SHA-256 of a certificate's public key (its SubjectPublicKeyInfo), for a server the router's CA bundle does not sign: the server's own certificate (self-signed or from your partner's own CA), or your partner's CA when the server sends it in its chain; or `{ config = "<key>" }` naming a `[[config]]` setting of type `text` that holds such a pin |

At most 16 entries. `check` refuses a loopback, link-local, multicast or unspecified address,
which no App ever reaches, and an IPv4-mapped IPv6 address (write the IPv4 one). A host
from a setting is held to the same rules when the administrator saves it, and a pin from a
setting to the `ca` rule.

Your App reaches equipment only through `[[uses]]`, never by a connection of its own. The
router decides at connect time what an entry may reach: never the router itself, its local
networks or the VPN, whatever a name resolves to. Each version that adds or changes an entry
is reviewed by a person at Hillcrest, and a private address in an entry is raised to the
reviewer. Each customer's administrator approves the entries before the version
installs on their routers.

From edge-runtime 1.2.0, a `"tls"` entry is trusted when the router's CA bundle signs the server's certificate chain, or
when the server's own certificate carries the entry's `ca` key, or when a CA certificate the
server sends in its chain carries it and signs the server's. A CA the server does not send cannot
be found by its key, so for a server that sends its certificate alone, pin the server's own
certificate. Either way the certificate must name the entry's host, be inside its dates by the
router's clock, and be one for a server: a certificate whose key usage allows only a client is
refused, pinned or not. The router speaks TLS 1.2
(ECDHE with RSA or ECDSA, AES-GCM or ChaCha20-Poly1305), so a server that offers only TLS 1.3 is
refused. To make a pin from a certificate:

```
openssl x509 -in server.pem -pubkey -noout | openssl pkey -pubin -outform der \
  | openssl dgst -sha256 -binary | openssl base64
```

## `[[publish]]`

*Since SDK 0.3.3, api 3.* Each `[[publish]]` table is one value your App sends to the
customer's dashboards on the platform. Your App calls `publish("<key>", value)`
([host API](host-api.md#publish)); the router sends the value under the platform key
`app_<App name>.<key>`, the name's characters other than letters, digits and `_` written as `_`
(so `tank-alarm` and `tank_alarm` would send under the same keys). It needs no `[[network]]` entry, no
TLS and no retries of yours: the router sends it the way it sends its own readings. The tag
`app.<App name>.<key>` is `publish`'s alone: `tag_publish` on it is refused.

```toml
[[publish]]
key = "tank_level_pct"   # what the App calls it, and the platform key's end
label = "Tank level"     # shown to reviewers and administrators
unit = "%"               # optional
every = "1m"             # optional: at most this often; none sends on change
```

Nothing is sent until your App calls `publish`: the router sends nothing on a schedule of its
own. Call it every tick with the current value. With no `every`, a value equal to the last
one sent is not sent again, and a change within a second of the last is dropped, not kept
for later. Give a key an `every` when the dashboard must keep receiving it while it does not
change. `publish` takes a finite number and no quality: when your App has no good reading,
send nothing, and the key stops updating on the dashboard.

| Key | Value |
|---|---|
| `key` | 1 to 32 letters, digits and `_`, quoted; once in the App |
| `label` | quoted, 1 to 64 bytes: what the value is, in words a customer reads |
| `unit` | optional, quoted, 1 to 15 bytes |
| `every` | optional: a duration from `"1s"` to `"24h"`, such as `"1m"`. The value goes at most this often, and a `publish` sooner is dropped. With no `every` the value goes when it changes, at most once a second, and the same value again sends nothing |

At most 32 tables. A dropped value is not kept for later: the next `publish` sends the newer
value. The router counts the values it dropped.

Each value carries the router's time when it was published (none while the router's clock is
not yet set). While the router is offline it keeps the values to send, with its own readings,
and sends them when it is back ([Limits](limits.md)). Only `[[publish]]` values leave the
router this way: your App's log lines stay on the router, where the customer reads them in
Tower. A dev build publishes as a reviewed version
does.

Routers take `[[publish]]` and the `publish` call from edge-runtime 1.2.0. Tower refuses a
version whose module calls `publish` and whose `app.toml` lists no `[[publish]]`, as
`tower-app check` does. The values reach the platform from routers with Edge Light 13.7 and
edge-runtime 1.2.0 or newer that poll in bus mode and whose collector Tower configures. Nearly
every router meets the last two; Edge Light 13.7 is on the early-access channel today, and a
router gets it when its customer installs it, not with your App. Tower adds your keys to the router's
configuration when it has your App installed. On other routers `publish` returns as it does
there and the value stays on the router. A router sends at most 64 such values in all, shared
with its other calculated values, and leaves out a key past them.

Your App's name decides its keys, so Tower takes no new App name whose keys would be another
App's: with `tank_alarm` in the catalog, `tank-alarm` is refused.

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
