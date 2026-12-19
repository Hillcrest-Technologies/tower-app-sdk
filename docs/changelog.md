# Changelog

What changed in each version of the SDK (`tower-app --version`, the SDK image's tag), newest
first, and which router runtime an App needs for what it uses. Each entry says what was
**Added**, what **Changed**, and what is **Breaking**: something that built, passed `check` or
ran before and does not now. A page that describes something new or changed carries a
*Since* or *Changed in* note at the top of that part.

The top entry, *Next release*, holds what is in the SDK's repository and not yet in a
version. It becomes the next version's entry when that version is cut.

## Next release

**Added**

- Emails from Tower about each version you send - received, checks failed, changes asked,
  refused, in the catalog, allowed for your customers, dev build ready - once Hillcrest turns
  them on ([How review works](packing.md#how-review-works)).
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
| 1.1 | 2026-12-18 | The stable cut of 1.1~beta.8. |
| 1.1~beta.8 | 2026-12-17 | Fresh reads, a write's answer and the store (SDK 0.3.0). |
| 1.1~beta.2 | 2026-12-12 | A 256 KiB engine stack for Python Apps. C and Rust Apps keep 16 KiB. |
| 1.1~beta.1 | 2026-12-12 | WebAssembly exception handling, which a module that uses exceptions needs. |
| 1.0 | 2026-12-10 | The stable cut of 0.1~beta.9. |
| 0.1~beta.5 | 2026-12-05 | api 2 manifests: uses and settings resolved on the router. |
| 0.1~beta.4 | 2026-12-04 | The first runtime that runs Apps. |
