/* pump-guard: the sample App. It watches one pump's frequency and raises
 * an alarm tag when it runs above the limit its app.toml sets - the
 * smallest App that reads a field tag, takes a setting and publishes a
 * result, which is what an App author copies first.
 *
 *   app.toml:  name = "pump-guard", reads = ["pump1.>"],
 *              [config] limit = 55.0
 *   reads      pump1.freq
 *   publishes  app.pump-guard.alarm   1 above the limit, 0 below, bad
 *                                     when the frequency is not good
 *              app.pump-guard.margin  limit - frequency, Hz
 */
#include "../tower.h"

static double limit = 55.0;
static char seen[64];

TOWER_EXPORT(app_init) void app_init(void)
{
    char buf[32];
    int n = config_get("limit", 5, buf, (int)sizeof buf);
    if (n > 0 && n < (int)sizeof buf) {
        double v = tower_atof(buf, n);
        if (v == v)
            limit = v;
    }
    /* app_on_tag on every new frequency, as well as the tick's look. */
    tag_subscribe("pump1.freq", 10, seen, (int)sizeof seen);
    TOWER_LOG(TOWER_INFO, "watching pump1.freq");
}

static void judge(double hz, int q)
{
    /* A null frequency (NaN here) is no reading: it must not clear the
     * alarm as "not above the limit" would. */
    if (q != TOWER_GOOD || hz != hz) {
        TAG_PUBLISH("app.pump-guard.alarm", 0.0, TOWER_BAD);
        return;
    }
    TAG_PUBLISH("app.pump-guard.alarm", hz > limit ? 1.0 : 0.0, TOWER_GOOD);
    TAG_PUBLISH("app.pump-guard.margin", limit - hz, TOWER_GOOD);
}

TOWER_EXPORT(app_tick) void app_tick(void)
{
    double hz;
    int q = TAG_GET("pump1.freq", &hz);
    if (q >= 0)
        judge(hz, q);
    else if (q == TOWER_E_NOT_NUMBER)
        /* A frequency that is not a number is no reading either: the
         * alarm goes bad rather than keep the last good answer. */
        judge(0.0, TOWER_BAD);
}

TOWER_EXPORT(app_on_tag) void app_on_tag(int handle, int name_len, double v,
                                         int q)
{
    (void)handle;
    (void)name_len;
    judge(v, q);
}
