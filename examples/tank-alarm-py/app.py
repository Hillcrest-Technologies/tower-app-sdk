# tank-alarm-py: tank-alarm (../tank-alarm, in C) in Python, the SDK's
# Python sample. It watches one tank's level and raises a high and a low
# alarm at thresholds its app.toml sets: a value read by its meaning, three
# settings Tower draws as a form, checked here, and an alarm that does not
# chatter.
#
#   reads      level                     the [[uses]] name; each router maps
#                                        it to its own tank sensor's tag
#   publishes  app.tank-alarm-py.high    1 at or above high, 0 once below
#                                        high - deadband
#              app.tank-alarm-py.low     1 at or below low, 0 once above
#                                        low + deadband
#
# Both alarms go out with quality BAD while the level is not a good number
# (no reading, stale, a null) and while the settings make no sense (high not
# above low, a negative deadband): an alarm that cannot be judged must not
# read as "no alarm".
import tower


def setting(key, default):
    """A [[config]] number: the default when Tower set none, None when it
    set one that is not a number - a default standing in for a setting
    somebody wrote would judge the tank by a threshold nobody chose."""
    text = tower.config_get(key)
    if text is None:
        return default
    try:
        return float(text)
    except ValueError:
        return None


high = setting("high", 90.0)
low = setting("low", 10.0)
deadband = setting("deadband", 2.0)
settings_ok = None not in (high, low, deadband) and high > low and deadband >= 0
high_on = False
low_on = False

if settings_ok:
    tower.log("watching the level")
else:
    tower.log("settings refused: high must be above low, deadband at least 0, all numbers", tower.ERROR)


def publish(high_value, low_value, quality):
    tower.tag_publish("app.tank-alarm-py.high", high_value, quality)
    tower.tag_publish("app.tank-alarm-py.low", low_value, quality)


def tick():
    global high_on, low_on
    # None until this router maps level to a tag; tag_read also says a
    # stale reading is stale, and raises TypeError on one that is text -
    # which must read as BAD, as in the C sample, never leave the last
    # alarm standing.
    try:
        reading = tower.tag_read("level")
    except TypeError:
        reading = None
    if not settings_ok or reading is None or reading[0] is None or reading[1] != tower.GOOD:
        publish(0, 0, tower.BAD)
        return
    level = reading[0]
    # On at the threshold, off only past the deadband: a level resting on
    # the line must not flip the alarm every tick.
    if level >= high:
        high_on = True
    elif level < high - deadband:
        high_on = False
    if level <= low:
        low_on = True
    elif level > low + deadband:
        low_on = False
    publish(1 if high_on else 0, 1 if low_on else 0, tower.GOOD)
