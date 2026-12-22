// SPDX-License-Identifier: Apache-2.0
//! tower-app: writing a Tower App in Rust, host API version 1.
//!
//! The Rust face of `tower.h` (agent-c/apps-sdk/tower.h): the same fifteen
//! host functions, imported from module `tower`, with the same numbers -
//! qualities, refusals and log levels. `tests::numbers_are_tower_h_s` reads
//! tower.h itself and fails when the two disagree, so the header stays the
//! one source and this file the copy that is checked against it.
//!
//! WHY no_std AND NO ALLOCATOR. An App is a wasm32-unknown-unknown module
//! that imports nothing but `tower` (the host refuses a WASI import, and
//! `tower-app build` refuses it before the host does) and starts with two
//! 64 KiB pages, 8 KiB of them stack. std would pull in WASI or panic
//! machinery the host does not serve; an allocator would need memory the
//! App's app.toml has not asked for. Everything here works on borrowed
//! buffers.
//!
//! NAMES AT api 2. An App whose app.toml says api 2 passes a `[[uses]]`
//! name where api 1 passed a tag: `tag_get("level")`, `tag_subscribe`
//! likewise, and the router finds the equipment's tag from what Tower
//! mapped when the App was approved. A use with no mapping reads as missing
//! (Error::None), and `app_on_tag`'s name is the use's. Writes go through
//! `write_use(name, value)`; `write(role, register, value)` is api 1's form,
//! deprecated. Publishing (under app.<name>.) is the same at both apis, and
//! a setting is Tower's value for this router or fleet, else the
//! [[config]] default.
//!
//! An App exports `app_init` and `app_tick` (and optionally `app_on_tag`,
//! and from edge-runtime 1.2.0 `app_on_config()`, called when Tower
//! changed its settings and `config_get` hands over the new values, and
//! at api 3 `app_on_net(handle: i32, event: i32, why: i32)` for its
//! connections - [`NetEvent::from_raw`] and [`NetReason::from_raw`] read
//! the two numbers)
//! itself, with `#[no_mangle] pub extern "C" fn` - the starter
//! `tower-app new --lang rust` writes shows the shape.
//!
//! BOUNDARY. These wrappers make the calls safe for the App: a buffer is
//! always the App's own, a length always its buffer's. They do not make a
//! call succeed - the host still holds every call to app.toml and to the
//! router's grant, and answers a refusal as an [`Error`].
#![cfg_attr(not(test), no_std)]

use core::cell::UnsafeCell;

/// The host API version this crate speaks: app.toml's `api`.
pub const API_VERSION: i32 = 1;

/// The longest tag name the runtime carries (runtime.h RT_TAG_NAME_MAX).
pub const TAG_NAME_MAX: usize = 200;

/// At most this many subscriptions per App (tower.h tag_subscribe).
pub const MAX_SUBSCRIPTIONS: usize = 32;

/// Quality of a value (tower.h TOWER_GOOD, TOWER_STALE, TOWER_BAD).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Quality {
    Good = 0,
    Stale = 1,
    Bad = 2,
}

impl Quality {
    /// A quality the host handed over; anything unknown reads as bad.
    pub fn from_raw(q: i32) -> Quality {
        match q {
            0 => Quality::Good,
            1 => Quality::Stale,
            _ => Quality::Bad,
        }
    }
}

/// A refusal (tower.h TOWER_E_*, the same numbers as apps.h APP_E_*).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// -1: no value yet, a use mapped to nothing, no such config key.
    None,
    /// -2: outside reads, or outside app.<name>.
    Refused,
    /// -3: the tag holds a string.
    NotNumber,
    /// -4: a host limit was reached.
    Full,
    /// -5: not a tag name, or a bad buffer.
    BadArg,
    /// -6: a write outside its allowed range.
    Range,
    /// -7: a write inside its min_interval_ms, a read_now too soon, a
    /// store_set within a minute of that key's last change, or a publish
    /// inside its key's every.
    TooSoon,
    /// -8 (app_on_reply only): the Modbus module answered that the read or
    /// the write failed.
    Failed,
    /// -9 (app_on_reply only): no answer within 10 s.
    NoAnswer,
    /// -10 (api 3): the connection has ended.
    Closed,
    /// A negative number this crate does not know: a newer host's.
    Other(i32),
}

