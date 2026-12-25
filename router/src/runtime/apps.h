#ifndef TOWER_APPS_H
#define TOWER_APPS_H

#include "runtime.h"

#include <stdio.h>

#define APP_API_VERSION      1

#define APP_NAME_MAX         59
#define APP_VERSION_MAX      32
#define APP_MAX_READS        16
#define APP_MAX_CONFIG       32
#define APP_CONFIG_KEY_MAX   64
#define APP_CONFIG_VALUE_MAX 256
#define APP_MANIFEST_MAX     16384

#define APP_PAGES_DEFAULT    16
#define APP_PAGES_MAX        64
#define APP_TICK_DEFAULT_MS  1000
#define APP_TICK_MIN_MS      100
#define APP_TICK_MAX_MS      60000

#define APP_E_NONE          (-1)
#define APP_E_REFUSED       (-2)
#define APP_E_NOT_NUMBER    (-3)
#define APP_E_FULL          (-4)
#define APP_E_BAD_ARG       (-5)
#define APP_E_RANGE         (-6)
#define APP_E_TOO_SOON      (-7)
#define APP_E_FAILED        (-8)
#define APP_E_NO_ANSWER     (-9)
#define APP_E_CLOSED        (-10)

#define APP_ASK_MS           10000
#define APP_ASKS_MAX         16
#define APP_READS_IN_FLIGHT  2
#define APP_READS_PER_TICK   8
#define APP_READ_MIN_MS      500
#define APP_STORE_KEYS       16
#define APP_STORE_KEY_MAX    31
#define APP_STORE_SETS       4
#define APP_STORE_MIN_MS     60000

#define APP_STATE_VERSION    1
#define APP_NET_STATE_VERSION 1
#define APP_STATE_LISTED     12
#define APP_STATE_BYTES      2048
#define APP_STATE_DIR        "/tmp/tower-apps"
#define APP_END_TRAP         1
#define APP_END_WATCHDOG     2
#define APP_END_SIGNAL       3
#define APP_END_EXIT         4
#define APP_REFUSED_MANIFEST 1
#define APP_REFUSED_MODULE   2
#define APP_REFUSED_DIR      3

#define APP_MAX_WRITES       16
#define APP_WRITE_ID_CHARS   "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz" \
                             "0123456789_@+-"
#define APP_ROLE_MAX         31
#define APP_REG_MAX          95
#define APP_EQUIP_MAX        63
#define APP_MAX_ROLES        8
#define APP_MAX_GRANTS       32
#define APP_MAX_GRANT_SETS   16
#define APP_INTERVAL_MAX_MS  86400000L

typedef struct {
    char   role[APP_ROLE_MAX + 1];
    char   reg[APP_REG_MAX + 1];
    int    has_min, has_max;
    double min, max;
    long   min_interval_ms;
} app_write_t;

#define APP_MANIFEST_API_MIN 1
#define APP_MANIFEST_API_MAX 3
#define APP_LABEL_MAX        64
#define APP_DESC_MAX         200
#define APP_UNIT_MAX         15
#define APP_USE_MAX          31
#define APP_MAX_USES         32
#define APP_MAX_CHOICES      16
#define APP_CHOICE_MAX       31
#define APP_CONFIG_RAW_MAX   1023
#define APP_DURATION_MAX_MS  86400000L

enum { APP_CFG_UNTYPED, APP_CFG_NUMBER, APP_CFG_CHOICE, APP_CFG_SWITCH,
       APP_CFG_TEXT, APP_CFG_DURATION };

typedef struct {
    char key[APP_CONFIG_KEY_MAX];
    char value[APP_CONFIG_VALUE_MAX];
    int  type;
    int  router_scope;
} app_config_t;

typedef struct {
    int    has_min, has_max;
    double min, max;
    char   choices[APP_MAX_CHOICES][APP_CHOICE_MAX + 1];
    int    nchoices;
} app_config_rule_t;

typedef struct {
    char   name[APP_USE_MAX + 1];
    char   equipment[APP_ROLE_MAX + 1];
    int    write;
    int    has_min, has_max;
    double min, max;
    long   min_interval_ms;
} app_use_t;

#define APP_MAX_NET          16
#define APP_NET_NAME_MAX     32
#define APP_NET_HOST_MAX     253
#define APP_NET_PURPOSE_MAX  120
#define APP_NET_PORT_SPAN    100
#define APP_NET_V4_PREFIX    24
#define APP_NET_V6_PREFIX    56
#define APP_NET_PIN_LEN      52

enum { APP_NET_TCP = 1, APP_NET_UDP, APP_NET_TLS };
enum { APP_HOST_NAME = 1, APP_HOST_IP4, APP_HOST_IP6, APP_HOST_CONFIG };
enum { APP_HOST_OK = 0, APP_HOST_BAD, APP_HOST_WILDCARD, APP_HOST_WIDE,
       APP_HOST_BITS, APP_HOST_NEVER, APP_HOST_MAPPED };

