/* level-post: the SDK's network sample. Every `every` (a setting, 60 s by
 * default) it reads a tank's level and POSTs it as JSON to the HTTPS
 * endpoint the customer's administrator types in its settings - the sample
 * that shows app.toml api 3: a [[network]] entry, a connection opened by
 * the entry's name, the router doing TLS, and the answer read in
 * app_on_net.
 *
 *   app.toml:  api 3, [[uses]] level (read), [[network]] endpoint (tls,
 *              host from the setting endpoint_host, port 443),
 *              [[config]] endpoint_host, path = "/", every = 60s
 *   sends      POST <path> HTTP/1.1, body {"level": <value>}
 *   publishes  app.level-post.status  the endpoint's HTTP status (200,
 *                                     404, ...); quality bad, value 0,
 *                                     when no answer came - the log line
 *                                     says why
 *
 * Nothing is sent while the level is not a good number: a post of a value
 * nobody measured would read as a reading. One connection at a time: a
 * post still open when the next is due is left to finish (the router ends
 * a connection idle for 10 minutes).
 *
 * The App sends plain bytes and receives plain bytes; the router opens the
 * TLS session, checks the server's certificate against its CA bundle and
 * the host name, and counts every byte against the App's monthly data
 * limit. HTTP is the App's own: this is the least of HTTP/1.1 that a
 * server answers - one request, Connection: close, and the final status
 * line read back (an interim 1xx, such as 103 Early Hints, is read past).
 *
 * Build it with `tower-app build` in this directory, or with
 * agent-c/apps-sdk/build.sh, which builds the committed level-post.wasm
 * with the same flags.
 */
#include "tower.h"

/* Sized for the longest setting the router holds (255 bytes), so a long
 * path is the path and never cut to "/" (the review of !895, round 4). */
static char host[256];
static int host_len;
static char path[256] = "/";
static int path_len = 1;
static double every_ms = 60000.0;
static long long last = -1;     /* when the last post was started */
static int conn;                /* the open connection's handle, 0 none */
static char req[768];            /* both settings at their longest */
static int req_len, req_sent;
static char resp[16];           /* "HTTP/1.1 200 " is all it reads */
static int resp_len;
static int interim;             /* in a 1xx's headers, skipped */
static int matched;             /* how much of their "\r\n\r\n" end came */

/* A text setting into buf (NUL-terminated): its length, or -1 when it is
 * not there or does not fit. */
static int text_setting(const char *key, char *buf, int cap)
{
    int n = config_get(key, tower_strlen(key), buf, cap - 1);

    if (n < 0 || n > cap - 1)
        return -1;
    buf[n] = '\0';
    return n;
}

static void settings(void)
{
    char buf[32];
    int n;

    host_len = text_setting("endpoint_host", host, (int)sizeof host);
    if (host_len < 0)
        host_len = 0;
    n = text_setting("path", path, (int)sizeof path);
    if (n > 0 && path[0] == '/')
        path_len = n;
    else {
        path[0] = '/';
        path[1] = '\0';
        path_len = 1;
    }
    /* A duration reaches the App in whole milliseconds. */
    n = text_setting("every", buf, (int)sizeof buf);
    if (n > 0 && tower_strtod(buf, n) >= 1000.0)
        every_ms = tower_strtod(buf, n);
}

TOWER_EXPORT(app_init) void app_init(void)
{
    settings();
    if (!host_len)
        TOWER_LOG(TOWER_WARN, "no endpoint_host set: nothing is sent until "
                              "an administrator types one");
}

/* Tower changed a setting: read them again. */
TOWER_EXPORT(app_on_config) void app_on_config(void)
{
    settings();
}

/* --- the request, built without a C library ---------------------------- */

static void put(const char *s, int n)
{
    for (int i = 0; i < n && req_len < (int)sizeof req; i++)
        req[req_len++] = s[i];
}

static void put_s(const char *s)
{
    put(s, tower_strlen(s));
}

static void put_int(long long v, char *out, int *len)
{
    char d[20];
    int n = 0;

    if (v < 0) {
        out[(*len)++] = '-';
        v = -v;
    }
    do {
        d[n++] = (char)('0' + v % 10);
        v /= 10;
    } while (v && n < (int)sizeof d);
    while (n)
        out[(*len)++] = d[--n];
}

