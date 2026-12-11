#include "apps.h"

#include <ctype.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

enum { SEC_TOP, SEC_CONFIG, SEC_WRITES, SEC_EQUIP, SEC_USES, SEC_CONFIGS };
#define T_KEYS 10
static const char *const EQUIP_KEYS[T_KEYS] = {
    "key", "label", "description" };
static const char *const USE_KEYS[T_KEYS] = {
    "name", "label", "equipment", "access", "unit", "min", "max",
    "min_interval_ms" };
static const char *const CONFIG_KEYS[T_KEYS] = {
    "key", "label", "type", "scope", "default", "unit", "min", "max",
    "choices", "labels" };

typedef struct {
    app_manifest_t *m;
    const char *cursor;
    char *why;
    size_t whysz;
    int  failed;
    int  section;
    int  w_role, w_reg, w_min, w_max, w_iv;
    int  configs;
    int  has_name, has_version, has_api, has_pages, has_tick, has_reads;
    int  has_desc;
    int  cut;
    const char *old_section, *new_section;
    int  n_configs;
    char raw[T_KEYS][APP_CONFIG_RAW_MAX + 1];
    int  given[T_KEYS];
} scan_t;

static void fail(scan_t *s, const char *fmt, ...)
{
    va_list ap;

    if (s->failed++)
        return;
    va_start(ap, fmt);
    vsnprintf(s->why, s->whysz, fmt, ap);
    va_end(ap);
}

static int next_line(scan_t *s, char *line, size_t linesz)
{
    size_t len = 0;
    int depth = 0, instr = 0;

    if (!*s->cursor)
        return 0;
    for (;;) {
        char c = *s->cursor;
        if (!c)
            break;
        s->cursor++;
        if (instr) {
            if (c == '"')
                instr = 0;
            else if (c == '\\' && *s->cursor) {
                if (len + 1 < linesz)
                    line[len++] = c;
                else
                    s->cut = 1;
                c = *s->cursor++;
            }
        } else {
            if (c == '"')
                instr = 1;
            else if (c == '[')
                depth++;
            else if (c == ']') {
                if (depth)
                    depth--;
            } else if (c == '#') {
                while (*s->cursor && *s->cursor != '\n')
                    s->cursor++;
                continue;
            } else if (c == '\n' && depth == 0)
                break;
        }
        if (len + 1 < linesz)
            line[len++] = c;
        else
            s->cut = 1;
    }
    line[len] = '\0';
    return 1;
}

static int string_at(const char **pp, char *out, size_t outsz)
{
    const char *p = *pp;
    size_t o = 0;

    if (outsz)
        out[0] = '\0';
    if (*p != '"')
        return -1;
    for (p++; *p && *p != '"'; p++) {
        char c = *p;
        if (c == '\\') {
            p++;
            if (*p == 'n')
                c = '\n';
            else if (*p == 't')
                c = '\t';
            else if (*p == '"' || *p == '\\')
                c = *p;
            else {
                out[o] = '\0';
                return -1;
            }
        }
        if (o + 1 >= outsz) {
            out[o] = '\0';
            return -1;
        }
        out[o++] = c;
    }
    out[o] = '\0';
    if (*p != '"')
        return -1;
    *pp = p + 1;
    return 0;
}

static int string_value(const char *raw, char *out, size_t outsz)
{
    const char *p = raw;
    if (string_at(&p, out, outsz) != 0)
        return -1;
    while (*p == ' ' || *p == '\t')
        p++;
    return *p ? -1 : 0;
}

static int text_ok(const char *t, size_t lo, size_t hi)
{
    size_t n = strlen(t);
    if (n < lo || n > hi)
        return 0;
    for (; *t; t++)
        if ((unsigned char)*t < 0x20 || (unsigned char)*t == 0x7f)
            return 0;
    return 1;
}

static long whole(const char *s, long lo, long hi)
{
    long v = 0;
    if (!*s || strlen(s) > 9)
        return -1;
    for (; *s; s++) {
        if (*s < '0' || *s > '9')
            return -1;
        v = v * 10 + (*s - '0');
    }
    return v >= lo && v <= hi ? v : -1;
}

static void reads_value(scan_t *s, const char *raw)
{
    app_manifest_t *m = s->m;
    const char *p = raw;

    if (*p != '[') {
        fail(s, "app.toml's reads must be an array of tag patterns");
        return;
    }
    for (p++;;) {
        char subj[RT_TAG_NAME_MAX + 8], *r;

        while (*p == ' ' || *p == '\t' || *p == '\n' || *p == '\r')
            p++;
        if (*p == ']') {
            for (p++; *p == ' ' || *p == '\t' || *p == '\r' || *p == '\n';
                 p++)
                ;
            if (*p)
                fail(s, "app.toml has something after reads' closing ]: "
                     "%.40s", p);
            return;
        }
        if (m->nreads >= APP_MAX_READS) {
            fail(s, "app.toml's reads lists more than %d patterns",
                 APP_MAX_READS);
            return;
        }
        r = m->reads[m->nreads];
        if (string_at(&p, r, sizeof m->reads[0]) != 0) {
            fail(s, "app.toml's reads must be an array of quoted tag "
                 "patterns");
            return;
        }
        snprintf(subj, sizeof subj, "tag.%s", r);
        if (!rt_subject_valid(subj, 1)) {
            fail(s, "app.toml's reads pattern %s is not a tag pattern "
                 "(dot-separated names, * for one, > last for the rest)", r);
            return;
        }
        m->nreads++;
        while (*p == ' ' || *p == '\t' || *p == '\n' || *p == '\r')
            p++;
        if (*p == ',') {
            p++;
            continue;
        }
        if (*p != ']') {
            fail(s, "app.toml's reads must be an array of quoted tag "
                 "patterns");
            return;
        }
    }
}

