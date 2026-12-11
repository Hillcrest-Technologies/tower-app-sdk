/* tank-alarm: the second sample App. It watches one tank's level and
 * raises a high and a low alarm at thresholds its app.toml sets - the
 * sample that shows app.toml api 2: a value read by its meaning, three
 * settings Tower draws as a form, checked here, and an alarm that does not
 * chatter.
 *
 *   app.toml:  api 2, [[equipment]] tank, [[uses]] level (read, on tank),
 *              [[config]] high = 90, low = 10, deadband = 2 (numbers)
 *   reads      level                  the [[uses]] name; each router maps
 *                                     it to its own tank sensor's tag. The
 *                                     level is in whatever unit the
 *                                     thresholds are written in
 *   publishes  app.tank-alarm.high    1 at or above high, 0 once below
 *                                     high - deadband
 *              app.tank-alarm.low     1 at or below low, 0 once above
 *                                     low + deadband
 *
 * Both alarms go out with quality bad while the level is not a good number
 * (no reading, stale, a string), and while the settings make no sense
 * (high not above low, a negative deadband) - an alarm that cannot be
 * judged must not read as "no alarm".
 *
 * Build it with `tower-app build` in this directory, or with
 * agent-c/apps-sdk/build.sh, which builds the committed tank-alarm.wasm
 * with the same flags.
 */
#include "tower.h"

static double high = 90.0, low = 10.0, deadband = 2.0;
static int settings_ok = 1;
static int high_on, low_on;

/* A [config] number. Missing: the default stays. There and not a number -
 * empty, text, or more than the buffer - refuses the settings, so both
 * alarms go out bad: a default standing in for a setting somebody wrote
 * would judge the tank by a threshold nobody chose (MR !573 review #3).
 * The buffer is 256 because a [config] value is at most 255 bytes, so a
 * value app.toml can hold is always read whole. */
static void setting(const char *key, double *out)
{
    char buf[256];
    int n = config_get(key, tower_strlen(key), buf, (int)sizeof buf);
    double v;

    if (n == TOWER_E_NONE)
        return;
    v = n > 0 && n < (int)sizeof buf ? tower_strtod(buf, n) : __builtin_nan("");
    if (v == v)
        *out = v;
    else
        settings_ok = 0;
}

TOWER_EXPORT(app_init) void app_init(void)
{
    setting("high", &high);
    setting("low", &low);
    setting("deadband", &deadband);
    if (!(high > low) || deadband < 0)
        settings_ok = 0;
    if (settings_ok)
        TOWER_LOG(TOWER_INFO, "watching the level");
    else
        TOWER_LOG(TOWER_ERROR, "settings refused: high must be above low, "
                               "deadband at least 0, all numbers");
}

static void publish_bad(void)
{
    TAG_PUBLISH("app.tank-alarm.high", 0.0, TOWER_BAD);
    TAG_PUBLISH("app.tank-alarm.low", 0.0, TOWER_BAD);
}

TOWER_EXPORT(app_tick) void app_tick(void)
{
    double level;
    /* TOWER_E_NONE until this router maps level to a tag: not a reading,
     * so both alarms go out bad below. */
    int q = TAG_GET("level", &level);

    if (!settings_ok || q != TOWER_GOOD || level != level) {
        publish_bad();
        return;
    }
    /* On at the threshold, off only past the deadband: a level resting on
     * the line must not flip the alarm every tick. */
    if (level >= high)
        high_on = 1;
    else if (level < high - deadband)
        high_on = 0;
    if (level <= low)
        low_on = 1;
    else if (level > low + deadband)
        low_on = 0;
    TAG_PUBLISH("app.tank-alarm.high", high_on ? 1.0 : 0.0, TOWER_GOOD);
    TAG_PUBLISH("app.tank-alarm.low", low_on ? 1.0 : 0.0, TOWER_GOOD);
}