impl Error {
    pub fn from_raw(r: i32) -> Error {
        match r {
            -1 => Error::None,
            -2 => Error::Refused,
            -3 => Error::NotNumber,
            -4 => Error::Full,
            -5 => Error::BadArg,
            -6 => Error::Range,
            -7 => Error::TooSoon,
            -8 => Error::Failed,
            -9 => Error::NoAnswer,
            -10 => Error::Closed,
            n => Error::Other(n),
        }
    }

    /// The number tower.h gives this refusal.
    pub fn raw(self) -> i32 {
        match self {
            Error::None => -1,
            Error::Refused => -2,
            Error::NotNumber => -3,
            Error::Full => -4,
            Error::BadArg => -5,
            Error::Range => -6,
            Error::TooSoon => -7,
            Error::Failed => -8,
            Error::NoAnswer => -9,
            Error::Closed => -10,
            Error::Other(n) => n,
        }
    }
}

/// Log levels (tower.h TOWER_DEBUG .. TOWER_ERROR).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Level {
    Debug = 0,
    Info = 1,
    Warn = 2,
    Error = 3,
}

/// The raw imports, exactly as tower.h declares them. Use the safe
/// functions below; these are here for an App that needs a shape they do
/// not offer.
///
/// Off wasm32 there is no host to import from - and `write` would be the C
/// library's - so these are stand-ins that panic: the crate's own tests
/// run on the build machine, an App never does.
#[cfg(target_arch = "wasm32")]
pub mod sys {
    #[link(wasm_import_module = "tower")]
    extern "C" {
        pub fn tag_get(name: *const u8, len: i32, out: *mut f64) -> i32;
        pub fn tag_subscribe(pattern: *const u8, len: i32, namebuf: *mut u8, cap: i32) -> i32;
        pub fn tag_publish(name: *const u8, len: i32, v: f64, quality: i32) -> i32;
        #[link_name = "log"]
        pub fn tower_log(level: i32, text: *const u8, len: i32);
        pub fn now_ms() -> i64;
        pub fn config_get(key: *const u8, len: i32, buf: *mut u8, cap: i32) -> i32;
        #[link_name = "write"]
        pub fn tower_write(role: *const u8, rlen: i32, reg: *const u8, reglen: i32, value: f64) -> i32;
        // The asks and the store (tower.h; edge-runtime 1.1 on).
        pub fn read_now(use_: *const u8, len: i32) -> i32;
        pub fn write_req(use_: *const u8, len: i32, value: f64) -> i32;
        pub fn store_get(key: *const u8, len: i32, out: *mut f64) -> i32;
        pub fn store_set(key: *const u8, len: i32, value: f64) -> i32;
        // The network (tower.h; api 3, edge-runtime 1.2.0 on).
        pub fn net_connect(name: *const u8, nlen: i32, host: *const u8, hlen: i32, port: i32) -> i32;
        pub fn net_send(handle: i32, buf: *const u8, len: i32) -> i32;
        pub fn net_recv(handle: i32, buf: *mut u8, cap: i32) -> i32;
        pub fn net_close(handle: i32) -> i32;
        pub fn publish(key: *const u8, len: i32, v: f64) -> i32;
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::missing_safety_doc)]
pub mod sys {
    const ONLY: &str = "the tower host API exists only inside a Tower App (wasm32)";
    pub unsafe fn tag_get(_: *const u8, _: i32, _: *mut f64) -> i32 { panic!("{}", ONLY) }
    pub unsafe fn tag_subscribe(_: *const u8, _: i32, _: *mut u8, _: i32) -> i32 { panic!("{}", ONLY) }
    pub unsafe fn tag_publish(_: *const u8, _: i32, _: f64, _: i32) -> i32 { panic!("{}", ONLY) }
    pub unsafe fn tower_log(_: i32, _: *const u8, _: i32) { panic!("{}", ONLY) }
    pub unsafe fn now_ms() -> i64 { panic!("{}", ONLY) }
    #[cfg(not(test))]
    pub unsafe fn config_get(_: *const u8, _: i32, _: *mut u8, _: i32) -> i32 { panic!("{}", ONLY) }
    /// The crate's own tests: [config] from a table, answered as the host
    /// answers (mod_apps.c h_config_get: the length, more than cap when cut,
    /// TOWER_E_NONE when there is no such key).
    #[cfg(test)]
    pub unsafe fn config_get(key: *const u8, len: i32, buf: *mut u8, cap: i32) -> i32 {
        let key = core::str::from_utf8(core::slice::from_raw_parts(key, len as usize)).unwrap();
        match super::tests::CONFIG.with(|c| c.borrow().iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())) {
            None => -1,
            Some(v) => {
                let n = v.len().min(cap as usize);
                core::ptr::copy_nonoverlapping(v.as_ptr(), buf, n);
                v.len() as i32
            }
        }
    }
    pub unsafe fn tower_write(_: *const u8, _: i32, _: *const u8, _: i32, _: f64) -> i32 { panic!("{}", ONLY) }
    pub unsafe fn read_now(_: *const u8, _: i32) -> i32 { panic!("{}", ONLY) }
    pub unsafe fn write_req(_: *const u8, _: i32, _: f64) -> i32 { panic!("{}", ONLY) }
    pub unsafe fn store_get(_: *const u8, _: i32, _: *mut f64) -> i32 { panic!("{}", ONLY) }
    pub unsafe fn store_set(_: *const u8, _: i32, _: f64) -> i32 { panic!("{}", ONLY) }
    pub unsafe fn net_connect(_: *const u8, _: i32, _: *const u8, _: i32, _: i32) -> i32 { panic!("{}", ONLY) }
    pub unsafe fn net_send(_: i32, _: *const u8, _: i32) -> i32 { panic!("{}", ONLY) }
    pub unsafe fn net_recv(_: i32, _: *mut u8, _: i32) -> i32 { panic!("{}", ONLY) }
    pub unsafe fn net_close(_: i32) -> i32 { panic!("{}", ONLY) }
    pub unsafe fn publish(_: *const u8, _: i32, _: f64) -> i32 { panic!("{}", ONLY) }
}

