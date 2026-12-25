# Packing and submitting

## pack

```sh
tower-app pack
```

`pack` builds your App, checks it the way a router will, then writes
`dist/<name>-<version>.tar.gz`. That bundle is what you submit. It holds:

- your source: every file in the project except `build/`, `dist/`, `target/` and `.git/`;
- your lock file (`Cargo.lock` for a Rust App), so Tower's build resolves the same
  dependencies yours did;
- `app.toml`, and [`screen.toml`](screen.md) when your App has one;
- `app.wasm`, the module `pack` just built;
- `SHA256SUMS`, a digest of every other file in the bundle.

`pack` is deterministic: the same project always packs to the same bytes, so two submissions
can be compared by their hash. Files keep their executable bit.

A few things are refused or left out:

- Every other `*.wasm` and `*.tar.gz` in the project is left out as a build output, wherever
  it sits. If your source needs such a file as an input, it can't be packed as it is.
- A symbolic link is refused: copy the file it points at instead.
- A file or directory name that isn't UTF-8 is refused.

## submit

```sh
export TOWER_APP_KEY=tak_...
tower-app submit --tower https://tower.example.com
```

`submit` packs your App exactly as `pack` does, then sends the bundle to Tower. It needs two
things, and asks for both before it packs anything:

- **Tower's address**, as `--tower URL` or `TOWER_APP_URL`. It must be `https://`.
- **A key**, in `TOWER_APP_KEY`. Your partner account's people make keys on the **My Apps**
  page in Tower, under *Keys for tower-app submit*. Tower shows a key once, when it is made;
  revoke one you no longer use there too. A key sends versions of your Apps and nothing else.

The key never appears on a command line: `submit` hands it to `curl` on its standard input.

You can also upload the bundle from `pack` yourself, with **Send a version** on My Apps. Both
doors check the same things.

What `submit` says, and its exit code:

| Exit | Meaning |
|---|---|
| 0 | Tower took the version. It now shows on My Apps as *Checks running*, or *Waiting for review* for one sent without source. |
| 1 | Tower refused the bundle, and says why: a file that does not match `SHA256SUMS`, a version already sent, an App name another partner holds. Fix it and submit again. |
| 2 | Tower could not be asked: no address or key, a key Tower does not know, too many sends in an hour, or no answer. If the connection dropped, Tower may have the version: check My Apps before sending it again. |

The first version you send claims your App's name. Every version number is sent once: to
change a version, send a new one.

