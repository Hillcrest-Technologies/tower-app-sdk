# Publish from CI

If your App lives in a GitHub repository, the SDK's workflow can do on every change what you
would do by hand: build it, check it, run its tests and `tower-app run`, and on a release tag
submit it to Tower. A submitted version goes through the same review as one sent from your
computer ([How review works](packing.md#how-review-works)): CI sends it, and a reviewer at
Hillcrest still decides whether it goes in the catalog.

## The workflow file

Add `.github/workflows/tower-app.yml` to your App's repository:

```yaml
name: Tower App
on:
  pull_request:
  push:
    branches: [main]
    tags: ["v*"]
jobs:
  app:
    uses: Hillcrest-Technologies/tower-app-sdk/.github/workflows/app.yml@main
    permissions: {contents: read, packages: read}
    with:
      sdk-version: "0.3.4"
      tower-url: ${{ vars.TOWER_URL }}
    secrets:
      TOWER_PARTNER_KEY: ${{ secrets.TOWER_PARTNER_KEY }}
```

`@main` follows the SDK as it changes. To change only when you choose to, use a commit SHA of
the SDK repository instead.

## What it does

| When | What runs |
|---|---|
| A pull request, a push to a branch | `tower-app build`, `check`, your tests, `run`, then `pack`. The bundle is kept as the run's `app-bundle` artifact. |
| A tag `v<version>` | All of the above, then `tower-app submit`. |
| A push to the default branch, with `dev-builds: true` | All of the above, then `tower-app submit` of a [dev build](#dev-builds), `<version>-dev.<run number>`. |

Every step runs in the SDK image, `ghcr.io/hillcrest-technologies/tower-app-sdk:<sdk-version>`: the same image Tower builds
your source in when you submit it, so CI and Tower build with the same tools.

The tag must be `v` followed by the version in `app.toml`. A tag `v1.2.0` on an App whose
`app.toml` says `1.1.0` stops before anything is sent. Tower takes each version once: tagging
a version it already has fails with Tower's answer (exit 1 in [submit](packing.md#submit)).

## Options

Pass these under `with:`.

| Input | Default | Meaning |
|---|---|---|
| `sdk-version` | required | The SDK version your App is built with, for example `0.3.4`. |
| `directory` | `.` | Where `app.toml` is, when the App is not at the repository's root. |
| `test` | none | Your own tests, as a shell command run in the App's directory, for example `cargo test`. |
| `run` | `true` | Run the App with `tower-app run`. Set it to `false` to skip the run. |
| `run-args` | none | Arguments for `tower-app run`, for example `--hold 2 --writes ignore`. |
| `tower-url` | none | Tower's address, `https://...`. Needed on a release tag, and on every push to the default branch with `dev-builds` on. |
| `image` | the SDK image | Another image to build in. |
| `dev-builds` | `false` | On a push to the default branch, also send a [dev build](#dev-builds) to Tower. |

`run` uses `run/tags.csv` and `run/grants.conf` from your App's directory, as it does on your
computer ([Testing with run](testing.md)). Commit them, so CI runs the App the way you do.
Without a tags file, `--tags` or `--ticks`, CI runs the App for 30 ticks.

## Settings in your repository

| Setting | Kind | What to put there |
|---|---|---|
| `TOWER_PARTNER_KEY` | secret | A key from **My Apps** in Tower (*Keys for tower-app submit*). |
| `TOWER_URL` | variable | Tower's address, for example `https://tower.example.com`. |

Set them under the repository's **Settings > Secrets and variables > Actions**, or once for
every repository in your organisation. The key is needed on a release tag, and on every push
to the default branch with `dev-builds` on. It reaches
`tower-app submit` as `TOWER_APP_KEY` in that one step, and `submit` gives it to `curl` on its
standard input, never on a command line. GitHub hides it in the log.

A key sends versions of your Apps and nothing else. If a key leaks, revoke it on My Apps and
make a new one.

## Dev builds

!!! info "Since SDK 0.3.1"
    The `dev-builds` input came with SDK 0.3.1
    ([Changelog](changelog.md#031-2026-12-19)). It is the workflow's own, read from
    `app.yml@main`, so it works with any `sdk-version`, 0.3.0 included.

A dev build lets you try a change on your customers' test routers without waiting for a
review. Turn it on with one line under `with:`:

```yaml
    with:
      sdk-version: "0.3.4"
      tower-url: ${{ vars.TOWER_URL }}
      dev-builds: true
```

On every push to the repository's default branch (usually `main`), the workflow then sends `<version>-dev.<run number>`: `1.2.0-dev.41`
for an `app.toml` that says `1.2.0`, on the workflow's 41st run. It writes that version into a
copy of your App's directory, so `app.toml` in your repository is never edited, and sends the
copy. The version in `app.toml` must be digits and dots, such as `1.2.0`.

What Tower does with it:

- It builds and checks the version as it does any other. A failed check stops a dev build too:
  My Apps says *Changes asked*, with the reason.
- Once the checks pass there is no review. My Apps says *Dev build*, and how many test routers
  may install it and how many have.
- Only your customers' routers can install it, and only those whose administrator turned on
  *Early access* and *Partner dev builds* on the router's Settings tab - a person with the
  ability *Test partner Apps on this router*, on at most 5 routers per customer unless
  Hillcrest sets another number. A person at the customer installs it from the router's Apps
  tab; you cannot install it yourself, and Tower never installs or updates a dev build by
  itself.
- What the App logs is on that router's Logs tab in Tower, as *Edge runtime - Apps log*, each
  line marked with your App's name. That page is the customer's: ask them to send you what it
  says. Every page
  shows it as *Dev build, not reviewed*.
- An older dev build of the same App reads *Replaced* on My Apps.

Dev builds are sent one at a time. A newer push can replace one still waiting
to send, and that run then shows as cancelled in your Actions tab. Tower offers
the highest version, so `-dev.42` replaces `-dev.41` whichever arrives first.

A run number is sent once. Re-running the same run is refused by Tower with "1.2.0-dev.41 was
sent before. Use dev.42." Push again, or re-run with a new run.

When the change is ready, release it as usual: a `v1.2.0` tag sends `1.2.0` to review. It is
newer than every `1.2.0-dev.N`, so a router on a dev build is offered the release as an
update when its customer holds the App. One that does not keeps the dev build until it is
given the App.

## Releasing a version

The workflow sends your source: it ships to the catalog, or as dev builds. To send a version
without source, run [`tower-app submit --no-source`](packing.md#sending-without-source)
yourself.

1. Set `version` in `app.toml`, for example `1.2.0`, and merge the change.
2. Tag the commit and push the tag:

    ```sh
    git tag v1.2.0
    git push origin v1.2.0
    ```

3. The workflow's *Submit to Tower* job prints where the version has got to and the page that
   follows it on My Apps, as `tower-app submit` does on your computer.