fn len_of(s: &str) -> i32 {
    // A name longer than i32 cannot be a tag name; the host answers BadArg.
    if s.len() > i32::MAX as usize {
        i32::MAX
    } else {
        s.len() as i32
    }
}

/// The last value of a tag and its quality (NaN for a null).
pub fn tag_get(name: &str) -> Result<(f64, Quality), Error> {
    let mut v = 0.0f64;
    let r = unsafe { sys::tag_get(name.as_ptr(), len_of(name), &mut v) };
    if r < 0 {
        Err(Error::from_raw(r))
    } else {
        Ok((v, Quality::from_raw(r)))
    }
}

/// Publish a value under app.<name>. A NaN or an infinity goes out as null
/// with quality bad.
pub fn tag_publish(name: &str, v: f64, quality: Quality) -> Result<(), Error> {
    let r = unsafe { sys::tag_publish(name.as_ptr(), len_of(name), v, quality as i32) };
    if r < 0 {
        Err(Error::from_raw(r))
    } else {
        Ok(())
    }
}

/// One log line at a level.
pub fn log(level: Level, text: &str) {
    unsafe { sys::tower_log(level as i32, text.as_ptr(), len_of(text)) }
}

/// Milliseconds on a clock that never steps (not the wall clock).
pub fn now_ms() -> i64 {
    unsafe { sys::now_ms() }
}

/// api 1 (deprecated; use [`write_use`] at api 2 and 3): write `value` to
/// `register` of the equipment the router bound `role` to. Ok means the
/// write was SENT; the Modbus module's answer is logged on
/// rt.apps.<name>.write (tower.h `write`).
pub fn write(role: &str, register: &str, value: f64) -> Result<(), Error> {
    let r = unsafe {
        sys::tower_write(role.as_ptr(), len_of(role), register.as_ptr(), len_of(register), value)
    };
    if r < 0 {
        Err(Error::from_raw(r))
    } else {
        Ok(())
    }
}

/// api 2: write `value` through the `[[uses]]` name `name`, one with
/// access = "write" (tower.h `tower_write_use`: the same import, the
/// register empty). Ok means SENT. Err is Error::Range (outside the use's
/// range or this router's), Error::TooSoon (inside min_interval_ms),
/// Error::Refused (a read use, an undeclared name, or a use this router
/// maps to nothing) or Error::BadArg (api 1's form at api 2 and 3).
pub fn write_use(name: &str, value: f64) -> Result<(), Error> {
    let r = unsafe { sys::tower_write(name.as_ptr(), len_of(name), core::ptr::null(), 0, value) };
    if r < 0 {
        Err(Error::from_raw(r))
    } else {
        Ok(())
    }
}

/// An ask's number: what [`read_now`] and [`write_req`] return, and what
/// the App's `app_on_reply(ask, status, v)` is handed back with the answer.
pub type Ask = i32;

