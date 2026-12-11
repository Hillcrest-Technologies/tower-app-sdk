/* {{name}}: a Tower App. It publishes how long it has run, and logs a line
 * every log_every ([[config]] in app.toml, a duration) - the smallest App that
 * takes a setting and publishes a value. Replace it with yours.
 *
 *   publishes  app.{{name}}.uptime_s   seconds since app_init
 *
 * tower.h is the whole host API: an App links no libc, opens no file or
 * socket, and imports nothing but these functions.
 */
#include "tower.h"

static long long started;
static long long every_ms = 60000;
static long long last_log;

TOWER_EXPORT(app_init) void app_init(void)
{
    /* 256: a setting's value is at most 255 bytes, so it is read whole. A
     * duration setting arrives in whole milliseconds. */
    char buf[256];
    int n = config_get("log_every", 9, buf, (int)sizeof buf);
    if (n != TOWER_E_NONE) {
        /* There: whole milliseconds from 1 s to a day, or said in the log -
         * never quietly replaced by the default. */
        double v = n > 0 && n < (int)sizeof buf ? tower_strtod(buf, n)
                                                : __builtin_nan("");
        if (v == v && v >= 1000 && v <= 86400000)
            every_ms = (long long)v;
        else
            TOWER_LOG(TOWER_ERROR, "log_every is not a duration from 1 s to a "
                                   "day; logging every 60 s");
    }
    started = now_ms();
    last_log = started;
    TOWER_LOG(TOWER_INFO, "started");
}

TOWER_EXPORT(app_tick) void app_tick(void)
{
    long long now = now_ms();
    TAG_PUBLISH("app.{{name}}.uptime_s", (double)(now - started) / 1000.0,
                TOWER_GOOD);
    if (now - last_log >= every_ms) {
        last_log = now;
        TOWER_LOG(TOWER_INFO, "still running");
    }
}
