# Network

!!! info "Since SDK 0.3.2"
    The network calls came with SDK 0.3.2 ([Changelog](changelog.md#032-2026-12-20)) and run
    on edge-runtime 1.2.0 or newer.

An App can open connections to your own systems: an API it posts readings to, a historian it
mirrors values into, a server it fetches a schedule from. It connects only to the places its
`app.toml` lists, by the name it gives each one, and never by an address.

**Tower takes api-3 versions.** Its reviewer sees each version's network entries, and a
version that adds or changes one always waits for a person. Then each customer's
administrator approves the entries for their routers, with a monthly data limit. Until they
do, Tower installs and updates that version on none of their routers. A later version whose
entries are all ones they approved needs no new approval: the same places, or fewer. The
purpose may change; a host, port, protocol or pin may not.

## What the router does for you

Your App asks for a connection by an entry's name. The router then:

- resolves the entry's host, and refuses every address an App never reaches: the router
  itself, its local networks, the VPN and Tower, whatever a name resolves to;
- opens the socket and, for a `"tls"` entry, does TLS: it checks the server's certificate
  against its CA bundle (or the entry's `ca` pin) and the host name, so your App sends and
  receives plain bytes;
- counts every byte against the App's monthly data limit, and tells your App when a
  connection opens, has bytes for it, has room again, or ends.

Nothing here waits. A connect returns a handle at once, and what happens to it comes to your
App later, between its other calls, in `app_on_net`.

## Declare where it connects

Each place is one [`[[network]]`](manifest.md#network) table, and the manifest's `api` is 3:

```toml
api = 3

[[network]]
name = "endpoint"
direction = "out"
protocol = "tls"
host = "api.partner.example"
port = 443
purpose = "Send the tank's level"
```

A host can come from a setting the customer's administrator types
(`host = { config = "endpoint_host" }`), and a port can be a range. The
[app.toml reference](manifest.md#network) lists every key and what `check` refuses.

## Connect, send, receive

=== "C"

    ```c
    static int conn;

    TOWER_EXPORT(app_tick) void app_tick(void)
    {
        if (conn <= 0)                              /* none, or refused */
            conn = tower_net_connect("endpoint");   /* a handle > 0 */
    }

    TOWER_EXPORT(app_on_net) void app_on_net(int handle, int event, int why)
    {
        char buf[256];
        int n;

        switch (event) {
        case TOWER_NET_CONNECTED:
            tower_net_send(handle, "hello\n", 6);
            break;
        case TOWER_NET_READABLE:
            while ((n = tower_net_recv(handle, buf, sizeof buf)) > 0)
                ;                                     /* use buf[0..n) */
            break;
        case TOWER_NET_CLOSED:
        case TOWER_NET_REFUSED:                       /* why says why */
            tower_net_close(handle);
            conn = 0;
            break;
        }
    }
    ```

=== "Rust"

    ```rust
    use tower_app::{net_close, net_connect, net_recv, net_send, NetEvent};

    #[no_mangle]
    pub extern "C" fn app_on_net(handle: i32, event: i32, why: i32) {
        match NetEvent::from_raw(event) {
            NetEvent::Connected => { let _ = net_send(handle, b"hello\n"); }
            NetEvent::Readable => {
                let mut buf = [0u8; 256];
                while let Ok(n) = net_recv(handle, &mut buf) {
                    if n == 0 { break; }
                }
            }
            NetEvent::Closed | NetEvent::Refused => { let _ = net_close(handle); }
            _ => {}
        }
        let _ = why; // NetReason::from_raw(why) says why
    }
    ```

    `net_connect("endpoint")` returns `Ok(handle)`.

=== "Python"

    ```python
    import tower

    conn = None

    def tick():
        global conn
        if conn is None:
            conn = tower.net_connect("endpoint")

    def on_net(handle, event, why):
        global conn
        if event == tower.CONNECTED:
            tower.net_send(handle, b"hello\n")
        elif event == tower.READABLE:
            data = tower.net_recv(handle)      # b"" for nothing yet
        elif event in (tower.CLOSED, tower.REFUSED):
            tower.net_close(handle)
            conn = None
    ```

| Call | Returns |
|---|---|
| `net_connect(name)` | a handle at once. In C, `tower_net_connect_n(name, nlen, host, hlen, port)` names a host inside the entry's network or a port inside its range |
| `net_send(handle, bytes)` | how many bytes were taken (for `tcp` and `tls`, fewer when the 64 KB buffer had room for only part); when it has no room, `TOWER_E_FULL` (Rust: `Error::Full`; Python: 0), and `WRITABLE` says when there is room. Bytes sent before `CONNECTED` go out once it connects |
| `net_recv(handle, buffer)` | what has come, 0 (Python: `b""`) for nothing yet; for `udp`, one datagram |
| `net_close(handle)` | ends the connection and frees its handle |

Once a connection has ended, `net_send` and `net_recv` answer `TOWER_E_CLOSED` (Rust:
`Error::Closed`; Python: `net_send` raises `OSError`, `net_recv` returns `None`).

## Events and reasons

`app_on_net(handle, event, why)` (Python: `on_net`) is called for each of your connections:

| Event | Meaning |
|---|---|
| `CONNECTED` | it is open; for `"tls"`, the server's certificate is trusted |
| `READABLE` | bytes are waiting for `net_recv` |
| `WRITABLE` | the send buffer has room again |
| `CLOSED` | it ended; `why` says how |
| `REFUSED` | it never opened; `why` says why |

| Reason | Meaning |
|---|---|
| `NOT_LISTED` | no entry by that name, or a host or port outside it |
| `BLOCKED` | every address is one no App reaches (the router, its local networks, the VPN, Tower), or, on `closed`, an open connection's route moved so its address is one now |
| `LIMIT` | more than four new connections in a minute |
| `DATA` | the App has used this month's data limit |
| `OFF` | the network is off for this App on this router |
| `DNS` | the name did not resolve |
| `TIMEOUT` | no connection within 10 seconds |
| `FAILED` | every address refused it |
| `IDLE` | nothing moved for 10 minutes |
| `PEER` | the far end closed |
| `ERROR` | the connection failed once open |
| `NO_TLS` | a `"tls"` entry on a runtime without TLS |
| `TLS` | the TLS handshake failed, or the certificate is not trusted |
| `NO_CA` | the router has no CA bundle and the entry has no `ca` pin |

The router also writes one line about each refusal to your App's log. The numbers are in the
[Host API reference](host-api.md#constants); in C they are `TOWER_NET_*` and
`TOWER_NET_R_*`, in Python `tower.CONNECTED` and `tower.R_NOT_LISTED` and so on.

## Limits

| What | Limit |
|---|---|
| Connections open at once | 8 |
| New connections | 4 a minute |
| Connecting | 10 seconds |
| Idle | 10 minutes, then the router closes it |
| Queued to send | 64 KB per connection |
| A UDP datagram | 8 KB |
| Data | a monthly limit, 500 MB unless the customer's administrator sets another or none |

## What Tower shows {#what-tower-shows}

The router reports what your App sent and received this month, per entry, and the
connections it refused and why. Tower shows the numbers to the customer on the router's
Apps tab, and the customer's administrator can switch your App's network off on one router
(the router restarts your App with its network off, and every connection it asks for comes back refused with `OFF`) or change
its data limit. Hillcrest can switch it off on every router.

On **My Apps** you see each version's month in sums - sent, received, refused - across every
router that runs it, and never which router or which customer. A router counts your App's
month, not a version's: after an update in the month, its whole month is counted under the
version it runs now.

When your App reaches its data limit, the router closes its connections and refuses new ones
with `DATA` until the month ends (UTC) or the customer raises the limit, and the customer's
History records it once for the month.

## Dev builds {#dev-builds}

A [dev build](ci.md#dev-builds) needs no `[[network]]` entry for where it connects. Give
`net_connect` the name `"tcp"`, `"udp"` or `"tls"` with the host and the port, and the
router connects there with no data limit. It still refuses everything any App is refused,
and one thing more: a dev build reaches **public internet addresses only**. These are
refused wherever the router routes them, its WAN port included:

- `10.0.0.0/8`, `172.16.0.0/12` and `192.168.0.0/16`;
- `100.64.0.0/10`, carrier-grade NAT;
- `fc00::/7`, IPv6 unique local addresses.

Such an address comes back `refused` with `BLOCKED`. To test against a server on a site's own
network, list it in a `[[network]]` entry and send the version for review: an approved version
reaches what its entries name.

## TLS

The router speaks TLS 1.2 (ECDHE with RSA or ECDSA, AES-GCM or ChaCha20-Poly1305), so a server
that offers only TLS 1.3 is refused. It trusts a server whose certificate chain its CA bundle
signs, or whose own certificate carries the entry's `ca` pin, or a CA certificate it sends in its
chain does (see [app.toml](manifest.md#network) for how to make one). A server that sends its
certificate alone is pinned by its own key. Either way the certificate must name the entry's
host, be inside its dates by the router's clock, and be one for a server.

## A drive write and a broker in one App { #drive-and-broker }

An App that sets a drive's speed and also talks to a broker on the internet, such as a Kafka
cluster, is **one api 3 App**. api 3 is api 2 with `[[network]]` and `[[publish]]` added, so
its manifest takes the write `[[uses]]` and the `[[network]]` entry together. You do not need
api 1 for the write: a write use reaches the drive's register (say its `FreqSet`) through the
mapping Tower sends each router ([Equipment and named values](named-io.md)). And you do not
need two Apps: at api 2 and 3 an App reads only its own uses and its own `app.<name>.` tags,
so a second App could not hand it data.

```toml
name = "drive-broker"
version = "1.0.0"
api = 3
description = "Sends a drive's frequency to a broker and sets the speed it answers."
tick_ms = 1000

[[equipment]]
key = "drive"
label = "The pump's drive"

[[uses]]
name = "motor_freq"
label = "Motor frequency"
equipment = "drive"
access = "read"
unit = "Hz"

[[uses]]
name = "freq_set"
label = "Speed setpoint"
equipment = "drive"
access = "write"
unit = "Hz"
min = 30
max = 60
min_interval_ms = 5000

[[config]]
key = "broker_host"
label = "Broker host"
type = "text"
default = ""
scope = "router"

[[network]]
name = "broker"
direction = "out"
protocol = "tls"
host = { config = "broker_host" }
port = 9093
purpose = "Send the drive's frequency and receive its speed setpoint"
```

The calls: read the frequency, send it, and write the setpoint that comes back.

=== "C"

    ```c
    static int conn;

    TOWER_EXPORT(app_tick) void app_tick(void)
    {
        double hz;

        if (conn <= 0)                  /* none yet, or refused */
            conn = tower_net_connect("broker");
        else if (tag_get("motor_freq", 10, &hz) == TOWER_GOOD) {
            /* encode hz in your broker's protocol and tower_net_send it */
        }
    }

    TOWER_EXPORT(app_on_net) void app_on_net(int handle, int event, int why)
    {
        char buf[512];
        int n;

        if (event == TOWER_NET_READABLE) {
            while ((n = tower_net_recv(handle, buf, sizeof buf)) > 0) {
                double hz = 0; /* the setpoint, decoded from buf[0..n) */
                tower_write_use("freq_set", hz);  /* TOWER_E_RANGE outside 30-60 */
            }
        } else if (event == TOWER_NET_CLOSED || event == TOWER_NET_REFUSED) {
            tower_net_close(handle);
            conn = 0;
        }
    }
    ```

=== "Rust"

    ```rust
    use tower_app::{net_close, net_connect, net_recv, tag_get, write_use, Conn, NetEvent, Quality};

    static mut CONN: Option<Conn> = None;

    #[no_mangle]
    pub extern "C" fn app_tick() {
        unsafe {
            match CONN {
                None => CONN = net_connect("broker").ok(),
                Some(_) => {
                    if let Ok((_hz, Quality::Good)) = tag_get("motor_freq") {
                        // encode _hz in your broker's protocol and net_send it
                    }
                }
            }
        }
    }

    #[no_mangle]
    pub extern "C" fn app_on_net(handle: i32, event: i32, _why: i32) {
        match NetEvent::from_raw(event) {
            NetEvent::Readable => {
                let mut buf = [0u8; 512];
                while let Ok(n) = net_recv(handle, &mut buf) {
                    if n == 0 { break; }
                    let hz = 0.0; // the setpoint, decoded from buf[..n]
                    let _ = write_use("freq_set", hz); // Err(Error::Range) outside 30-60
                }
            }
            NetEvent::Closed | NetEvent::Refused => {
                let _ = net_close(handle);
                unsafe { CONN = None; }
            }
            _ => {}
        }
    }
    ```

=== "Python"

    ```python
    import tower

    conn = None

    def tick():
        global conn
        if conn is None:
            conn = tower.net_connect("broker")
            return
        hz = tower.tag_get("motor_freq")     # None when there is no reading or it is bad
        if hz is not None:
            pass  # encode hz in your broker's protocol and tower.net_send it

    def on_net(handle, event, why):
        global conn
        if event == tower.READABLE:
            data = tower.net_recv(handle)
            if data:
                hz = 0.0  # the setpoint, decoded from data
                tower.write_use("freq_set", hz)   # raises outside 30-60
        elif event in (tower.CLOSED, tower.REFUSED):
            tower.net_close(handle)
            conn = None
    ```

What to know before you build it:

- **The SDK carries no Kafka client.** The router gives your App a TLS connection and the
  bytes on it; the protocol on top is your App's, as HTTP is in the
  [level-post sample](samples.md#level-post). For Kafka that means its own wire protocol, or
  an HTTPS endpoint in front of the cluster, such as a REST proxy, which is much less code.
- **A Kafka client connects to more than one host.** It asks the first broker for the cluster
  and is told each broker's address. Every one of them must be inside a `[[network]]` entry
  (a network of up to `/24`, or one entry per broker, 16 entries at most), and the router
  speaks TLS 1.2 only ([TLS](#tls)).
- **The limits a client meets:** 8 connections open at once, 4 new ones a minute, a
  connection closed after 10 minutes with nothing moving, and a monthly data limit (500 MB
  unless the customer's administrator sets another). A producer that streams every reading
  can reach it: batch, and send a summary.
- **No secret to sign in with.** A setting is shown to everyone who sees the App and is no
  place for a password or a token, and the router presents no client certificate. Use a broker
  endpoint that takes your App by its network or by a pinned server, or one in front of it
  that does.
- **The write is held to the use's range and the router's mapping,** and to
  `min_interval_ms`; a setpoint outside them is refused and never reaches the drive. A version
  sent without source writes each use at most once a minute, whatever `min_interval_ms` says,
  unless Hillcrest sets a shorter limit. On a router Tower sends no mapping to, `freq_set` is
  refused and `motor_freq` reads as missing.

## Python

A Python App that lists `[[network]]` is linked with the network calls; one that does not has
no `tower.net_*` at all, and so installs on routers with an older runtime.

## Try it on your computer

`tower-app run` runs the network with the router's own checks, and its connections are real:
see [Testing with run](testing.md#the-network). The [level-post sample](samples.md#level-post)
is a complete App that posts to an HTTPS endpoint.
