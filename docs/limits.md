# Limits

A router runs several Apps beside everything else it does, on hardware that is often small.
These limits keep one App from hurting the others. The router enforces each of them; this page
says what happens when your App reaches one.

| What | Limit | When it is reached |
|---|---|---|
| Memory | `memory_pages` times 64 KiB, at most 64 pages (4 MiB) | `memory.grow` returns -1; an access past it traps and ends the App |
| Memory at the start | the module's initial memory may not exceed `memory_pages` | the module is refused at load |
| Stack | 8 KiB in the SDK's C and Rust builds, 64 KiB in a Python App; and the router's own engine stack - 16 KiB, or 256 KiB for a Python App, which is about 60 function calls nested inside `tick()` | deeper recursion traps and ends the App ([Python Apps](python.md#how-deep-calls-may-nest)) |
| Time per call | a call to `app_init`, `app_tick`, `app_on_tag` or `app_on_reply` must finish well within its tick; the router allows about `tick_ms` + 2 seconds | the App is ended and started again |
| Publishes | 256 per tick | `tag_publish` returns `TOWER_E_FULL` |
| Distinct names published | 256 | the 257th name returns `TOWER_E_FULL` |
| Log lines | 20 per tick, each up to 256 bytes | a longer line is cut; further lines that tick are dropped, and the log says so |
| Writes | 16 per tick | `write` returns `TOWER_E_FULL` |
| Subscriptions | 32 | `tag_subscribe` returns `TOWER_E_FULL` |
| Asks waiting for an answer (`read_now`, `write_req`) | 16 | the call returns `TOWER_E_FULL` |
| Fresh reads | 2 in flight, 8 asked per tick, and one use read at most every 500 ms with one read in flight | `read_now` returns `TOWER_E_FULL`, or `TOWER_E_TOO_SOON` for the same use |
| An ask's answer | 10 seconds | `app_on_reply` hears `TOWER_E_NO_ANSWER` |
| Stored values | 16 keys of up to 31 characters (letters, digits, `.`, `_`, `-`); 4 `store_set` per tick; a key's value changed at most once a minute (the same value again is free) | `TOWER_E_FULL`; `TOWER_E_TOO_SOON` for a change within a minute of that key's last; `TOWER_E_BAD_ARG` for a key it refuses |
| Manifest tables | `[[equipment]]` 8, `[[uses]]` 32, `[[config]]` 32, `[[network]]` 16, `[[publish]]` 32 ([app.toml](manifest.md#equipment-uses-and-config)); api 1 (deprecated): `reads` 16 patterns, `[config]` 32 keys, `[[writes]]` 16 | the manifest is refused |
| Values sent to the platform (`[[publish]]`) | 32 keys; each at most as often as its `every`, or on a change at most once a second | `publish` returns `TOWER_E_TOO_SOON` and the value is dropped and counted |
| Values waiting while the router is offline | its readings and published values together: up to 64 MB on the router's storage where it has room; otherwise 4096 values or 1 MB in memory, of which up to 512 kB also survives a restart | the oldest are dropped first |
| Tag name | 200 characters | `TOWER_E_BAD_ARG` |
| Module size | 4 MiB | the module is refused at load (`tower-app build` refuses it first) |
| Manifest | 16384 bytes | the manifest is refused |

!!! info "Changed in SDK 0.3.0"
    The rows for asks, fresh reads, an ask's answer and stored values came with `tower-app`
    0.3.0 and edge-runtime 1.1 ([Changelog](changelog.md#030-2026-12-17)).

## When a tick runs late

`app_tick` is called every `tick_ms` on the router's own clock. A tick that takes longer than
`tick_ms` is followed by the next one at once: the ticks it missed are skipped, never run
later to catch up. The App's values and replies are still delivered in between. A call that
runs past about `tick_ms` + 2 seconds ends the App (below).

## When an App is ended

An App that traps (an `unreachable`, a memory access outside its memory, a stack overflow) or
runs past its time is **ended**, and only that App: the router and every other App carry on.
The router starts it again after a delay that grows with each end, from one second to a
minute. An App ended **five times in ten minutes is parked**: it stays stopped until the
router's App host restarts or the App is restarted from Tower, and Tower shows why.

An App that the router **refuses** at load (a manifest that doesn't pass, a module that
imports something other than the host API, or has a start function, or starts with too much
memory, or imports `read_now` or `write_req` and exports no `app_on_reply`) is never started again until it is replaced. `tower-app check` and `tower-app build`
catch all of these before you submit.

!!! tip
    The sandbox ends a misbehaving App. It never ends a well-behaved one for asking: a
    refused call returns a negative number and the App carries on. Check what your calls
    return.
