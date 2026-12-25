# Changelog

What changed in each version of the SDK (`tower-app --version`, the SDK image's tag), newest
first, and which router runtime an App needs for what it uses. Each entry says what was
**Added**, what **Changed**, and what is **Breaking**: something that built, passed `check` or
ran before and does not now. A page that describes something new or changed carries a
*Since* or *Changed in* note at the top of that part.

The top entry, *Next release*, holds what is in the SDK's repository and not yet in a
version. It becomes the next version's entry when that version is cut.

## 0.3.5 - 2026-12-25

Needs no newer router runtime than 0.3.4: the version check, the link, the image's App host
and `screen.toml`'s `[settings]` and `[[limit]]` are on your desk or in Tower, and no router
reads them. One App restarting alone needs edge-runtime 1.2.4 on the router; nothing in your
App changes for it. An App runs where it ran under 0.3.4.

**Added**

- A finding that does not apply can be answered with a code comment: the next review checks it
  against the code and marks the finding *Explained*
  ([How review works](packing.md#how-review-works)). Nothing in the SDK changes.
- [Equipment and named values](named-io.md#reading-and-writing-on-the-router) says how many
  digits a reading has: six for a scaled or float register, all of them for a whole-number one.
  Nothing in the SDK changes.
- [`[settings]`](screen.md#settings) in `screen.toml`: `advanced` lists the settings Tower keeps
  in a closed fold. `tower-app check` and `preview` know it. No router reads it.
- [`[[limit]]`](screen.md#limit) in `screen.toml`: the uses that hold the lowest and highest value
  the equipment takes for a number. Tower shows them under the field and refuses a save or a
  start outside them. The settings API does not.
- From edge-runtime 1.2.4, installing, updating or removing an App starts, restarts or stops
  that App alone: the other Apps keep running. An update keeps the settings the new version
  still declares with the same type and whose values pass its checks, until Tower's settings
  for it arrive; until then it reads no uses, writes nothing and opens no network
  ([When a new version of your App arrives](settings.md#when-a-new-version-of-your-app-arrives)).
  A runtime update or a reboot still restarts every App, and so does removing an App whose
  package was built before this release. Nothing in the SDK changes.

**Changed**

- `tower-app check`, `pack` and `submit` refuse a version Tower cannot package, such as
  `v1.2.0`, `1.2.0-beta.1` or `1.2.0-dev.x`, before anything is built or sent, with the
  sentence Tower would say ([Packing](packing.md#submit)). Before, Tower refused it on arrival.
- The `screen.toml` that `tower-app new` writes links its keys at
  `https://docs.wellremote.net/latest/screen/`. The old address opened no page.
- `tower-app run` works in the SDK image on a Mac with an Apple chip. There the image runs
  under emulation, and in 0.3.4 every App ended with signal 4, because the image's App host
  used an x86 instruction the emulation does not have. The image's App host is built without
  it now; Apps and routers are not affected.
- An App's page in Tower: the stop button stands at the top, an open page of a started App is
  read again every 10 seconds, a write shows its newest value, and an approval says what
  changed since the last approved version and asks once ([`screen.toml`](screen.md)). Nothing in
  the SDK changes.

## 0.3.4 - 2026-12-23

Needs no newer router runtime than 0.3.3: no router reads `screen.toml`, and the rest is in
Tower and the pages. An App runs where it ran under 0.3.3.

**Added**

- [`screen.toml`](screen.md), an optional file beside `app.toml` that says how people meet your
  App in Tower: a start and a stop button, the values at the top, a sentence for each state,
  and the tags to suggest for equipment you know. No router reads it, so it needs no runtime
  version. `tower-app check` reads it, `pack` and `submit` send it, `tower-app new` writes one
  that is all comments, and tank-alarm has one. Tower keeps it and draws it from this release
  on. An App without the file shows its first four uses at the top and no sentence.
- `tower-app preview` prints your App's screens as text: its sentences, the values at the top,
  the settings with your defaults, what Start and Stop ask, and the tags you suggest
  ([Read it before you send it](screen.md#read-it-before-you-send-it)).
- Your customer's software can read whether your App runs on a router, its version and why it
  last ended, through Tower's API with the key that reads its settings
  ([Whether the App runs](settings-api.md#whether-the-app-runs)).
- [Equipment and named values](named-io.md) says how Tower maps your uses, how often a use is
  read and when to use `read_now`, that a value has a quality and no age, how a write goes out,
  that nothing arbitrates two writers, and that a write use may be any writable register or
  coil, start and stop included. [Limits](limits.md) says what a late tick does and what the
  router keeps while offline; [`[[publish]]`](manifest.md#publish) says each value carries the
  router's time; [Ways to ship](shipping.md) says what you and the customer see; and
  [Getting started](getting-started.md#next-steps) lists what a dev build needs.
- A reviewer can send you the full review of a version: every finding, numbered, with its file,
  line and code, the AI conclusion and its reasons, and what was fixed since your earlier
  version. It shows on the version's page on My Apps, downloads as a `.md` file, and each of
  your people gets an email with the counts
  ([How review works](packing.md#how-review-works)). Nothing in the SDK changes.
- The [review checklist](review-checklist.md): the 25 checks Hillcrest reviews an App's source
  against, by area, each with its priority. A finding that breaks one starts with its number,
  as in *Check 13: ...*. Nothing in the SDK changes.
- `done = true` on a [`[[say]]`](screen.md#status-and-say) in `screen.toml`: the state in which
  your App has finished what a start asked for. While it is the current state, Tower shows the
  start button again in place of the stop button. `check` and `preview` read it.

**Changed**

- A router's **Apps** tab leads to the next thing to do for an App with `[[uses]]`: **Set up**
  shows each tag with its value now and one button to approve them, and after that the App's
  page opens on its values and settings. What it uses and its write log are one link away.
- A setting's `source` in the [settings API](settings-api.md) can be `equipment`: the value
  comes from the router's equipment, by the App's `[profile_setting]`.
- A customer's administrator approves an App's `[[uses]]` for their own routers in Tower, and
  picks the tags there. Until now Hillcrest approved them for every customer.
- A setting saved for one router, in Tower or [through the API](settings-api.md), is sent to
  that router at once instead of with a later config package. Two changes saved before the
  first is sent still reach the App as one.
- `tower-app submit --no-source` sends a Python App's `licenses/` beside `app.toml` and
  `app.wasm`, as `pack` does, and Tower takes it
  ([Sending without source](packing.md#sending-without-source)).
- An App that connects out or lists `[[publish]]` installs only on a router with edge-runtime
  1.2.0 or newer, as the pages say; before, Tower took the 1.2 pre-release builds, on which a
  published value reached no dashboard.

- The pages, `tower.h`, the Rust and Python libraries and `tower-app check` name
  **edge-runtime 1.2.0** where they named the pre-release builds before it. No router was given
  those builds through a release, and 1.2.0 is the first runtime with what they added, so it is
  the one an App that connects, publishes, or exports `app_on_config` needs. Nothing an App does
  changes.
- [Settings](settings.md#when-a-change-reaches-your-app) and
  [Equipment and named values](named-io.md) no longer say Tower does not deliver settings and
  mappings yet: it sends both in each router's config package, by itself, to every router
  whose collector Tower configures, with Edge Light 12.6 or newer polling in bus mode. On any
  other router an App still runs on its defaults with every use missing.
- The pages lead with api 2 and 3 and keep api 1 in its marked sections:
  [app.toml](manifest.md#equipment-uses-and-config) gives each api-2 and api-3 table's key or
  name rule and count in one table, [Limits](limits.md) counts every manifest table (api 1's
  `reads` only beside them, marked), and [Samples](samples.md) opens with tank-alarm and keeps
  pump-guard, still api 1, last and marked deprecated.
- [Network](network.md#drive-and-broker) has a worked example of one api 3 App that writes a
  drive's setpoint and talks to a broker, and [Equipment and named values](named-io.md) says
  an App at api 2 and 3 never reads another App's tags.
- Read through as six partner tasks and corrected where a page led to a wrong design: a value
  for the dashboards needs `[[publish]]` and api 3, and `tag_publish` values stay on the
  router; `publish` sends only when called; there are 16 host functions and an api 3 App
  connects out; a Python App has no subscribe, asks, store or `on_config`, and `config_get`
  answers your default until Tower sets a value; how dev builds and versions without source
  reach a customer's routers; and Python and the asks need edge-runtime 1.1.
- A [start](screen.md#start) reaches your App with its settings, in one change, where Tower
  knows your App's switch is off on the router. It took two before: the settings, then the
  switch. An App that reads its settings in `app_on_config` needs no change.
- [Python Apps](python.md): the `tower.tag_get` and `tower.tag_read` rows no longer suggest a
  `[[uses]]` value can be `STALE`. It is `GOOD` or `BAD`, and carries no time.

## 0.3.3 - 2026-12-21

Needs **edge-runtime 1.2.0** on the router for an App whose `app.toml` lists
`[[publish]]` or that calls `publish`. Tower installs such an App only on a router with that
runtime or newer. Every other App runs where 0.3.2 ran.

**Added**

- [`[[publish]]`](manifest.md#publish) in an api-3 `app.toml`: each value your App sends to the
  customer's dashboards, by key, label, unit and how often. `publish("<key>", value)` in C
  ([`tower_publish`](host-api.md#publish)), Rust (`tower_app::publish`) and Python
  (`tower.publish`, in an App that lists `[[publish]]`) sends it, with no `[[network]]` entry,
  under the platform key `app_<App name>.<key>`. A value sooner than the table's `every` is
  dropped and counted. `tower-app check` reads the tables and counts them, and says when a
  module imports `publish`. The values reach the platform from routers with Edge Light 13.7
  and edge-runtime 1.2.0 or newer in bus mode whose collector Tower configures; Tower refuses a new App name whose keys would be
  another App's ([`[[publish]]`](manifest.md#publish)).

**Changed**

- The SDK's [CI workflow](ci.md) uses `actions/checkout@v5` and `actions/upload-artifact@v6`,
  which run on Node.js 24: GitHub warns about actions that still run on Node.js 20. Nothing in
  your workflow file changes.

What Tower does with the network entries of a version you send (no SDK change):

- Each customer's administrator approves an api-3 version's
  [`[[network]]`](manifest.md#network) entries for their routers, with a monthly data limit
  (500 MB unless they set another, or none). Tower installs and updates the version on none
  of their routers before that, and a later version whose entries are all approved needs no
  new approval. A dev build connects with no approval and no limit, as before. A host or pin
  an administrator types into a setting an entry names is held to the manifest's rule for one
  when it is saved.
- Tower shows what an App sent and received each month, per entry, with its refusals, to the
  customer on the router's Apps tab, and a version's sums across routers on your My Apps (no
  router named). The customer's administrator can switch an App's network off on one router,
  and Hillcrest on every router; the App then gets `OFF` for every connection it asks for
  ([What Tower shows](network.md#what-tower-shows)).

## 0.3.2 - 2026-12-20

Needs **edge-runtime 1.2.0** on the router for an App that connects (it imports
`net_connect`, `net_send`, `net_recv` or `net_close`). Tower installs such an App only on a
router with that runtime or newer. An App that does not connect runs where 0.3.1 ran.

**Added**

- `api = 3` and [`[[network]]`](manifest.md#network) in `app.toml`: the places on the internet an
  App may connect to, each by name, protocol, host, port and purpose. `tower-app check` reads
  them with the router's parser and counts them in its summary. Tower takes an api-3 version,
  and its reviewer sees each network entry; a version that adds or changes one always waits for
  a person. Routers open the entries once a customer's administrator approves them (Tower
  asks for that approval now). Routers from
  edge-runtime 1.2.0 read api 3; an older runtime refuses the manifest with "asks for api
  3".
- [The network calls](network.md): `net_connect`, `net_send`, `net_recv`, `net_close` and the
  `app_on_net` export, with their events and reasons, in C (`tower.h`), Rust (`net_connect`,
  `NetEvent`, `NetReason`) and Python (`tower.net_connect`, `on_net`). The router resolves the
  entry's host, refuses the router itself, its local networks, the VPN and Tower, does TLS for a
  `"tls"` entry - the server's certificate checked against the router's CA bundle or the entry's
  `ca` pin - and counts every byte. The calls need edge-runtime 1.2.0. `tower-app check`
  and `build` say when a module uses them and which runtime it needs. A
  [dev build](network.md#dev-builds) connects to any public internet host by protocol, with no
  data limit, and never to a private address.
- [`tower-app run`](testing.md#the-network) runs the network under the router's own checks: on
  for an App that lists `[[network]]`, `--network on|dev|off` to choose, and what each entry
  sent, received, opened and was refused once the run ends. Its connections are real. A `#`
  comment in the grants file is read as the router reads it.
- [level-post](samples.md#level-post), a sample that sends a tank's level to an HTTPS endpoint
  an administrator types in its settings, reading past an interim `1xx` to the final status.
- Delist an App from My Apps (More, Delist...) with a reason for customers, and Relist it with
  the last approved version; while delisted Tower takes no version of it. See
  [Delist an App](packing.md#how-review-works).

**Breaking**

- Rust: `Error` has a new variant, `Closed` (`TOWER_E_CLOSED`, -10). A `match` on `Error` that
  names every variant and has no `_` arm needs one for it.

## 0.3.1 - 2026-12-19

Runs where 0.3.0 ran: no new router runtime, except for the two additions that say
edge-runtime 1.2.0.

**Added**

- [A latch Tower turns off](settings.md#a-latch-tower-turns-off): an App with a router
  `enable` switch that publishes `app.<name>.latched` as 1 has `enable` turned off on that
  router by Tower, so the latch survives a reboot that empties the App's store. Needs
  edge-runtime 1.2.0.
- `app_on_config` ([When a change reaches your App](settings.md#when-a-change-reaches-your-app)):
  an optional export the router calls when Tower changes the App's settings, with `config_get`
  handing over the new values and no restart. An App that does not export it is restarted
  onto its new settings, and a change to its mappings restarts any App. Needs edge-runtime
  1.2.0; an older runtime never calls it. `tower-app check` accepts it as `() -> ()`.
- Emails from Tower about each version you send - received, checks failed, changes asked,
  refused, in the catalog, allowed for your customers, dev build ready - each on unless
  Hillcrest turns it off, and each one you can stop for yourself under **Emails** on My Apps
  ([How review works](packing.md#how-review-works)).
- [Settings from your software](settings-api.md): read an App's settings on one router and
  change its router settings through Tower's API, with a key that has the App settings tick.
- *See the checks* on My Apps in Tower: each version's checks, what each said, and its build
  log ([How review works](packing.md#how-review-works)).
- [Publish from CI](ci.md): a GitHub workflow an App's repository calls to build, check, test
  and run the App on every change and submit it to Tower on a release tag, and the SDK image
  in the Hillcrest organisation's GitHub registry for it to run in.
- This changelog, and *Since* and *Changed in* notes on the pages that describe what changed.
- [Dev builds](ci.md#dev-builds): a version spelled `1.2.0-dev.3` goes to your customers'
  test routers once Tower's checks pass, with no review, and the workflow's `dev-builds: true`
  sends `<version>-dev.<run number>` on every push to the default branch ([Packing](packing.md#submit)).

**Changed**

- "License" is spelled the US way on these pages, in the templates' READMEs and on My Apps,
  where the crates' check is now *Licenses*. A C or Python App's Audit and Licenses
  checks say "Rust Apps only." where they said "A C App pulls in no crates." or "A Python App
  pulls in no packages."

## 0.3.0 - 2026-12-17

Needs **edge-runtime 1.1~beta.8** on the router for an App that asks (`read_now`,
`write_req`) or stores (`store_get`, `store_set`). Tower holds such an App back from a router
with an older runtime. An App that does neither runs where it did before.

**Added**

- Fresh reads and a write's answer: `read_now(use)` and `write_req(use, value)` return an ask
  id, and the App hears the answer in its `app_on_reply` export: the value or the read-back,
  `TOWER_E_FAILED`, or `TOWER_E_NO_ANSWER` after 10 seconds ([Host API](host-api.md)).
- The store: `store_get` and `store_set` keep up to 16 numbers per App across restarts and
  upgrades ([Limits](limits.md)).
- The same four calls and two errors in the Rust crate.
- `tower-app run --writes take|ignore|refuse`, and a stand-in that answers `read_now` from
  your tags file ([Testing with run](testing.md)).

**Changed**

- `tower-app check` refuses an App that imports `read_now` or `write_req` and exports no
  `app_on_reply`, as the router does.
- `tower-app build` links with `--compress-relocations`, and `check` refuses a module with an
  indirect call whose table index is anything but a single zero byte, as the router does.

**Breaking**

- A module built with an older SDK whose indirect calls encode the table index in more than
  one byte no longer passes `check`. Build it again with 0.3.0.

Python Apps cannot ask or store yet ([Python Apps](python.md#the-tower-module)).

## 0.2.0 - 2026-12-12

Needs **edge-runtime 1.1~beta.2** on the router for a Python App. C and Rust Apps run where
they did before.

**Added**

- [Python Apps](python.md): `tower-app new --lang python`, MicroPython 1.26.1 linked into
  each App with the `tower` module, and the `tank-alarm-py` sample.
- The SDK image builds the SDK's MicroPython, so `tower-app build` builds a Python App
  inside it with nothing else installed.

**Changed**

- A Python App builds to the same bytes every time: MicroPython's build date is fixed to its
  release (2026-12-13, under the same version).

## 0.1.0 - 2026-12-04

The first version. It gained the commands below under the same version number until 0.2.0.

**Added**

- `tower-app new`, `build`, `check` and `pack`, with C and Rust starters and the
  `tank-alarm` sample. `check` reads `app.toml` with the router's own parser.
- `tower-app run`: the App under the router's own runtime and App host on your computer, and
  inside the SDK image on macOS and Windows. `tower-app` builds for Windows.
- api 2 manifests: an App names the equipment and values it uses by meaning and declares its
  settings ([app.toml reference](manifest.md)). `check` says api 1 is deprecated. Needs
  edge-runtime 0.1~beta.5 or newer.
- `tower_strtod`, for a setting Tower writes with an exponent.
- `run` reads its tags file as RFC 4180 CSV.
- The SDK is licensed under the Apache License 2.0, and every new project carries its
  `LICENSE` and `NOTICE`.
- `tower-app submit` (2026-12-06), and `submit --no-source` (2026-12-11)
  ([Packing and submitting](packing.md)).

## Router runtime versions

An App runs on any router whose edge-runtime is at least the version its features need.
Tower knows which runtime each router has and holds an App back from one that is too old.

| edge-runtime | Date | What it brings for Apps |
|---|---|---|
| 1.2.4 | 2026-12-25 | Installing, updating or removing an App starts, restarts or stops that App alone, and an update keeps the settings the new version still declares with the same type and whose values pass its checks, until Tower's settings for it arrive ([When a new version of your App arrives](settings.md#when-a-new-version-of-your-app-arrives)). |
| 1.2.0 | 2026-12-21 | api 3: an App connects out over TCP, UDP or TLS to the hosts its `[[network]]` tables list, once Tower turns its network on for the router (the router does TLS 1.2 with its own CA bundle and the entry's `ca` pin, blocks its own LAN, VPN and Tower's host, and counts every byte), and sends the values its `[[publish]]` tables list to the platform. An App's `app.<name>.latched` reaches Tower, which turns its `enable` off; a delivered settings change reaches a running App, in `app_on_config` or by a restart, and waits and is tried again when the router has no memory to hold it. |
| 1.1 | 2026-12-18 | The stable cut of 1.1~beta.8. |
| 1.1~beta.8 | 2026-12-17 | Fresh reads, a write's answer and the store (SDK 0.3.0). |
| 1.1~beta.2 | 2026-12-12 | A 256 KiB engine stack for Python Apps. C and Rust Apps keep 16 KiB. |
| 1.1~beta.1 | 2026-12-12 | WebAssembly exception handling, which a module that uses exceptions needs. |
| 1.0 | 2026-12-10 | The stable cut of 0.1~beta.9. |
| 0.1~beta.5 | 2026-12-05 | api 2 manifests: uses and settings resolved on the router. |
| 0.1~beta.4 | 2026-12-04 | The first runtime that runs Apps. |
