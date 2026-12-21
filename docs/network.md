# Network

!!! info "Since SDK 0.3.2"
    The network calls came with SDK 0.3.2 ([Changelog](changelog.md#032-2026-12-20)) and run
    on edge-runtime 1.2~beta.5 or newer.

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
        if (!conn)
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

## Python

A Python App that lists `[[network]]` is linked with the network calls; one that does not has
no `tower.net_*` at all, and so installs on routers with an older runtime.

## Try it on your computer

`tower-app run` runs the network with the router's own checks, and its connections are real:
see [Testing with run](testing.md#the-network). The [level-post sample](samples.md#level-post)
is a complete App that posts to an HTTPS endpoint.