static void top_key(scan_t *s, const char *key, const char *raw)
{
    app_manifest_t *m = s->m;
    int *seen = NULL;
    long n;

    if (!strcmp(key, "name"))
        seen = &s->has_name;
    else if (!strcmp(key, "version"))
        seen = &s->has_version;
    else if (!strcmp(key, "api"))
        seen = &s->has_api;
    else if (!strcmp(key, "memory_pages"))
        seen = &s->has_pages;
    else if (!strcmp(key, "tick_ms"))
        seen = &s->has_tick;
    else if (!strcmp(key, "reads"))
        seen = &s->has_reads;
    else if (!strcmp(key, "description"))
        seen = &s->has_desc;
    if (!seen) {
        fail(s, "app.toml has an unknown key %s", key);
        return;
    }
    if ((*seen)++) {
        fail(s, "app.toml gives %s twice", key);
        return;
    }

    if (seen == &s->has_name) {
        if (string_value(raw, m->name, sizeof m->name) != 0) {
            if (raw[0] == '"')
                fail(s, "app.toml's name is longer than %d characters",
                     APP_NAME_MAX);
            else
                fail(s, "app.toml's name must be a quoted string");
        } else if (!app_name_valid(m->name))
            fail(s, "app.toml's name %s is not an App name: 1 to %d of "
                 "letters, digits, _ @ + and -", m->name, APP_NAME_MAX);
    } else if (seen == &s->has_version) {
        if (string_value(raw, m->version, sizeof m->version) != 0 ||
            !m->version[0])
            fail(s, "app.toml's version must be a quoted string of 1 to %d "
                 "characters", APP_VERSION_MAX);
    } else if (seen == &s->has_api) {
        n = whole(raw, 0, 999999);
        if (n < 0)
            fail(s, "app.toml's api must be a whole number, and is %s", raw);
        else if (n < APP_MANIFEST_API_MIN || n > APP_MANIFEST_API_MAX)
            fail(s, "app.toml asks for api %ld, and this host reads api %d "
                 "and %d", n, APP_MANIFEST_API_MIN, APP_MANIFEST_API_MAX);
        m->api = (int)n;
    } else if (seen == &s->has_desc) {
        char d[APP_DESC_MAX + 1];
        if (string_value(raw, d, sizeof d) != 0 || !text_ok(d, 0, APP_DESC_MAX))
            fail(s, "app.toml's description must be a quoted string of at "
                 "most %d bytes", APP_DESC_MAX);
    } else if (seen == &s->has_pages) {
        n = whole(raw, 1, APP_PAGES_MAX);
        if (n < 0)
            fail(s, "app.toml's memory_pages %s is outside 1 to %d (64 KiB "
                 "pages)", raw, APP_PAGES_MAX);
        m->memory_pages = (int)n;
    } else if (seen == &s->has_tick) {
        n = whole(raw, APP_TICK_MIN_MS, APP_TICK_MAX_MS);
        if (n < 0)
            fail(s, "app.toml's tick_ms %s is outside %d to %d", raw,
                 APP_TICK_MIN_MS, APP_TICK_MAX_MS);
        m->tick_ms = (int)n;
    } else {
        if (!s->old_section)
            s->old_section = "reads";
        reads_value(s, raw);
    }
}

int app_config_key_valid(const char *k)
{
    size_t n = strlen(k);
    if (!n || n >= APP_CONFIG_KEY_MAX)
        return 0;
    for (; *k; k++)
        if (!isalnum((unsigned char)*k) && *k != '_' && *k != '-')
            return 0;
    return 1;
}

static void config_key(scan_t *s, const char *key, const char *raw)
{
    app_manifest_t *m = s->m;
    app_config_t *c;

    if (!app_config_key_valid(key)) {
        fail(s, "app.toml's [config] key %s is not a key: letters, digits, "
             "_ and -, up to %d", key, APP_CONFIG_KEY_MAX - 1);
        return;
    }
    if (app_config(m, key)) {
        fail(s, "app.toml's [config] gives %s twice", key);
        return;
    }
    if (m->nconfig >= APP_MAX_CONFIG) {
        fail(s, "app.toml's [config] has more than %d keys", APP_MAX_CONFIG);
        return;
    }
    c = &m->config[m->nconfig];
    snprintf(c->key, sizeof c->key, "%s", key);
    if (raw[0] == '"') {
        if (string_value(raw, c->value, sizeof c->value) != 0) {
            fail(s, "app.toml's [config] %s is not one quoted string of at "
                 "most %d bytes", key, APP_CONFIG_VALUE_MAX - 1);
            return;
        }
    } else {
        if (!*raw || strlen(raw) >= sizeof c->value ||
            strpbrk(raw, "[]{}\" \t,=")) {
            fail(s, "app.toml's [config] %s must be a string, a number or "
                 "true/false", key);
            return;
        }
        snprintf(c->value, sizeof c->value, "%s", raw);
    }
    m->nconfig++;
}