!!! info "Since SDK 0.3.1"
    Dev builds came with SDK 0.3.1 ([Changelog](changelog.md#031-2026-12-19)).

A version spelled `<digits and dots>-dev.<N>`, such as `1.2.0-dev.3`, is a **dev build**: once
Tower's checks pass it goes to your customers' test routers with no review, never to the
catalog ([Dev builds](ci.md#dev-builds) says who can install it). Each number is taken once:
a resend says "1.2.0-dev.3 was sent before. Use dev.4." `check`, `pack` and `submit` take a
dev version as they take any other; CI can stamp the number for you.

!!! info "Changed in SDK 0.3.5"
    Before 0.3.5, Tower refused such a version only when it arrived
    ([Changelog](changelog.md#035-2026-12-25)).

`check`, `pack` and `submit` refuse a version Tower cannot package, before anything is built
or sent, with the sentence Tower would say: digits and dots, such as `1.2.0`, with at most one
`~alpha`, `~beta`, `~pre` or `~rc` suffix, such as `1.2.0~beta.1`, or `-dev.N` for a dev
build. `v1.2.0`, `1.2.0-beta.1` and `1.2.0-dev.x` are refused. `build` and `run` still take any
version, so an App with one runs on your desk.

## Sending without source

```sh
tower-app submit --no-source --tower https://tower.example.com
```

`--no-source` is for an App only your own customers run, when you keep its source to yourself.
[Ways to ship an App](shipping.md) compares it with the other two ways.

- **What it sends.** `submit --no-source` builds your App, then sends `app.toml` and `app.wasm`,
  and [`screen.toml`](screen.md) when there is one, with their `SHA256SUMS`: no source and no
  lock file. A Python App's `licenses/` goes too (the
  files directly in it), since its module holds MicroPython, wasi-libc and musl. Tower refuses a
  bundle sent this way that holds anything else. It needs `curl`: **Send a version** on My Apps does not take
  such a bundle.
- **What Tower checks.** That `app.toml` reads as the router reads it, and that `app.wasm` is a
  module a router loads that imports only the router's host API. Tower reads both from the
  bytes and never runs them. It builds nothing, runs no tests and no library audit, and makes no
  AI review. A module that fails these checks is refused at once, and `submit` says why.
- **Review.** The version waits for review at once. A Hillcrest reviewer allows it for your
  customers or refuses it; there is no *Changes asked*. Allowed, Tower signs your module as
  sent and packages it for every router family. My Apps then says *Allowed for own customers*.
- **Who can install it.** Only the customers Hillcrest lists for your partner account: ask
  Hillcrest to add one. Routers of a customer taken off the list keep the version they run and
  get no newer one. It is
  never in the catalog, and a customer's administrator sees *Not reviewed by Hillcrest* before
  installing it and wherever it shows.
- **Writes** are held to at most once a minute each unless Hillcrest sets a shorter limit
  for the App (down to once a second), inside the range the customer's administrator sets.
  Dev builds have no such limit.
- **Updates.** Every new version waits for a reviewer again. Tower never installs it by
  itself: a person at the customer presses **Update** on the router's Apps tab, which you
  cannot do for them.
- **One kind per App.** Tower refuses a version sent without source for an App that has a
  version in the catalog, and Hillcrest cannot add to the catalog a version of an App allowed
  for your own customers. To ship an App the other way, give it a new name.

A dev build can be sent without source too: `1.2.0-dev.3` with `--no-source` gets the same two
checks and no review, and goes to test routers as any [dev build](ci.md#dev-builds) does. That
holds only while the App is not in the catalog: once one of its versions is, a dev build without
source is refused, as any version without source is.

## How review works

A version you send moves through these states on My Apps:

| State | What to do |
|---|---|
| Checks running | Nothing. Tower is building it and running its checks. |
| Waiting for review | Nothing. A Hillcrest reviewer looks at it next. |
| Changes asked | Read the reviewer's note and send a new version with the fix. |
| Refused | This version will not be in the catalog. The note says why. |
| In the catalog | Nothing. Customers can choose it. |
| Allowed for own customers | Nothing. Your own customers may install it ([Sending without source](#sending-without-source)). |

!!! info "Since SDK 0.3.1"
    *See the checks* came with SDK 0.3.1 ([Changelog](changelog.md#031-2026-12-19)).

**See the checks** beside each version on My Apps opens what Tower found: every check with
its result and the first line it said, the build's last 40 lines, and *Download whole log*
for all of it. A failed build lists the checks it never reached as *Not run*. The AI review
of your source is the reviewer's, and is not shown there until the reviewer sends it to you.

!!! info "Since SDK 0.3.4"
    The full review came with SDK 0.3.4 ([Changelog](changelog.md#034-2026-12-23)).

When you have questions about a review, the reviewer can **send you the full review**. It
appears above the checks on that same page, and *See the full review* beside the version on
My Apps opens it:

- **Findings**, numbered, High, Medium and Low, each with its file, line and the lines of
  your source it is about. A finding that breaks a check of the
  [review checklist](review-checklist.md) starts with it, as in *Check 13: ...*. Point at a
  finding by its number when you reply.
- **AI review**: the conclusion, *Fix these first* or *Nothing blocking*, and its reasons.
- What was fixed since your earlier version, and what your code explains (below).

**If a finding does not apply**, describe in a code comment at that line how your code already
handles it, and send the next version. The next review checks the comment against the code: when
the code bears it out, the finding reads *Explained*, with your comment and the code that shows
it. A comment the code does not bear out leaves the finding open. Write about the code, not to
the reviewer: text that addresses the reviewer is itself a finding. The decision stays the
reviewer's.

It was written by AI from your source, as advice to the reviewer; the decision is the
reviewer's, and the note on My Apps says what it is. *Download (.md)* gives the same review as
a file. Everyone at your partner account gets one email when it is sent, with the counts and
no code; each person can stop it on *Your profile*. A version sent without source or a dev
build has no AI review, so there is nothing to send.

How a version gets there:

- **For the catalog you submit source, not a binary** (for the other ways, see
  [Ways to ship an App](shipping.md)). The bundle's `app.wasm` is there for comparison only.
  Your source stays private to Hillcrest.
- **Tower builds your App itself**, from that source, in the SDK's pinned build image, and the
  package it signs and delivers to routers is the one it built.
- **Hillcrest reviews every App** before customers can choose it, and checks every new version
  again, with what changed since the last approved version shown first. The review looks at
  the writes, settings and network entries your App asks for, and at the source against the
  [review checklist](review-checklist.md). A new
  version that asks for a new or wider write, or adds or changes a network entry, always
  waits for a reviewer.

!!! info "Since SDK 0.3.1"
    Emails about your versions came with SDK 0.3.1
    ([Changelog](changelog.md#031-2026-12-19)).

**Emails.** Tower can email every person of your company who has an email address when a
version is received, when its checks fail, when changes are asked, when it is refused, when it
is in the catalog, when it is allowed for your own customers, when a dev build is ready to
test, and when a reviewer sends you its full review. Each is on unless Hillcrest turns it off. To stop one for yourself alone, switch it off
under **Emails** on **Your profile** (the account menu, top right), or press **Stop these
emails** at the foot of the email; everyone else in your company still gets it. My Apps shows
each state either way.
- **Delist an App** to take it out of the catalog: **More**, **Delist...** on its card on My Apps,
  with a reason for customers if you have one. No router is offered it to install or update
  from then on, and Tower takes no version of it; routers that run it keep it, their Apps tab
  says it is delisted, and each customer's administrators get one email. **Relist** brings
  back the last version Hillcrest approved, with no new review.
- **Customers' administrators approve your App's writes** for their own routers, as the
  [sandbox](index.md#the-sandbox) describes.