/* {"level":<value to two decimals>} into body: its length. */
static int json_body(double level, char *body)
{
    int len = 0;
    long long hundredths;
    const char *head = "{\"level\":";

    while (*head)
        body[len++] = *head++;
    if (level < 0) {
        body[len++] = '-';
        level = -level;
    }
    hundredths = (long long)(level * 100.0 + 0.5);
    put_int(hundredths / 100, body, &len);
    body[len++] = '.';
    body[len++] = (char)('0' + hundredths / 10 % 10);
    body[len++] = (char)('0' + hundredths % 10);
    body[len++] = '}';
    return len;
}

static void build_request(double level)
{
    char body[48], num[24];
    int body_len = json_body(level, body), num_len = 0;

    put_int(body_len, num, &num_len);
    req_len = req_sent = 0;
    put_s("POST ");
    put(path, path_len);
    put_s(" HTTP/1.1\r\nHost: ");
    put(host, host_len);
    put_s("\r\nContent-Type: application/json\r\nContent-Length: ");
    put(num, num_len);
    put_s("\r\nConnection: close\r\nUser-Agent: level-post\r\n\r\n");
    put(body, body_len);
}

/* --- the post ----------------------------------------------------------- */

static void send_rest(void)
{
    int n = tower_net_send(conn, req + req_sent, req_len - req_sent);

    if (n > 0)
        req_sent += n;
}

/* The connection is over: say how, and free its handle. */
static void finish(int status, const char *why)
{
    if (status > 0)
        TAG_PUBLISH("app.level-post.status", (double)status, TOWER_GOOD);
    else {
        TAG_PUBLISH("app.level-post.status", 0.0, TOWER_BAD);
        TOWER_LOG(TOWER_WARN, why);
    }
    tower_net_close(conn);
    conn = 0;
}

TOWER_EXPORT(app_tick) void app_tick(void)
{
    long long now = now_ms();
    double level;
    int q;

    if (conn || !host_len || (last >= 0 && now - last < (long long)every_ms))
        return;
    last = now;
    q = TAG_GET("level", &level);
    if (q != TOWER_GOOD || level != level) {
        TOWER_LOG(TOWER_INFO, "no good level reading: nothing sent");
        return;
    }
    build_request(level);
    /* The handle comes back at once; whether the connection opens comes
     * to app_on_net. Bytes sent before it opens wait for it. */
    conn = tower_net_connect("endpoint");
    if (conn <= 0) {
        conn = 0;
        TOWER_LOG(TOWER_WARN, "net_connect refused the endpoint entry");
        return;
    }
    resp_len = interim = matched = 0;
    send_rest();
}

TOWER_EXPORT(app_on_net) void app_on_net(int handle, int event, int why)
{
    if (handle != conn)
        return;
    switch (event) {
    case TOWER_NET_CONNECTED:
    case TOWER_NET_WRITABLE:
        if (req_sent < req_len)
            send_rest();
        break;
    case TOWER_NET_READABLE:
        /* A byte at a time: the status line is 12 bytes, and an interim
         * 1xx's headers are skipped to their blank line. */
        for (;;) {
            char c;
            if (tower_net_recv(conn, &c, 1) <= 0)
                break;
            if (interim) {
                matched = c == "\r\n\r\n"[matched] ? matched + 1
                                                     : (c == '\r');
                if (matched == 4)
                    interim = matched = resp_len = 0;
                continue;
            }
            resp[resp_len++] = c;
            if (resp_len == 12) {
                /* "HTTP/1.1 200" - the three digits after the space */
                int status = 0;
                for (int i = 9; i < 12; i++)
                    status = status * 10 + (resp[i] - '0');
                if (resp[8] != ' ' || status < 100 || status > 599) {
                    finish(0, "the endpoint did not answer in HTTP");
                    return;
                }
                if (status < 200) {
                    interim = 1;
                    matched = 0;
                    continue;
                }
                finish(status, "");
                return;
            }
        }
        break;
    case TOWER_NET_REFUSED:
        finish(0, why == TOWER_NET_R_OFF
                      ? "refused: the network is off for this App here"
                  : why == TOWER_NET_R_DATA
                      ? "refused: this month's data limit is reached"
                  : why == TOWER_NET_R_BLOCKED
                      ? "refused: the endpoint is an address no App reaches"
                  : why == TOWER_NET_R_DNS
                      ? "refused: the endpoint's name did not resolve"
                      : "refused: the router's log says why");
        break;
    case TOWER_NET_CLOSED:
        finish(0, why == TOWER_NET_R_TLS
                      ? "closed: the TLS handshake failed or the certificate "
                        "is not trusted"
                      : "closed before the endpoint answered");
        break;
    }
}
