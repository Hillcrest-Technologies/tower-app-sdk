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
- `app.toml`;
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
| 0 | Tower took the version. It now shows on My Apps as *Checks running*. |
| 1 | Tower refused the bundle, and says why: a file that does not match `SHA256SUMS`, a version already sent, an App name another partner holds. Fix it and submit again. |
| 2 | Tower could not be asked: no address or key, a key Tower does not know, too many sends in an hour, or no answer. If the connection dropped, Tower may have the version: check My Apps before sending it again. |

The first version you send claims your App's name. Every version number is sent once: to
change a version, send a new one.

!!! info "Since the next SDK release"
    Dev builds are new in the SDK release after 0.3.0 ([Changelog](changelog.md#next-release)).

A version spelled `<digits and dots>-dev.<N>`, such as `1.2.0-dev.3`, is a **dev build**: once
Tower's checks pass it goes to your customers' test routers with no review, never to the
catalog ([Dev builds](ci.md#dev-builds) says who can install it). Each number is taken once:
a resend says "1.2.0-dev.3 was sent before. Use dev.4." `check`, `pack` and `submit` take a
dev version as they take any other; CI can stamp the number for you.

## How review works

A version you send moves through these states on My Apps:

| State | What to do |
|---|---|
| Checks running | Nothing. Tower is building it and running its checks. |
| Waiting for review | Nothing. A Hillcrest reviewer looks at it next. |
| Changes asked | Read the reviewer's note and send a new version with the fix. |
| Refused | This version will not be in the catalog. The note says why. |
| In the catalog | Nothing. Customers can choose it. |
| Allowed for own customers | Nothing. Your own customers may install it. |

!!! info "Since the next SDK release"
    *See the checks* is new in Tower after SDK 0.3.0 ([Changelog](changelog.md#next-release)).

**See the checks** beside each version on My Apps opens what Tower found: every check with
its result and the first line it said, the build's last 40 lines, and *Download whole log*
for all of it. A failed build lists the checks it never reached as *Not run*. The AI review
of your source is the reviewer's and is not shown there.

How a version gets there:

- **You submit source, not a binary.** The bundle's `app.wasm` is there for comparison only.
  Your source stays private to Hillcrest.
- **Tower builds your App itself**, from that source, in the SDK's pinned build image, and the
  package it signs and delivers to routers is the one it built.
- **Hillcrest reviews every App** before customers can choose it, and checks every new version
  again, with what changed since the last approved version shown first. The review looks at
  the writes and settings your App asks for, and at the source. A new version that asks for a
  new or wider write always waits for a reviewer.

!!! info "Since the next SDK release"
    Emails about your versions are new in Tower after SDK 0.3.0
    ([Changelog](changelog.md#next-release)).

**Emails.** Tower can email every person of your company who has an email address when a
version is received, when its checks fail, when changes are asked, when it is refused, when it
is in the catalog, when it is allowed for your own customers, and when a dev build is ready to
test. Hillcrest turns each of these on; until then My Apps is where you see each state.
- **Customers' administrators approve your App's writes** for their own routers, as the
  [sandbox](index.md#the-sandbox) describes.