static int real_of(const char *raw, double *out)
{
    const char *p = raw;
    char *end;
    int digits = 0;

    if (*p == '+' || *p == '-')
        p++;
    for (; *p >= '0' && *p <= '9'; p++)
        digits++;
    if (*p == '.')
        for (p++; *p >= '0' && *p <= '9'; p++)
            digits++;
    if (!digits)
        return -1;
    if (*p == 'e' || *p == 'E') {
        p++;
        if (*p == '+' || *p == '-')
            p++;
        if (!(*p >= '0' && *p <= '9'))
            return -1;
        while (*p >= '0' && *p <= '9')
            p++;
    }
    if (*p)
        return -1;
    *out = strtod(raw, &end);
    return *end || *out - *out != 0 ? -1 : 0;
}

static void write_close(scan_t *s)
{
    app_manifest_t *m = s->m;
    app_write_t *w;

    if (s->section != 2 || s->failed)
        return;
    w = &m->writes[m->nwrites - 1];
    if (!s->w_role)
        fail(s, "app.toml's [[writes]] %d names no role", m->nwrites);
    else if (!s->w_reg)
        fail(s, "app.toml's [[writes]] %d names no register", m->nwrites);
    else if (w->has_min && w->has_max && w->min > w->max)
        fail(s, "app.toml's [[writes]] %s:%s has min %g is above its max %g",
             w->role, w->reg, w->min, w->max);
    else
        for (int i = 0; i < m->nwrites - 1; i++)
            if (!strcmp(m->writes[i].role, w->role) &&
                !strcmp(m->writes[i].reg, w->reg))
                fail(s, "app.toml lists [[writes]] %s:%s twice", w->role,
                     w->reg);
}

static void write_key(scan_t *s, const char *key, const char *raw)
{
    app_write_t *w = &s->m->writes[s->m->nwrites - 1];
    char val[128];
    long n;

#define WONCE(flag)                                                       \
    do {                                                                  \
        if (s->flag++) {                                                  \
            fail(s, "app.toml's [[writes]] gives %s twice", key);         \
            return;                                                       \
        }                                                                 \
    } while (0)
    if (!strcmp(key, "role")) {
        WONCE(w_role);
        if (string_value(raw, val, sizeof val) != 0 ||
            !app_word_valid(val, APP_ROLE_MAX, 0))
            fail(s, "app.toml's [[writes]] role %.60s is not a role: a "
                 "quoted word of up to %d characters, no spaces, dots, "
                 "quotes or : = ,", raw, APP_ROLE_MAX);
        else
            snprintf(w->role, sizeof w->role, "%.31s", val);
    } else if (!strcmp(key, "register")) {
        WONCE(w_reg);
        if (string_value(raw, val, sizeof val) != 0 ||
            !app_word_valid(val, APP_REG_MAX, 1))
            fail(s, "app.toml's [[writes]] register %.100s is not a register "
                 "name: a quoted name of up to %d characters, no spaces, "
                 "quotes or : = ,", raw, APP_REG_MAX);
        else
            snprintf(w->reg, sizeof w->reg, "%.95s", val);
    } else if (!strcmp(key, "min")) {
        WONCE(w_min);
        if (real_of(raw, &w->min) != 0)
            fail(s, "app.toml's [[writes]] min %s is not a number", raw);
        w->has_min = 1;
    } else if (!strcmp(key, "max")) {
        WONCE(w_max);
        if (real_of(raw, &w->max) != 0)
            fail(s, "app.toml's [[writes]] max %s is not a number", raw);
        w->has_max = 1;
    } else if (!strcmp(key, "min_interval_ms")) {
        WONCE(w_iv);
        n = whole(raw, 0, APP_INTERVAL_MAX_MS);
        if (n < 0)
            fail(s, "app.toml's [[writes]] min_interval_ms %s is outside 0 "
                 "to %ld", raw, APP_INTERVAL_MAX_MS);
        w->min_interval_ms = n;
    } else {
        fail(s, "app.toml's [[writes]] has an unknown key %s", key);
    }
#undef WONCE
}

static const char *table_name(int section)
{
    return section == SEC_EQUIP ? "equipment"
         : section == SEC_USES  ? "uses" : "config";
}

static const char *const *table_keys(int section)
{
    return section == SEC_EQUIP ? EQUIP_KEYS
         : section == SEC_USES  ? USE_KEYS : CONFIG_KEYS;
}

static void table_key(scan_t *s, const char *key, const char *raw)
{
    const char *const *keys = table_keys(s->section);
    int k;

    for (k = 0; k < T_KEYS && keys[k]; k++)
        if (!strcmp(keys[k], key))
            break;
    if (k == T_KEYS || !keys[k]) {
        fail(s, "app.toml's [[%s]] has an unknown key %s",
             table_name(s->section), key);
        return;
    }
    if (s->given[k]++) {
        fail(s, "app.toml's [[%s]] gives %s twice", table_name(s->section),
             key);
        return;
    }
    if (strlen(raw) > APP_CONFIG_RAW_MAX) {
        fail(s, "app.toml's [[%s]] %s is longer than %d bytes",
             table_name(s->section), key, APP_CONFIG_RAW_MAX);
        return;
    }
    snprintf(s->raw[k], sizeof s->raw[k], "%s", raw);
}

static int label_of(const char *raw, char *out, size_t outsz)
{
    return string_value(raw, out, outsz) == 0 &&
           text_ok(out, 1, APP_LABEL_MAX) ? 0 : -1;
}