/// A fresh read of the `[[uses]]` name `name`, made by the Modbus module
/// between its polls (tower.h `read_now`; edge-runtime 1.1 on). The
/// App must export `app_on_reply(ask: i32, status: i32, v: f64)`, which the
/// host calls once with the answer: status 0 and the value read,
/// [`Error::Failed`] or [`Error::NoAnswer`] as raw numbers.
pub fn read_now(name: &str) -> Result<Ask, Error> {
    let r = unsafe { sys::read_now(name.as_ptr(), len_of(name)) };
    if r < 0 {
        Err(Error::from_raw(r))
    } else {
        Ok(r)
    }
}

/// [`write_use`] with the Modbus module's answer: the same gates and log,
/// and the module's read-back of the register in `app_on_reply` (tower.h
/// `write_req`).
pub fn write_req(name: &str, value: f64) -> Result<Ask, Error> {
    let r = unsafe { sys::write_req(name.as_ptr(), len_of(name), value) };
    if r < 0 {
        Err(Error::from_raw(r))
    } else {
        Ok(r)
    }
}

/// A number this App stored under `key`, or None (tower.h `store_get`).
pub fn store_get(key: &str) -> Result<Option<f64>, Error> {
    let mut v = 0.0f64;
    match unsafe { sys::store_get(key.as_ptr(), len_of(key), &mut v) } {
        0 => Ok(Some(v)),
        -1 => Ok(None),
        r => Err(Error::from_raw(r)),
    }
}

/// Store `value` under `key` for every later start of this App, a reboot's
/// included: on the router's storage before this returns (tower.h
/// `store_set`). The same value again writes nothing; a key's value
/// changes at most once a minute, a faster change is [`Error::TooSoon`]
/// and stores nothing.
pub fn store_set(key: &str, value: f64) -> Result<(), Error> {
    let r = unsafe { sys::store_set(key.as_ptr(), len_of(key), value) };
    if r < 0 {
        Err(Error::from_raw(r))
    } else {
        Ok(())
    }
}

/// Send a value to the platform as one of app.toml's `[[publish]]` keys
/// (api 3, edge-runtime 1.2.0 or newer; tower.h `tower_publish`).
/// `Ok(())` when it went, or when a key with no `every` is given the value
/// it last sent; [`Error::TooSoon`] when it came inside the key's `every`
/// (or within a second of its last change) and was dropped - publish
/// again later; [`Error::Refused`] for a key app.toml does not list;
/// [`Error::BadArg`] for a value that is not a finite number.
pub fn publish(key: &str, value: f64) -> Result<(), Error> {
    let r = unsafe { sys::publish(key.as_ptr(), len_of(key), value) };
    if r < 0 {
        Err(Error::from_raw(r))
    } else {
        Ok(())
    }
}

/// What happened to a connection: `app_on_net(handle, event, why)`'s
/// event (tower.h TOWER_NET_*).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetEvent {
    /// 1: open (for a tls entry: and the server's certificate trusted).
    Connected,
    /// 2: bytes are waiting for [`net_recv`].
    Readable,
    /// 3: the send buffer has room again.
    Writable,
    /// 4: it ended; the reason says how.
    Closed,
    /// 5: it never opened; the reason says why.
    Refused,
    /// A number this crate does not know: a newer host's.
    Other(i32),
}

impl NetEvent {
    pub fn from_raw(e: i32) -> NetEvent {
        match e {
            1 => NetEvent::Connected,
            2 => NetEvent::Readable,
            3 => NetEvent::Writable,
            4 => NetEvent::Closed,
            5 => NetEvent::Refused,
            n => NetEvent::Other(n),
        }
    }

    /// The number tower.h gives this event.
    pub fn raw(self) -> i32 {
        match self {
            NetEvent::Connected => 1,
            NetEvent::Readable => 2,
            NetEvent::Writable => 3,
            NetEvent::Closed => 4,
            NetEvent::Refused => 5,
            NetEvent::Other(n) => n,
        }
    }
}

/// Why a connection was refused or closed: `app_on_net`'s third argument
/// (tower.h TOWER_NET_R_*, the router's apps_net.h APP_NET_R_*).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetReason {
    /// 0: no reason (connected, readable, writable).
    None,
    /// 1: no such [[network]] table, or a host or port outside it.
    NotListed,
    /// 2: every address is one no App reaches (the router, its LAN, a VPN, Tower),
    /// or an open connection's route moved so its address is one now.
    Blocked,
    /// 3: four new connections a minute.
    Limit,
    /// 4: the month's data limit.
    Data,
    /// 5: the network is off for this App on this router.
    Off,
    /// 6: the name did not resolve.
    Dns,
    /// 7: no connection within 10 s.
    Timeout,
    /// 8: every address refused it.
    Failed,
    /// 9: nothing moved for 10 minutes.
    Idle,
    /// 10: the far end closed.
    Peer,
    /// 11: the connection failed once open.
    Error,
    /// 12: a tls entry on a runtime without TLS.
    NoTls,
    /// 13: the TLS handshake failed, or the server's certificate is not trusted.
    Tls,
    /// 14: no CA bundle on the router and no `ca` pin on the entry.
    NoCa,
    /// A number this crate does not know: a newer host's.
    Other(i32),
}

