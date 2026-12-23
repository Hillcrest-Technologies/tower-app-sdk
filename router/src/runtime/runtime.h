#ifndef TOWER_RUNTIME_H
#define TOWER_RUNTIME_H

#include <stddef.h>
#include <stdio.h>
#include <sys/socket.h>

#include "util.h"

#ifndef TOWER_RUNTIME_VERSION
#define TOWER_RUNTIME_VERSION "0.0-dev"
#endif

#define RT_MAX_CONTROL      4096
#define RT_MAX_MSG_HEAD     (2 * RT_MAX_CONTROL + 64)
#define RT_TAG_NAME_MAX     200
#define RT_TAG_RECORD_MAX   1024
#define RT_TAG_REPLY_MIN    (RT_TAG_RECORD_MAX + 2 * RT_TAG_NAME_MAX + 128)
#define RT_BURST_RATE_MIN_MS 1000
#define RT_BURST_RATE_MAX_MS 10000
#define RT_BURST_MAX_S       3600
#define RT_BURST_GAP_MS      250
#define RT_BURST_SAY_MS      5000
#define RT_BURST_LEASE_MS    60000
#define RT_BURST_SUBJECT       "rt.modbus.burst"
#define RT_BURST_STATE_SUBJECT "rt.modbus.burst.state"
#define RT_SUB_TEXT         64
#define RT_JSON_DEPTH       16

typedef struct {
    char   host[64];
    int    port;
    int    max_conn;
    size_t max_payload;
    size_t max_pending;
    int    max_subs;
    int    ping_ms;
    int    ping_max;
    int    discover_ms;
    int    max_tags;
    int    max_modules;
} rt_config_t;

void rt_config_defaults(rt_config_t *cfg);

typedef struct rt rt_t;
typedef struct rt_client rt_client_t;
typedef struct rt_sub rt_sub_t;

typedef void (*rt_handler_fn)(rt_t *rt, void *ctx, const char *subject,
                              const char *reply, const char *data, size_t len);

struct rt_sub {
    rt_client_t *owner;
    rt_handler_fn fn;
    void  *ctx;
    char  *subject;
    char  *queue;
    char  *sid;
    unsigned long long max;
    unsigned long long delivered;
    int    dead;
    rt_sub_t *next;
};

struct rt_client {
    int    fd;
    unsigned long long cid;
    char   name[64];
    char   lang[16];
    int    verbose;
    int    echo;
    int    tag_will;
    buf_t  in;
    buf_t  out;
    size_t out_off;
    long long last_rx_ms;
    long long ping_at_ms;
    int    pings_out;
    int    nsubs;
    size_t sub_text;
    unsigned long long errors;
    int    polled;
    int    dead;
    rt_sub_t *subs;
    rt_client_t *next;
};

typedef struct {
    unsigned long long msgs_in, msgs_out, bytes_in, bytes_out;
    unsigned long long slow_consumers, stale, proto_errors, refused;
} rt_stats_t;

typedef struct {
    char  *name;
    char  *rec;
    size_t len;
    long long at_ms;
    unsigned long long owner;
} rt_tag_t;

typedef struct {
    rt_tag_t *slots;
    size_t cap, count;
    unsigned long long accepted, rejected, full;
} rt_tags_t;

typedef struct {
    char name[64], id[64], version[32];
    long long seen_ms;
    int  used;
} rt_module_t;

typedef struct {
    rt_module_t *list;
    long long next_ms;
    unsigned long long pings, replies, dropped;
} rt_modules_t;

struct rt {
    rt_config_t cfg;
    int    lfd;
    int    port;
    char   server_id[24];
    long long started_ms;
    rt_client_t *clients;
    int    nclients;
    rt_sub_t *subs;
    unsigned long long next_cid;
    int    depth;
    int    ended;
    void  *pfds;
    size_t npfds;
    rt_stats_t st;
    rt_tags_t tags;
    unsigned long long from;
    rt_modules_t mods;
};

int  rt_open(rt_t *rt, const rt_config_t *cfg);
int  rt_once(rt_t *rt, int timeout_ms);
void rt_close(rt_t *rt);

int  rt_subscribe_internal(rt_t *rt, const char *subject, rt_handler_fn fn,
                           void *ctx);
const char *rt_log_text(char *out, size_t outsz, const char *s);
void rt_publish(rt_t *rt, rt_client_t *origin, const char *subject,
                const char *reply, const char *data, size_t len);

long long rt_now_ms(void);
void rt_clock_override(long long ms);

int  rt_subject_valid(const char *s, int wild);
int  rt_subject_match(const char *pat, const char *subj);

const char *rt_json_value(const char *p, const char *end, int depth);
typedef int (*rt_json_member_fn)(void *ctx, const char *key, size_t klen,
                                 const char *v, const char *ve);
int  rt_json_object(const char *p, size_t n, rt_json_member_fn fn, void *ctx);
int  rt_json_array(const char *v, const char *ve,
                   int (*fn)(void *ctx, int k, const char *e,
                             const char *ee), void *ctx);
int  rt_json_key_is(const char *key, size_t klen, const char *want);
int  rt_json_bool(const char *v, const char *ve, int *out);
int  rt_json_string(const char *v, const char *ve, char *out, size_t outsz);
void rt_json_text(buf_t *b, const char *s);

int  rt_tags_init(rt_t *rt);
void rt_tags_free(rt_t *rt);
void rt_tags_lost(rt_t *rt, unsigned long long cid, const char *name);
int  rt_tag_record_valid(const char *rec, size_t len);

int  rt_modules_init(rt_t *rt);
void rt_modules_free(rt_t *rt);
void rt_modules_tick(rt_t *rt, long long now);
int  rt_modules_count(const rt_t *rt);

struct sockaddr_storage;
int  rt_loopback_addr(const char *host, int port,
                      struct sockaddr_storage *ss, socklen_t *len);
int  rt_hostport(const char *arg, char *host, size_t hostsz, int *port);

typedef struct {
    int    fd;
    buf_t  in;
    size_t max_payload;
    int    tag_will;
} rt_nc_t;

typedef void (*rt_nc_msg_fn)(void *ctx, const char *subject,
                             const char *reply, const char *data, size_t len);

void rt_nc_init(rt_nc_t *nc);
int  rt_nc_connect(rt_nc_t *nc, const char *host, int port, const char *name,
                   int timeout_ms, char *why, size_t whysz);
int  rt_nc_sub(rt_nc_t *nc, const char *subject, int sid);
int  rt_nc_pub(rt_nc_t *nc, const char *subject, const char *reply,
               const char *data, size_t len);
int  rt_nc_pump(rt_nc_t *nc, int timeout_ms, rt_nc_msg_fn fn, void *ctx);
void rt_nc_close(rt_nc_t *nc);

int  rt_ctl_main(int argc, char **argv);

int  rt_modbus_main(int argc, char **argv, char **envp);

int  rt_hash_main(int argc, char **argv, FILE *out, FILE *err);

int  rt_check_main(int argc, char **argv, char **envp, FILE *out,
                   FILE *err);

#endif