static int duration_of(const char *raw, long *ms)
{
    char d[24], *u;
    long n, mult;
    size_t digits;

    if (string_value(raw, d, sizeof d) != 0)
        return -1;
    digits = strspn(d, "0123456789");
    if (!digits || digits > 9)
        return -1;
    u = d + digits;
    if (!strcmp(u, "ms"))
        mult = 1;
    else if (!strcmp(u, "s"))
        mult = 1000;
    else if (!strcmp(u, "m"))
        mult = 60000;
    else if (!strcmp(u, "h"))
        mult = 3600000;
    else
        return -1;
    *u = '\0';
    n = whole(d, 0, 999999999);
    if (n < 0 || n > APP_DURATION_MAX_MS / mult)
        return -1;
    *ms = n * mult;
    return 0;
}

static int string_array(const char *raw, char *out, size_t w, int max,
                        int (*ok)(const char *))
{
    const char *p = raw;
    int n = 0;

    if (*p != '[')
        return -1;
    for (p++;;) {
        while (*p == ' ' || *p == '\t' || *p == '\n' || *p == '\r')
            p++;
        if (*p == ']' && n) {
            for (p++; *p == ' ' || *p == '\t' || *p == '\r' || *p == '\n';
                 p++)
                ;
            return *p ? -1 : n;
        }
        if (n >= max || string_at(&p, out + (size_t)n * w, w) != 0 ||
            !ok(out + (size_t)n * w))
            return -1;
        n++;
        while (*p == ' ' || *p == '\t' || *p == '\n' || *p == '\r')
            p++;
        if (*p == ',')
            p++;
        else if (*p != ']')
            return -1;
    }
}

static int choice_ok(const char *c)
{
    return app_word_valid(c, APP_CHOICE_MAX, 0);
}

static int choice_label_ok(const char *c)
{
    return text_ok(c, 1, APP_LABEL_MAX);
}

static void equip_close(scan_t *s)
{
    app_manifest_t *m = s->m;
    char key[128], label[APP_LABEL_MAX + 2], desc[APP_DESC_MAX + 2];
    int n = m->nequipment + 1;

    if (!s->given[0]) {
        fail(s, "app.toml's [[equipment]] %d has no key", n);
        return;
    }
    if (string_value(s->raw[0], key, sizeof key) != 0 ||
        !app_word_valid(key, APP_ROLE_MAX, 0)) {
        fail(s, "app.toml's [[equipment]] key %.60s is not a key: a quoted "
             "word of up to %d characters, no spaces, dots, quotes or : = ,",
             s->raw[0], APP_ROLE_MAX);
        return;
    }
    if (!s->given[1]) {
        fail(s, "app.toml's [[equipment]] %s has no label", key);
        return;
    }
    if (label_of(s->raw[1], label, sizeof label) != 0) {
        fail(s, "app.toml's [[equipment]] %s label must be a quoted string "
             "of 1 to %d bytes", key, APP_LABEL_MAX);
        return;
    }
    if (s->given[2] && (string_value(s->raw[2], desc, sizeof desc) != 0 ||
                        !text_ok(desc, 0, APP_DESC_MAX))) {
        fail(s, "app.toml's [[equipment]] %s description must be a quoted "
             "string of at most %d bytes", key, APP_DESC_MAX);
        return;
    }
    for (int i = 0; i < m->nequipment; i++)
        if (!strcmp(m->equipment[i], key)) {
            fail(s, "app.toml lists [[equipment]] %s twice", key);
            return;
        }
    snprintf(m->equipment[m->nequipment++], sizeof m->equipment[0], "%.31s",
             key);
}