typedef struct {
    char name[APP_NET_NAME_MAX + 1];
    int  protocol;
    int  kind;
    char host[APP_NET_HOST_MAX + 1];
    unsigned char addr[16];
    int  prefix;
    int  port_lo, port_hi;
    int  ca_kind;
    char ca[APP_CONFIG_KEY_MAX > APP_NET_PIN_LEN + 1 ? APP_CONFIG_KEY_MAX
                                                    : APP_NET_PIN_LEN + 1];
} app_net_t;

#define APP_MAX_PUB          32
#define APP_PUB_KEY_MAX      32
#define APP_PUB_EVERY_MIN_MS 1000

typedef struct {
    char key[APP_PUB_KEY_MAX + 1];
    long every_ms;
} app_pub_t;

typedef struct {
    char name[APP_NAME_MAX + 1];
    char version[APP_VERSION_MAX + 1];
    int  api;
    int  memory_pages;
    int  tick_ms;
    char reads[APP_MAX_READS][RT_TAG_NAME_MAX + 1];
    int  nreads;
    app_config_t config[APP_MAX_CONFIG];
    int  nconfig;
    app_config_rule_t config_rule[APP_MAX_CONFIG];
    app_write_t writes[APP_MAX_WRITES];
    int  nwrites;
    char equipment[APP_MAX_ROLES][APP_ROLE_MAX + 1];
    int  nequipment;
    app_use_t uses[APP_MAX_USES];
    int  nuses;
    app_net_t net[APP_MAX_NET];
    int  nnet;
    app_pub_t pub[APP_MAX_PUB];
    int  npub;
} app_manifest_t;

typedef struct {
    char role[APP_ROLE_MAX + 1];
    char equipment[APP_EQUIP_MAX + 1];
} app_role_t;

typedef struct {
    char        name[APP_NAME_MAX + 1];
    char        version[APP_VERSION_MAX + 1];
    app_role_t  roles[APP_MAX_ROLES];
    int         nroles;
    app_write_t grants[APP_MAX_GRANTS];
    int         ngrants;
    app_write_t uses[APP_MAX_USES];
    int         nuses;
    app_config_t values[APP_MAX_CONFIG];
    int         nvalues;
    int         network;
    long        data_limit_mb;
} app_grant_set_t;

enum { APP_NET_OFF = 0, APP_NET_ON, APP_NET_DEV };
#define APP_DATA_LIMIT_MB_MAX 1048576L

typedef struct {
    app_grant_set_t app[APP_MAX_GRANT_SETS];
    int             napps;
} app_grants_t;

int  app_manifest_parse(app_manifest_t *m, const char *text, char *why,
                        size_t whysz);
int  app_manifest_load(app_manifest_t *m, const char *path, char *why,
                       size_t whysz);
FILE *app_fopen_regular(const char *path);
int  app_name_valid(const char *s);
int  app_pattern_covers(const char *outer, const char *inner);
int  app_may_read(const app_manifest_t *m, const char *name);
int  app_may_publish(const app_manifest_t *m, const char *name);
const char *app_config(const app_manifest_t *m, const char *key);
int  app_config_key_valid(const char *k);
int  app_config_value_ok(const app_manifest_t *m, int k, const char *value,
                         char *why, size_t whysz);
const app_use_t *app_use(const app_manifest_t *m, const char *name);
const app_net_t *app_net(const app_manifest_t *m, const char *name);
const app_pub_t *app_pub(const app_manifest_t *m, const char *key);
int  app_net_host_parse(const char *s, app_net_t *out);
int  app_net_pin_ok(const char *s);

int  app_grants_parse(app_grants_t *g, const char *text, char *why,
                      size_t whysz);
const app_grant_set_t *app_grants_for(const app_grants_t *g,
                                      const char *name);
int  app_grants_fit(const app_grant_set_t *gs, const app_manifest_t *m,
                    char *why, size_t whysz);
int  app_grants_change_ok(const app_grants_t *before,
                          const app_grants_t *after, const char *author,
                          char *why, size_t whysz);
const app_write_t *app_grant_use(const app_grant_set_t *gs,
                                 const char *name);
const char *app_grant_value(const app_grant_set_t *gs, const char *key);
int  app_use_tag(const app_grant_set_t *gs, const app_manifest_t *m,
                 const char *name, char *out, size_t outsz);
int  app_grants_carry(app_grant_set_t *out, const app_grant_set_t *gs,
                      const app_manifest_t *m, const app_config_t *was,
                      int nwas,
                      void (*dropped)(void *ctx, const char *key,
                                      const char *why),
                      void *ctx);
void app_grants_expand(app_grant_set_t *gs, const app_manifest_t *m);
const app_write_t *app_grant_find(const app_grant_set_t *gs,
                                  const char *role, const char *reg,
                                  const char **equipment);
int  app_write_id(char *out, size_t outsz, const char *app, const char *boot,
                  unsigned long pid, unsigned long long start_ms,
                  unsigned long seq);
int  app_word_valid(const char *s, size_t max, int dots);

int  rt_apps_main(int argc, char **argv);

#endif
