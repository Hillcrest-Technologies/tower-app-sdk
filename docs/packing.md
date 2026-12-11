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

How a version gets there:

- **You submit source, not a binary.** The bundle's `app.wasm` is there for comparison only.
  Your source stays private to Hillcrest.
- **Tower builds your App itself**, from that source, in the SDK's pinned build image, and the
  package it signs and delivers to routers is the one it built.
- **Hillcrest reviews every App** before customers can choose it, and every new version
  again, with what changed since the last approved version shown first. The review looks at
  the writes and settings your App asks for, and at the source.
- **Customers' administrators approve your App's writes** for their own routers, as the
  [sandbox](index.md#the-sandbox) describes.