static void uses_close(scan_t *s)
{
    app_manifest_t *m = s->m;
    app_use_t *u = &m->uses[m->nuses];
    char name[128], label[APP_LABEL_MAX + 2], eq[128], acc[16];
    char unit[APP_UNIT_MAX + 2];
    long n;

    memset(u, 0, sizeof *u);
    if (!s->given[0]) {
        fail(s, "app.toml's [[uses]] %d has no name", m->nuses + 1);
        return;
    }
    if (string_value(s->raw[0], name, sizeof name) != 0 ||
        !app_word_valid(name, APP_USE_MAX, 0)) {
        fail(s, "app.toml's [[uses]] name %.60s is not a name: a quoted word "
             "of up to %d characters, no spaces, dots, quotes or : = ,",
             s->raw[0], APP_USE_MAX);
        return;
    }
    if (!s->given[1]) {
        fail(s, "app.toml's [[uses]] %s has no label", name);
        return;
    }
    if (label_of(s->raw[1], label, sizeof label) != 0) {
        fail(s, "app.toml's [[uses]] %s label must be a quoted string of 1 "
             "to %d bytes", name, APP_LABEL_MAX);
        return;
    }
    if (!s->given[2]) {
        fail(s, "app.toml's [[uses]] %s names no equipment", name);
        return;
    }
    if (string_value(s->raw[2], eq, sizeof eq) != 0 ||
        !app_word_valid(eq, APP_ROLE_MAX, 0)) {
        fail(s, "app.toml's [[uses]] %s equipment %.60s is not an equipment "
             "key", name, s->raw[2]);
        return;
    }
    if (!s->given[3]) {
        fail(s, "app.toml's [[uses]] %s has no access: \"read\" or \"write\"",
             name);
        return;
    }
    if (string_value(s->raw[3], acc, sizeof acc) != 0 ||
        (strcmp(acc, "read") && strcmp(acc, "write"))) {
        fail(s, "app.toml's [[uses]] %s access %.20s is not \"read\" or "
             "\"write\"", name, s->raw[3]);
        return;
    }
    if (s->given[4] && (string_value(s->raw[4], unit, sizeof unit) != 0 ||
                        !text_ok(unit, 1, APP_UNIT_MAX))) {
        fail(s, "app.toml's [[uses]] %s unit must be a quoted string of 1 to "
             "%d bytes", name, APP_UNIT_MAX);
        return;
    }
    if (s->given[5]) {
        if (real_of(s->raw[5], &u->min) != 0) {
            fail(s, "app.toml's [[uses]] %s min %s is not a number", name,
                 s->raw[5]);
            return;
        }
        u->has_min = 1;
    }
    if (s->given[6]) {
        if (real_of(s->raw[6], &u->max) != 0) {
            fail(s, "app.toml's [[uses]] %s max %s is not a number", name,
                 s->raw[6]);
            return;
        }
        u->has_max = 1;
    }
    if (u->has_min && u->has_max && u->min > u->max) {
        fail(s, "app.toml's [[uses]] %s has min %g above its max %g", name,
             u->min, u->max);
        return;
    }
    u->write = !strcmp(acc, "write");
    if (s->given[7]) {
        if (!u->write) {
            fail(s, "app.toml's [[uses]] %s reads, and min_interval_ms is "
                 "for a write", name);
            return;
        }
        n = whole(s->raw[7], 0, APP_INTERVAL_MAX_MS);
        if (n < 0) {
            fail(s, "app.toml's [[uses]] %s min_interval_ms %s is outside 0 "
                 "to %ld", name, s->raw[7], APP_INTERVAL_MAX_MS);
            return;
        }
        u->min_interval_ms = n;
    }
    for (int i = 0; i < m->nuses; i++)
        if (!strcmp(m->uses[i].name, name)) {
            fail(s, "app.toml lists [[uses]] %s twice", name);
            return;
        }
    snprintf(u->name, sizeof u->name, "%.31s", name);
    snprintf(u->equipment, sizeof u->equipment, "%.31s", eq);
    m->nuses++;
}

static const char *const CFG_TYPES[] = {
    NULL, "number", "choice", "switch", "text", "duration" };