impl NetReason {
    const ALL: [NetReason; 15] = [
        NetReason::None,
        NetReason::NotListed,
        NetReason::Blocked,
        NetReason::Limit,
        NetReason::Data,
        NetReason::Off,
        NetReason::Dns,
        NetReason::Timeout,
        NetReason::Failed,
        NetReason::Idle,
        NetReason::Peer,
        NetReason::Error,
        NetReason::NoTls,
        NetReason::Tls,
        NetReason::NoCa,
    ];

    pub fn from_raw(r: i32) -> NetReason {
        if r >= 0 && (r as usize) < NetReason::ALL.len() {
            NetReason::ALL[r as usize]
        } else {
            NetReason::Other(r)
        }
    }

    /// The number tower.h gives this reason.
    pub fn raw(self) -> i32 {
        match self {
            NetReason::Other(n) => n,
            known => NetReason::ALL.iter().position(|r| *r == known).unwrap_or(0) as i32,
        }
    }
}

/// A connection's handle: what [`net_connect`] returns and what
/// `app_on_net(handle, event, why)` is called with.
pub type Conn = i32;

/// Start a connection to the `[[network]]` table `name`, at its own host
/// and port (tower.h `net_connect`; api 3, edge-runtime 1.2.0 on). The
/// handle comes back at once; whether it opens comes to the App's
/// `app_on_net`, which it must export. [`Error::Full`] is 8 open.
pub fn net_connect(name: &str) -> Result<Conn, Error> {
    net_connect_to(name, "", 0)
}

/// [`net_connect`] naming the host (inside the table's network, or "" for
/// its own) and the port (inside its range, or 0 for its one port).
pub fn net_connect_to(name: &str, host: &str, port: u16) -> Result<Conn, Error> {
    let r = unsafe { sys::net_connect(name.as_ptr(), len_of(name), host.as_ptr(), len_of(host), port as i32) };
    if r < 0 {
        Err(Error::from_raw(r))
    } else {
        Ok(r)
    }
}

/// Queue bytes (for udp: one datagram): how many were taken - for tcp and
/// tls fewer when the 64 KB buffer had room for only part - and
/// [`Error::Full`] when it has no room (udp: not for the whole datagram);
/// [`NetEvent::Writable`] says when there is room. [`Error::Closed`] once
/// it ended.
pub fn net_send(conn: Conn, data: &[u8]) -> Result<usize, Error> {
    let r = unsafe { sys::net_send(conn, data.as_ptr(), len_of_bytes(data)) };
    if r < 0 {
        Err(Error::from_raw(r))
    } else {
        Ok(r as usize)
    }
}

/// What has come, into `buf` (udp: one datagram): its length, 0 for nothing
/// yet - it never waits. [`Error::Closed`] once it ended.
pub fn net_recv(conn: Conn, buf: &mut [u8]) -> Result<usize, Error> {
    let r = unsafe { sys::net_recv(conn, buf.as_mut_ptr(), len_of_bytes(buf)) };
    if r < 0 {
        Err(Error::from_raw(r))
    } else {
        Ok(r as usize)
    }
}

/// End the connection and free its handle.
pub fn net_close(conn: Conn) -> Result<(), Error> {
    let r = unsafe { sys::net_close(conn) };
    if r < 0 {
        Err(Error::from_raw(r))
    } else {
        Ok(())
    }
}

fn len_of_bytes(b: &[u8]) -> i32 {
    if b.len() > i32::MAX as usize {
        i32::MAX
    } else {
        b.len() as i32
    }
}

/// Why a [config] value could not be handed over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigError {
    /// No such key in app.toml's [config] (TOWER_E_NONE).
    Missing,
    /// The value is this many bytes and the buffer holds fewer.
    Cut(usize),
    /// The host refused the call (a bad key, say).
    Host(Error),
    /// The value is not UTF-8.
    NotText,
    /// The value is there and is not a number (config_f64).
    NotNumber,
}

