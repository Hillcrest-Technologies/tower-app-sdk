# Ways to ship an App

There are three ways to get an App from your computer onto your customers' routers. They
differ in what you send, whether Hillcrest reviews it, and who may install it.

| | Dev build | Without source | Catalog, with source |
|---|---|---|---|
| **What you send** | A version spelled `1.2.0-dev.3`, by `tower-app submit` or the CI workflow's `dev-builds: true` | `tower-app submit --no-source`: `app.toml` and `app.wasm` only, and a Python App's `licenses/` | `tower-app submit`, or the CI workflow on a `v1.2.0` tag: your source, its lock file, `app.toml` and `app.wasm` |
| **What Tower builds** | Your source, in the SDK's build image. Sent with `--no-source`, nothing: it packages your module as sent | Nothing: it packages your module as sent | Your source, in the SDK's build image. The package routers get is the one Tower built |
| **Checks** | Every check a catalog version gets, or with `--no-source` the two below | Two: `app.toml` reads, and the module imports only the router's host API (read from the bytes, never run) | Build, `app.toml`, lint, test run, library audit and licenses; the reviewer also reads an AI review of your source |
| **Review** | None | A Hillcrest reviewer allows it for your customers, or refuses it | A Hillcrest reviewer adds it to the catalog, asks for changes or refuses it |
| **Who can install it** | Test routers of the customers Hillcrest lists for your partner account: routers whose administrator turned on *Early access* and *Partner dev builds* (5 routers per customer unless Hillcrest sets another number). For an App in the catalog, only customers given that App | Only the customers Hillcrest lists for your partner account | Any customer given the App in Tower |
| **What customers see** | *Dev build, not reviewed* | *Not reviewed by Hillcrest*, before they install and on every page that shows it | The App, with no label |
| **Network** | Any public internet host by its protocol, and no data limit; never a private address (`10/8`, `172.16/12`, `192.168/16`, `100.64/10`, `fc00::/7`) - see [Network](network.md#dev-builds) | The `[[network]]` entries the reviewer allowed and the customer's administrator approved, within the monthly data limit | The `[[network]]` entries the reviewer allowed and the customer's administrator approved, within the monthly data limit |
| **Writes** | As your `app.toml` asks, once the customer's administrator approves them, with no once-a-minute limit | Each at most once a minute unless Hillcrest sets a shorter limit for the App, within the limits the customer's administrator sets | As your `app.toml` asks, within the limits the customer's administrator sets |
| **Updates** | Never automatic: a person installs each one | Never automatic: a person presses *Update* | Routers that run it take a new version on their own, unless a router is held back |
| **On My Apps** | *Dev build*, then *Replaced* by a newer one | *Waiting for review*, then *Allowed for own customers* or *Refused* | *Checks running*, *Waiting for review*, then *In the catalog*, *Changes asked* or *Refused* |

One App is one kind: once a version of it is in the catalog, Tower refuses a version of it sent
without source, and once a version of it is allowed for your own customers, Hillcrest cannot add
one of its versions to the catalog. A dev build sent with its source can sit beside either kind; one sent without source is
refused for an App in the catalog, as any version without source is.

## What you and the customer see

Tower shows you your versions on My Apps: their checks, review and state. It shows you
nothing of a customer's routers. The customer sees, on each router in Tower, whether your
App runs and why it stopped, its settings, its last writes with what each one did, and its log
lines; their own software can read whether it runs and its settings through Tower's API
([Settings from your software](settings-api.md)). Ask the customer for what you need from
there.

## Dev build

For trying a change on your customers' test routers without waiting for a review.
[Dev builds](ci.md#dev-builds) says how to turn them on in CI, and
[Packing and submitting](packing.md#submit) how the version is spelled.

## Without source

For a partner that keeps its source to itself, for Apps that only its own customers run.
[Sending without source](packing.md#sending-without-source) says what is sent, what Tower
checks and what limits apply.

## Catalog, with source

For an App any customer can choose. Tower builds it from your source and Hillcrest reviews
every version. [Packing and submitting](packing.md) says how to send one, and
[How review works](packing.md#how-review-works) what happens next.