static void config_close(scan_t *s)
{
    app_manifest_t *m = s->m;
    app_config_t *c = &m->config[m->nconfig];
    char key[128], label[APP_LABEL_MAX + 2], word[16];
    char unit[APP_UNIT_MAX + 2];
    char choices[APP_MAX_CHOICES][APP_CHOICE_MAX + 2];
    char labels[APP_MAX_CHOICES][APP_LABEL_MAX + 2];
    int type = 0, nch = 0;
    static const int extra[] = { 5, 6, 7, 8, 9 };
    static const char *const takes[] = {
        NULL, "unit min max", "choices labels", "", "", "min max" };

    memset(c, 0, sizeof *c);
    if (!s->given[0]) {
        fail(s, "app.toml's [[config]] %d has no key", s->n_configs);
        return;
    }
    if (string_value(s->raw[0], key, sizeof key) != 0 ||
        !app_config_key_valid(key)) {
        fail(s, "app.toml's [[config]] key %.60s is not a key: a quoted "
             "word of letters, digits, _ and -, up to %d", s->raw[0],
             APP_CONFIG_KEY_MAX - 1);
        return;
    }
    if (app_config(m, key)) {
        fail(s, "app.toml lists [[config]] %s twice", key);
        return;
    }
    if (!s->given[1]) {
        fail(s, "app.toml's [[config]] %s has no label", key);
        return;
    }
    if (label_of(s->raw[1], label, sizeof label) != 0) {
        fail(s, "app.toml's [[config]] %s label must be a quoted string of 1 "
             "to %d bytes", key, APP_LABEL_MAX);
        return;
    }
    if (!s->given[2]) {
        fail(s, "app.toml's [[config]] %s has no type", key);
        return;
    }
    if (string_value(s->raw[2], word, sizeof word) == 0)
        for (int t = 1; t <= APP_CFG_DURATION; t++)
            if (!strcmp(word, CFG_TYPES[t]))
                type = t;
    if (!type) {
        fail(s, "app.toml's [[config]] %s type %.20s is not one of number, "
             "choice, switch, text, duration", key, s->raw[2]);
        return;
    }
    if (!s->given[3]) {
        fail(s, "app.toml's [[config]] %s has no scope: \"fleet\" or "
             "\"router\"", key);
        return;
    }
    if (string_value(s->raw[3], word, sizeof word) != 0 ||
        (strcmp(word, "fleet") && strcmp(word, "router"))) {
        fail(s, "app.toml's [[config]] %s scope %.20s is not \"fleet\" or "
             "\"router\"", key, s->raw[3]);
        return;
    }
    c->router_scope = !strcmp(word, "router");
    if (!s->given[4]) {
        fail(s, "app.toml's [[config]] %s has no default", key);
        return;
    }
    for (size_t i = 0; i < sizeof extra / sizeof extra[0]; i++) {
        const char *k = CONFIG_KEYS[extra[i]];
        const char *t = takes[type];
        size_t kn = strlen(k);
        int ok = 0;
        for (const char *p = t; (p = strstr(p, k)) != NULL; p += kn)
            if ((p == t || p[-1] == ' ') && (p[kn] == ' ' || !p[kn]))
                ok = 1;
        if (s->given[extra[i]] && !ok) {
            fail(s, "app.toml's [[config]] %s is a %s, which takes no %s",
                 key, CFG_TYPES[type], k);
            return;
        }
    }
    if (type == APP_CFG_NUMBER) {
        double lo = 0, hi = 0, d;
        if (s->given[5] && (string_value(s->raw[5], unit, sizeof unit) != 0 ||
                            !text_ok(unit, 1, APP_UNIT_MAX))) {
            fail(s, "app.toml's [[config]] %s unit must be a quoted string "
                 "of 1 to %d bytes", key, APP_UNIT_MAX);
            return;
        }
        if (s->given[6] && real_of(s->raw[6], &lo) != 0) {
            fail(s, "app.toml's [[config]] %s min %s is not a number", key,
                 s->raw[6]);
            return;
        }
        if (s->given[7] && real_of(s->raw[7], &hi) != 0) {
            fail(s, "app.toml's [[config]] %s max %s is not a number", key,
                 s->raw[7]);
            return;
        }
        if (s->given[6] && s->given[7] && lo > hi) {
            fail(s, "app.toml's [[config]] %s has min %g above its max %g",
                 key, lo, hi);
            return;
        }
        if (real_of(s->raw[4], &d) != 0 ||
            strlen(s->raw[4]) >= APP_CONFIG_VALUE_MAX) {
            fail(s, "app.toml's [[config]] %s default %.40s is not a number",
                 key, s->raw[4]);
            return;
        }
        if ((s->given[6] && d < lo) || (s->given[7] && d > hi)) {
            fail(s, "app.toml's [[config]] %s default %g is outside its min "
                 "and max", key, d);
            return;
        }
        snprintf(c->value, sizeof c->value, "%.255s", s->raw[4]);
    } else if (type == APP_CFG_DURATION) {
        long lo = 0, hi = 0, d;
        if (s->given[6] && duration_of(s->raw[6], &lo) != 0) {
            fail(s, "app.toml's [[config]] %s min %s is not a duration such "
                 "as \"30s\" or \"10m\"", key, s->raw[6]);
            return;
        }
        if (s->given[7] && duration_of(s->raw[7], &hi) != 0) {
            fail(s, "app.toml's [[config]] %s max %s is not a duration such "
                 "as \"30s\" or \"10m\"", key, s->raw[7]);
            return;
        }
        if (s->given[6] && s->given[7] && lo > hi) {
            fail(s, "app.toml's [[config]] %s has min %s above its max %s",
                 key, s->raw[6], s->raw[7]);
            return;
        }
        if (duration_of(s->raw[4], &d) != 0) {
            fail(s, "app.toml's [[config]] %s default %s is not a duration "
                 "such as \"30s\" or \"10m\"", key, s->raw[4]);
            return;
        }
        if ((s->given[6] && d < lo) || (s->given[7] && d > hi)) {
            fail(s, "app.toml's [[config]] %s default %s is outside its min "
                 "and max", key, s->raw[4]);
            return;
        }
        snprintf(c->value, sizeof c->value, "%ld", d);
    } else if (type == APP_CFG_SWITCH) {
        if (strcmp(s->raw[4], "true") && strcmp(s->raw[4], "false")) {
            fail(s, "app.toml's [[config]] %s default %s is not true or "
                 "false", key, s->raw[4]);
            return;
        }
        snprintf(c->value, sizeof c->value, "%.255s", s->raw[4]);
    } else if (type == APP_CFG_TEXT) {
        if (string_value(s->raw[4], c->value, sizeof c->value) != 0) {
            fail(s, "app.toml's [[config]] %s default must be a quoted string "
                 "of at most %d bytes", key, APP_CONFIG_VALUE_MAX - 1);
            return;
        }
    } else {
        char d[APP_CHOICE_MAX + 2];
        int found = 0;
        if (!s->given[8]) {
            fail(s, "app.toml's [[config]] %s has no choices", key);
            return;
        }
        nch = string_array(s->raw[8], choices[0], sizeof choices[0],
                           APP_MAX_CHOICES, choice_ok);
        if (nch < 0) {
            fail(s, "app.toml's [[config]] %s choices must be an array of 1 "
                 "to %d quoted words of up to %d characters", key,
                 APP_MAX_CHOICES, APP_CHOICE_MAX);
            return;
        }
        for (int i = 0; i < nch; i++)
            for (int j = 0; j < i; j++)
                if (!strcmp(choices[i], choices[j])) {
                    fail(s, "app.toml's [[config]] %s lists choice %s twice",
                         key, choices[i]);
                    return;
                }
        if (s->given[9] &&
            string_array(s->raw[9], labels[0], sizeof labels[0],
                         APP_MAX_CHOICES, choice_label_ok) != nch) {
            fail(s, "app.toml's [[config]] %s labels must be an array of one "
                 "quoted label per choice", key);
            return;
        }
        if (string_value(s->raw[4], d, sizeof d) == 0)
            for (int i = 0; i < nch; i++)
                if (!strcmp(d, choices[i]))
                    found = 1;
        if (!found) {
            fail(s, "app.toml's [[config]] %s default %.40s is not one of its "
                 "choices", key, s->raw[4]);
            return;
        }
        snprintf(c->value, sizeof c->value, "%s", d);
    }
    snprintf(c->key, sizeof c->key, "%.63s", key);
    c->type = type;
    m->nconfig++;
}