/// The [config] value of `key`, as text, in `buf`.
pub fn config_get<'a>(key: &str, buf: &'a mut [u8]) -> Result<&'a str, ConfigError> {
    let cap = if buf.len() > i32::MAX as usize { i32::MAX } else { buf.len() as i32 };
    let r = unsafe { sys::config_get(key.as_ptr(), len_of(key), buf.as_mut_ptr(), cap) };
    if r == Error::None.raw() {
        return Err(ConfigError::Missing);
    }
    if r < 0 {
        return Err(ConfigError::Host(Error::from_raw(r)));
    }
    let n = r as usize;
    if n > buf.len() {
        return Err(ConfigError::Cut(n));
    }
    core::str::from_utf8(&buf[..n]).map_err(|_| ConfigError::NotText)
}

/// The longest [config] value app.toml can hold (apps.h
/// APP_CONFIG_VALUE_MAX less its NUL): a buffer of this many bytes takes
/// any value whole.
pub const CONFIG_VALUE_MAX: usize = 255;

/// A [config] value read as a number. Ok(None) when the key is missing,
/// so the App keeps its default; Err when the key is THERE and is not a
/// number - a setting the App must not quietly replace with a default
/// (MR !573 review #3). Read whole, into a buffer the size of the
/// manifest's longest value.
pub fn config_f64(key: &str) -> Result<Option<f64>, ConfigError> {
    let mut buf = [0u8; CONFIG_VALUE_MAX];
    match config_get(key, &mut buf) {
        Err(ConfigError::Missing) => Ok(None),
        Err(e) => Err(e),
        Ok(s) => s.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(Some).ok_or(ConfigError::NotNumber),
    }
}

/// A `type = "duration"` setting (api 2), which config_get hands over in
/// whole milliseconds. Ok(None) when the key is missing; Err when it is
/// there and is not whole milliseconds.
pub fn config_duration_ms(key: &str) -> Result<Option<u64>, ConfigError> {
    let mut buf = [0u8; CONFIG_VALUE_MAX];
    match config_get(key, &mut buf) {
        Err(ConfigError::Missing) => Ok(None),
        Err(e) => Err(e),
        Ok(s) => s.trim().parse::<u64>().map(Some).map_err(|_| ConfigError::NotNumber),
    }
}

/// A `type = "switch"` setting (api 2): `true` or `false`. Ok(None) when the
/// key is missing; Err when it is there and is neither.
pub fn config_switch(key: &str) -> Result<Option<bool>, ConfigError> {
    let mut buf = [0u8; CONFIG_VALUE_MAX];
    match config_get(key, &mut buf) {
        Err(ConfigError::Missing) => Ok(None),
        Err(e) => Err(e),
        Ok(s) => match s.trim() {
            "true" => Ok(Some(true)),
            "false" => Ok(Some(false)),
            _ => Err(ConfigError::NotNumber),
        },
    }
}

/// The buffers the host writes subscribed tag names into. The host keeps
/// the pointer it is given for the App's life, so a name buffer must live
/// as long: one per possible subscription, owned here.
struct NameBufs(UnsafeCell<[[u8; TAG_NAME_MAX]; MAX_SUBSCRIPTIONS]>);
// An App is one thread: the host calls it from its child process's only
// thread, one call at a time (mod_apps.c, in_call).
unsafe impl Sync for NameBufs {}
static NAMES: NameBufs = NameBufs(UnsafeCell::new([[0; TAG_NAME_MAX]; MAX_SUBSCRIPTIONS]));

struct NextSlot(UnsafeCell<usize>);
unsafe impl Sync for NextSlot {}
static NEXT: NextSlot = NextSlot(UnsafeCell::new(0));

/// A subscription: the host calls `app_on_tag(handle, ...)` for every new
/// value of a tag the pattern matches ("pump1.>", "*.freq").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Subscription {
    pub handle: i32,
    slot: usize,
}

/// Subscribe to a tag or a pattern. At most 32 per App.
pub fn tag_subscribe(pattern: &str) -> Result<Subscription, Error> {
    let slot = unsafe { *NEXT.0.get() };
    if slot >= MAX_SUBSCRIPTIONS {
        return Err(Error::Full);
    }
    let buf = unsafe { (*NAMES.0.get())[slot].as_mut_ptr() };
    let r = unsafe { sys::tag_subscribe(pattern.as_ptr(), len_of(pattern), buf, TAG_NAME_MAX as i32) };
    if r < 0 {
        return Err(Error::from_raw(r));
    }
    unsafe { *NEXT.0.get() = slot + 1 };
    Ok(Subscription { handle: r, slot })
}

