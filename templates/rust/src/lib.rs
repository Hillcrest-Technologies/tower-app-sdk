//! {{name}}: a Tower App. It publishes how long it has run, and logs a line
//! every log_every ([[config]] in app.toml, a duration) - the smallest App that
//! takes a setting and publishes a value. Replace it with yours.
//!
//!   publishes  app.{{name}}.uptime_s   seconds since app_init
//!
//! The tower_app crate is the whole host API: an App has no std, opens no
//! file or socket, and imports nothing but module `tower`.
#![no_std]

use core::cell::Cell;
use tower_app::{config_duration_ms, log, now_ms, tag_publish, Level, Quality};

// An App is one thread, called one entry point at a time.
struct State {
    started: Cell<i64>,
    every_ms: Cell<i64>,
    last_log: Cell<i64>,
}
unsafe impl Sync for State {}
static S: State = State { started: Cell::new(0), every_ms: Cell::new(60_000), last_log: Cell::new(0) };

#[no_mangle]
pub extern "C" fn app_init() {
    // Missing: the default. There but not a duration from 1 s to a day:
    // said in the log, never quietly replaced by the default.
    match config_duration_ms("log_every") {
        Ok(None) => {}
        Ok(Some(ms)) if (1_000..=86_400_000).contains(&ms) => S.every_ms.set(ms as i64),
        _ => log(Level::Error, "log_every is not a duration from 1 s to a day; logging every 60 s"),
    }
    let now = now_ms();
    S.started.set(now);
    S.last_log.set(now);
    log(Level::Info, "started");
}

#[no_mangle]
pub extern "C" fn app_tick() {
    let now = now_ms();
    let _ = tag_publish("app.{{name}}.uptime_s", (now - S.started.get()) as f64 / 1000.0, Quality::Good);
    if now - S.last_log.get() >= S.every_ms.get() {
        S.last_log.set(now);
        log(Level::Info, "still running");
    }
}