static void table_close(scan_t *s)
{
    if (s->failed)
        return;
    if (s->section == SEC_WRITES)
        write_close(s);
    else if (s->section == SEC_EQUIP)
        equip_close(s);
    else if (s->section == SEC_USES)
        uses_close(s);
    else if (s->section == SEC_CONFIGS)
        config_close(s);
}

static void header(scan_t *s, char *l)
{
    int array_of = l[1] == '[';
    char *path = l + (array_of ? 2 : 1);
    char *close = strchr(path, ']');

    if (!close || (array_of && close[1] != ']')) {
        fail(s, "app.toml has an unterminated section header");
        return;
    }
    *close = '\0';
    {
        const char *rest = close + (array_of ? 2 : 1);
        while (*rest == ' ' || *rest == '\t' || *rest == '\r')
            rest++;
        if (*rest) {
            fail(s, "app.toml has something after its header %s%s%s: %.40s",
                 array_of ? "[[" : "[", trim(path), array_of ? "]]" : "]",
                 rest);
            return;
        }
    }
    path = trim(path);
    table_close(s);
    if (s->failed)
        return;
    if (array_of && (!strcmp(path, "equipment") || !strcmp(path, "uses") ||
                     !strcmp(path, "config"))) {
        int sec = !strcmp(path, "equipment") ? SEC_EQUIP
                : !strcmp(path, "uses") ? SEC_USES : SEC_CONFIGS;
        int have = sec == SEC_EQUIP ? s->m->nequipment
                 : sec == SEC_USES ? s->m->nuses : s->m->nconfig;
        int most = sec == SEC_EQUIP ? APP_MAX_ROLES
                 : sec == SEC_USES ? APP_MAX_USES : APP_MAX_CONFIG;
        if (have >= most) {
            fail(s, "app.toml lists more than %d [[%s]]", most, path);
            return;
        }
        if (!s->new_section)
            s->new_section = sec == SEC_EQUIP ? "[[equipment]]"
                           : sec == SEC_USES ? "[[uses]]" : "[[config]]";
        if (sec == SEC_CONFIGS)
            s->n_configs++;
        memset(s->given, 0, sizeof s->given);
        memset(s->raw, 0, sizeof s->raw);
        s->section = sec;
        return;
    }
    if (array_of && !strcmp(path, "writes")) {
        if (!s->old_section)
            s->old_section = "[[writes]]";
        if (s->m->nwrites >= APP_MAX_WRITES) {
            fail(s, "app.toml lists more than %d [[writes]]",
                 APP_MAX_WRITES);
            return;
        }
        memset(&s->m->writes[s->m->nwrites++], 0, sizeof s->m->writes[0]);
        s->w_role = s->w_reg = s->w_min = s->w_max = s->w_iv = 0;
        s->section = 2;
        return;
    }
    if (!array_of && !strcmp(path, "config")) {
        if (!s->old_section)
            s->old_section = "[config]";
        if (s->configs++)
            fail(s, "app.toml gives [config] twice");
        s->section = SEC_CONFIG;
        return;
    }
    fail(s, "app.toml has an unknown section %s%s%s", array_of ? "[[" : "[",
         path, array_of ? "]]" : "]");
}

int app_manifest_parse(app_manifest_t *m, const char *text, char *why,
                       size_t whysz)
{
    scan_t s;
    char line[4096];

    memset(m, 0, sizeof *m);
    m->memory_pages = APP_PAGES_DEFAULT;
    m->tick_ms = APP_TICK_DEFAULT_MS;
    memset(&s, 0, sizeof s);
    s.m = m;
    s.cursor = text ? text : "";
    s.why = why;
    s.whysz = whysz;
    if (whysz)
        why[0] = '\0';

    if (strlen(s.cursor) > APP_MANIFEST_MAX) {
        fail(&s, "app.toml is more than %d bytes", APP_MANIFEST_MAX);
        return -1;
    }
    while (!s.failed && next_line(&s, line, sizeof line)) {
        char *l = trim(line), *eq;
        if (s.cut) {
            fail(&s, "app.toml has a line longer than %d bytes",
                 (int)sizeof line - 1);
            break;
        }
        if (!*l)
            continue;
        if (*l == '[') {
            header(&s, l);
            continue;
        }
        eq = strchr(l, '=');
        if (!eq) {
            fail(&s, "app.toml has a line that is not key = value: %.40s", l);
            break;
        }
        *eq = '\0';
        if (s.section == SEC_CONFIG)
            config_key(&s, trim(l), trim(eq + 1));
        else if (s.section == SEC_WRITES)
            write_key(&s, trim(l), trim(eq + 1));
        else if (s.section == SEC_TOP)
            top_key(&s, trim(l), trim(eq + 1));
        else
            table_key(&s, trim(l), trim(eq + 1));
    }
    table_close(&s);
    if (!s.failed) {
        if (!s.has_name)
            fail(&s, "app.toml has no name");
        else if (!s.has_version)
            fail(&s, "app.toml has no version");
        else if (!s.has_api)
            fail(&s, "app.toml has no api");
        else if (m->api == 1 && s.new_section)
            fail(&s, "app.toml's %s needs api 2, and it says api 1",
                 s.new_section);
        else if (m->api == 2 && s.old_section)
            fail(&s, "app.toml says api 2, which has no %s: name what the "
                 "App uses in [[uses]] and its settings in [[config]]",
                 s.old_section);
        else
            for (int i = 0; i < m->nuses && !s.failed; i++) {
                int found = 0;
                for (int k = 0; k < m->nequipment; k++)
                    if (!strcmp(m->equipment[k], m->uses[i].equipment))
                        found = 1;
                if (!found)
                    fail(&s, "app.toml's [[uses]] %s is on equipment %s, "
                         "which no [[equipment]] declares", m->uses[i].name,
                         m->uses[i].equipment);
            }
    }
    return s.failed ? -1 : 0;
}