impl Subscription {
    /// The name of the tag whose value `app_on_tag` was just called with,
    /// given the `name_len` it was called with, COPIED into `out`. None when
    /// the name was cut (longer than the runtime's tag names), does not fit
    /// `out`, or is not text.
    ///
    /// A copy, never a view of the host's buffer: the host writes each
    /// notification's name into that buffer before calling app_on_tag
    /// (mod_apps.c, the loop over C.subs), so a reference into it would
    /// change under the App at the next notification (MR !573 review #1).
    /// `[0u8; TAG_NAME_MAX]` always fits.
    pub fn name<'a>(&self, name_len: i32, out: &'a mut [u8]) -> Option<&'a str> {
        if name_len < 0 || name_len as usize > TAG_NAME_MAX || name_len as usize > out.len() {
            return None;
        }
        let n = name_len as usize;
        // Read through the raw pointer, so no reference into the host's
        // buffer outlives this copy.
        let src = unsafe { (*NAMES.0.get())[self.slot].as_ptr() };
        unsafe { core::ptr::copy_nonoverlapping(src, out.as_mut_ptr(), n) };
        core::str::from_utf8(&out[..n]).ok()
    }
}

/// The host writing a notification's name into a subscription's buffer, for
/// the tests: what mod_apps.c does before app_on_tag.
#[cfg(test)]
fn host_writes_name(slot: usize, name: &str) {
    let b = unsafe { &mut (*NAMES.0.get())[slot] };
    b[..name.len()].copy_from_slice(name.as_bytes());
}

/// On wasm an App has nowhere to unwind to: a panic traps, and the host ends
/// the App and starts it again after a delay (tower.h LIMITS). Off with
/// `default-features = false` for an App that brings its own handler.
#[cfg(all(target_arch = "wasm32", not(test), feature = "panic-handler"))]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

#[cfg(test)]
mod tests {
    use super::*;

