# Tower Apps

Tower is Hillcrest's platform for running a fleet of field routers: the boxes at a wellsite or a
pump station that talk to drives, meters and controllers over Modbus and send their readings
to the cloud. A **Tower App** is a small program you write that runs **on those routers**,
next to the equipment. It reads live values, makes decisions, publishes results and, where
the site allows it, writes setpoints back to the equipment.

These pages are for partners who build Apps. You don't need to know anything about Tower or
the routers to start: if you can write a little C, Rust or Python, the
[getting started guide](getting-started.md) takes you from nothing to a running App on your
own computer.

## What an App is

An App is two files:

- **`app.wasm`**, a WebAssembly module built from your C, Rust or Python source. One build runs on
  every router family Tower manages, whatever the processor.
- **`app.toml`**, its manifest: the App's name and version, how often it runs, which values
  it may read, and which writes it may ever ask for. See the [app.toml reference](manifest.md).

The router runs the App on a timer: `app_init` once when it starts, then `app_tick` every
`tick_ms` milliseconds, and optionally `app_on_tag` when a value it subscribed to changes.
Everything the App can do goes through seven host functions: read a value, subscribe to
values, publish a value, write a setpoint, log a line, read the clock and read a setting.
The [host API reference](host-api.md) describes each one.

## Tags: the values an App works with

Everything on the router is a **tag**: a named value with a quality. Equipment readings have
names like `pump1.freq` or `tank1.level`. Your App's own results live under
`app.<your App's name>.`, so an App called `tank-alarm` publishes `app.tank-alarm.high`.

A value is a number (or null), and every value carries a **quality**: good, stale or bad.
A careful App treats anything but a good number as "no reading", not as zero.

## The sandbox

An App runs inside a sandbox the router enforces on every call:

- It can **read** only the [`[[uses]]`](named-io.md) its `app.toml` declares, each mapped by
  the router to one of its own tags (at api 1, the tags it lists under `reads`).
- It can **publish** only under `app.<its name>.`.
- It can **write** only through the write uses it declares (at api 1, the registers it lists
  under `[[writes]]`), only within the limits it declares, and only where the router's
  mapping allows it. A mapping can narrow your limits; it never widens them.
- It opens no file, no socket and no port, and it imports no C library. The seven host
  functions are its only way out.
- Its memory, its time per tick, and the number of values and log lines it produces are
  capped (see [Limits](limits.md)). An App that breaks a limit or crashes is stopped and
  restarted on its own: other Apps and the router carry on.

The sandbox does the real protecting. Hillcrest also reviews every App before it is offered
to customers (see [Packing and submitting](packing.md)).

## How an App reaches a router

1. You build and test the App on your own computer with `tower-app`.
2. You pack your **source**, not a binary, and submit it.
3. Hillcrest reviews it. Tower builds the App from your source itself, packages it for each
   router family and signs the package.
4. A customer's administrator chooses the App for their routers in Tower and approves the
   writes it asks for. Tower delivers it, and the router starts it.

Submitting is open: `tower-app submit` sends a version with a key your partner account makes
on the **My Apps** page in Tower, where each version shows how far it has got (see
[Packing and submitting](packing.md#submit)).

## License

The SDK is licensed under the Apache License 2.0, Copyright 2026 Hillcrest. The SDK files
`tower-app new` copies into your project (`tower.h` and the `tower-app` crate) say so in their
first line. The App you write is yours.

## Where to go next

- [Getting started](getting-started.md): install `tower-app`, make an App, run it.
- [Host API reference](host-api.md): the seven functions, their answers and their limits.
- [app.toml reference](manifest.md): every key the manifest takes today.
- [Testing with run](testing.md): feed your App recorded or made-up values.
- [Python Apps](python.md): the `tower` module, exceptions and memory.
- [Network](network.md): connect to your own systems, from the entries `app.toml` lists.
- [Samples](samples.md): four complete Apps, explained.