FILE *app_fopen_regular(const char *path)
{
    struct stat st;
    FILE *f;
    int fd = open(path, O_RDONLY | O_NONBLOCK);

    if (fd < 0)
        return NULL;
    if (fstat(fd, &st) != 0 || !S_ISREG(st.st_mode) ||
        !(f = fdopen(fd, "rb"))) {
        close(fd);
        return NULL;
    }
    return f;
}

int app_manifest_load(app_manifest_t *m, const char *path, char *why,
                      size_t whysz)
{
    FILE *f = app_fopen_regular(path);
    char *buf;
    size_t n;
    int r;

    memset(m, 0, sizeof *m);
    if (!f) {
        snprintf(why, whysz, "cannot read %s", path);
        return -1;
    }
    buf = malloc(APP_MANIFEST_MAX + 2);
    if (!buf) {
        fclose(f);
        snprintf(why, whysz, "no memory to read %s", path);
        return -1;
    }
    n = fread(buf, 1, APP_MANIFEST_MAX + 1, f);
    if (ferror(f)) {
        fclose(f);
        free(buf);
        snprintf(why, whysz, "cannot read %s whole", path);
        return -1;
    }
    fclose(f);
    buf[n] = '\0';
    if (memchr(buf, '\0', n)) {
        snprintf(why, whysz, "%s is not text", path);
        free(buf);
        return -1;
    }
    r = app_manifest_parse(m, buf, why, whysz);
    free(buf);
    return r;
}

int app_word_valid(const char *s, size_t max, int dots)
{
    size_t n = strlen(s);
    if (!n || n > max)
        return 0;
    for (; *s; s++) {
        unsigned char c = (unsigned char)*s;
        if (c <= ' ' || c >= 0x7f || strchr("\"':=,*>[]{}#\\", c) ||
            (c == '.' && !dots))
            return 0;
    }
    return 1;
}

int app_name_valid(const char *s)
{
    size_t n = strlen(s);
    if (!n || n > APP_NAME_MAX)
        return 0;
    for (; *s; s++)
        if (!isalnum((unsigned char)*s) && !strchr("_@+-", *s))
            return 0;
    return 1;
}

static size_t token(const char **pp, const char **tok)
{
    const char *p = *pp, *dot = strchr(p, '.');
    size_t n = dot ? (size_t)(dot - p) : strlen(p);
    *tok = p;
    *pp = dot ? dot + 1 : p + n;
    return n;
}

int app_pattern_covers(const char *outer, const char *inner)
{
    const char *o = outer, *i = inner;

    for (;;) {
        const char *ot, *it;
        size_t on, in;
        int o_end = !*o, i_end = !*i;

        if (o_end || i_end)
            return o_end && i_end;
        on = token(&o, &ot);
        in = token(&i, &it);
        if (on == 1 && *ot == '>')
            return 1;
        if (in == 1 && *it == '>')
            return 0;
        if (on == 1 && *ot == '*')
            continue;
        if (in == 1 && *it == '*')
            return 0;
        if (on != in || memcmp(ot, it, on) != 0)
            return 0;
    }
}

int app_may_read(const app_manifest_t *m, const char *name)
{
    char subj[RT_TAG_NAME_MAX + 8];

    if (!*name || strlen(name) > RT_TAG_NAME_MAX)
        return 0;
    snprintf(subj, sizeof subj, "tag.%s", name);
    if (!rt_subject_valid(subj, 1))
        return 0;
    for (int k = 0; k < m->nreads; k++)
        if (app_pattern_covers(m->reads[k], name))
            return 1;
    return 0;
}

int app_may_publish(const app_manifest_t *m, const char *name)
{
    char subj[RT_TAG_NAME_MAX + 8];
    size_t pn = strlen(m->name);

    if (!pn || strlen(name) > RT_TAG_NAME_MAX)
        return 0;
    snprintf(subj, sizeof subj, "tag.%s", name);
    if (!rt_subject_valid(subj, 0))
        return 0;
    return !strncmp(name, "app.", 4) && !strncmp(name + 4, m->name, pn) &&
           name[4 + pn] == '.' && name[5 + pn] != '\0';
}

const app_use_t *app_use(const app_manifest_t *m, const char *name)
{
    for (int k = 0; k < m->nuses; k++)
        if (!strcmp(m->uses[k].name, name))
            return &m->uses[k];
    return NULL;
}

const char *app_config(const app_manifest_t *m, const char *key)
{
    for (int k = 0; k < m->nconfig; k++)
        if (!strcmp(m->config[k].key, key))
            return m->config[k].value;
    return NULL;
}