    std::thread_local! {
        pub static CONFIG: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    fn config(pairs: &[(&str, &str)]) {
        CONFIG.with(|c| *c.borrow_mut() = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect());
    }

    /// config_f64 keeps the default only for a key that is not there; one
    /// that is there and is not a number is an error, and the longest value
    /// app.toml can hold is read whole (!573 follow-up 1).
    #[test]
    fn config_f64_tells_missing_from_unreadable() {
        let long = format!("80.{}", "0".repeat(CONFIG_VALUE_MAX - 3));
        assert_eq!(long.len(), CONFIG_VALUE_MAX);
        config(&[("high", "95.5"), ("word", "ninety"), ("empty", ""), ("long", &long), ("inf", "inf")]);
        assert_eq!(config_f64("high"), Ok(Some(95.5)));
        assert_eq!(config_f64("missing"), Ok(None));
        assert_eq!(config_f64("word"), Err(ConfigError::NotNumber));
        assert_eq!(config_f64("empty"), Err(ConfigError::NotNumber));
        assert_eq!(config_f64("inf"), Err(ConfigError::NotNumber));
        assert_eq!(config_f64("long"), Ok(Some(80.0)));
        let too_long = format!("{}0", long);
        config(&[("long", &too_long)]);
        assert_eq!(config_f64("long"), Err(ConfigError::Cut(CONFIG_VALUE_MAX + 1)));
    }

    /// Every `#define NAME (value)` in tower.h that this crate mirrors.
    fn defines() -> Vec<(String, i32)> {
        let h = include_str!("../../tower.h");
        h.lines()
            .filter_map(|l| {
                let mut w = l.split_whitespace();
                if w.next() != Some("#define") {
                    return None;
                }
                let name = w.next()?.to_string();
                let v: String = w.next()?.chars().filter(|c| *c != '(' && *c != ')').collect();
                v.parse::<i32>().ok().map(|n| (name, n))
            })
            .collect()
    }

    #[test]
    fn numbers_are_tower_h_s() {
        let d = defines();
        let want = |n: &str| d.iter().find(|(k, _)| k == n).map(|(_, v)| *v).unwrap_or_else(|| panic!("tower.h has no {}", n));
        assert_eq!(API_VERSION, want("TOWER_API_VERSION"));
        assert_eq!(Quality::Good as i32, want("TOWER_GOOD"));
        assert_eq!(Quality::Stale as i32, want("TOWER_STALE"));
        assert_eq!(Quality::Bad as i32, want("TOWER_BAD"));
        assert_eq!(Error::None.raw(), want("TOWER_E_NONE"));
        assert_eq!(Error::Refused.raw(), want("TOWER_E_REFUSED"));
        assert_eq!(Error::NotNumber.raw(), want("TOWER_E_NOT_NUMBER"));
        assert_eq!(Error::Full.raw(), want("TOWER_E_FULL"));
        assert_eq!(Error::BadArg.raw(), want("TOWER_E_BAD_ARG"));
        assert_eq!(Error::Range.raw(), want("TOWER_E_RANGE"));
        assert_eq!(Error::TooSoon.raw(), want("TOWER_E_TOO_SOON"));
        assert_eq!(Error::Failed.raw(), want("TOWER_E_FAILED"));
        assert_eq!(Error::NoAnswer.raw(), want("TOWER_E_NO_ANSWER"));
        assert_eq!(Error::Closed.raw(), want("TOWER_E_CLOSED"));
        assert_eq!(NetEvent::Connected.raw(), want("TOWER_NET_CONNECTED"));
        assert_eq!(NetEvent::Readable.raw(), want("TOWER_NET_READABLE"));
        assert_eq!(NetEvent::Writable.raw(), want("TOWER_NET_WRITABLE"));
        assert_eq!(NetEvent::Closed.raw(), want("TOWER_NET_CLOSED"));
        assert_eq!(NetEvent::Refused.raw(), want("TOWER_NET_REFUSED"));
        // Every TOWER_NET_R_* in order, and one this crate names for each.
        let reasons: Vec<&(String, i32)> = d.iter().filter(|(k, _)| k.starts_with("TOWER_NET_R_")).collect();
        assert_eq!(reasons.len(), NetReason::ALL.len());
        for (k, v) in reasons {
            assert!(!matches!(NetReason::from_raw(*v), NetReason::Other(_)), "{} = {} is not in NetReason", k, v);
            assert_eq!(NetReason::from_raw(*v).raw(), *v);
        }
        assert_eq!(NetReason::NoCa.raw(), want("TOWER_NET_R_NO_CA"));
        assert_eq!(NetReason::Tls.raw(), want("TOWER_NET_R_TLS"));
        assert_eq!(Level::Debug as i32, want("TOWER_DEBUG"));
        assert_eq!(Level::Info as i32, want("TOWER_INFO"));
        assert_eq!(Level::Warn as i32, want("TOWER_WARN"));
        assert_eq!(Level::Error as i32, want("TOWER_ERROR"));
        // And every TOWER_E_* tower.h has is one this crate knows by name:
        // a refusal added there must be added here.
        for (k, v) in &d {
            if k.starts_with("TOWER_E_") {
                assert!(!matches!(Error::from_raw(*v), Error::Other(_)), "{} = {} is not in Error", k, v);
            }
        }
    }

    /// A name taken in one notification stays that name when the host
    /// writes the next one into the same buffer (MR !573 review #1).
    #[test]
    fn a_kept_name_survives_the_next_notification() {
        let sub = Subscription { handle: 0, slot: 3 };
        host_writes_name(3, "pump1.level");
        let mut kept = [0u8; TAG_NAME_MAX];
        let first = sub.name(11, &mut kept).unwrap();
        host_writes_name(3, "pump2.level");
        assert_eq!(first, "pump1.level");
        let mut next = [0u8; TAG_NAME_MAX];
        assert_eq!(sub.name(11, &mut next), Some("pump2.level"));
        // a name longer than the caller's buffer is refused, not cut
        assert_eq!(sub.name(11, &mut [0u8; 4]), None);
    }

    /// api 2's duration and switch settings, as config_get hands them over:
    /// whole milliseconds, and true or false.
    #[test]
    fn duration_and_switch_settings() {
        config(&[("hold", "30000"), ("on", "true"), ("off", "false"), ("word", "soon"), ("frac", "1.5")]);
        assert_eq!(config_duration_ms("hold"), Ok(Some(30_000)));
        assert_eq!(config_duration_ms("missing"), Ok(None));
        assert_eq!(config_duration_ms("word"), Err(ConfigError::NotNumber));
        assert_eq!(config_duration_ms("frac"), Err(ConfigError::NotNumber));
        assert_eq!(config_switch("on"), Ok(Some(true)));
        assert_eq!(config_switch("off"), Ok(Some(false)));
        assert_eq!(config_switch("word"), Err(ConfigError::NotNumber));
        assert_eq!(config_switch("missing"), Ok(None));
    }

    #[test]
    fn errors_round_trip() {
        for n in -11..0 {
            assert_eq!(Error::from_raw(n).raw(), n);
        }
    }
}
