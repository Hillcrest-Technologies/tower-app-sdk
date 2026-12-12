# {{name}}: a Tower App. It publishes how long it has run, and logs a line
# every log_every ([[config]] in app.toml, a duration) - the smallest App that
# takes a setting and publishes a value. Replace it with yours.
#
#   publishes  app.{{name}}.uptime_s   seconds since the App started
#
# The tower module is the whole host API: an App opens no file or socket,
# and the router checks every call against app.toml. The top level runs
# once when the App starts; tick() runs every tick_ms.
import tower

every_ms = 60000
setting = tower.config_get("log_every")
if setting is not None:
    # Whole milliseconds from 1 s to a day, or said in the log - never
    # quietly replaced by the default.
    try:
        every_ms = int(setting)
        if not 1000 <= every_ms <= 86400000:
            raise ValueError
    except ValueError:
        every_ms = 60000
        tower.log("log_every is not a duration from 1 s to a day; logging every 60 s", tower.ERROR)

started = tower.now_ms()
last_log = started
tower.log("started")


def tick():
    global last_log
    now = tower.now_ms()
    tower.tag_publish("app.{{name}}.uptime_s", (now - started) / 1000)
    if now - last_log >= every_ms:
        last_log = now
        tower.log("still running")
