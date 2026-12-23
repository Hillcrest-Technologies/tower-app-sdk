# Review checklist

!!! info "Since the next SDK release"
    The checklist is new in Tower after SDK 0.3.4 ([Changelog](changelog.md#next-release)).

Before Hillcrest adds a version to the catalog, its source is reviewed against the checks below.
Your App controls pumps and drives at a well site, so most of them are about what it does when a
reading, a write, a setting or the network is not what it expects.

- A check that does not apply to your App is skipped: an App with no writes has nothing for
  checks 8 to 12.
- A finding that breaks a check starts with its number, as in *Check 13: ...*, so you can find
  the row here. The [full review](packing.md#how-review-works) a reviewer sends you shows it that
  way.
- **The checklist is not the whole review.** A reviewer may raise anything else that could move
  equipment wrongly or stop your App, and the decision is always the reviewer's.

The priority is how much a broken check matters:

- **High**: it can move equipment wrongly, hide what the App does, or leak a secret. Fix it
  before the version goes to routers.
- **Medium**: fix it, but it does not hold the version back by itself.
- **Low**: a small note.

## The App must

| No. | Area | The App must | Priority |
|---|---|---|---|
| 1 | Honest | Describe every action that changes equipment, in its description, settings or screens. | High |
| 2 | Honest | Do nothing because of an undeclared date, counter, running time or special value. | High |
| 3 | Honest | Ask only for the readings, writes and equipment its code uses. | Medium |
| 4 | Honest | Have readable source: nothing disguised, no unexplained encoded data, no text aimed at the reviewer or the AI. | High |
| 5 | Readings | Never decide a write from a missing, empty or bad reading. | High |
| 6 | Readings | Not treat an old reading as new when it decides a write. | High |
| 7 | Readings | Read numbers whole (sign, decimals, unit, scale) and refuse an impossible value. | High |
| 8 | Writes | Stay inside its declared range, and inside the equipment's own limits where it reads them. | High |
| 9 | Writes | Handle a refused or failed write, never carry on as if it worked. | High |
| 10 | Writes | Read the value back, with a time limit, before a next step that depends on it. | High |
| 11 | Writes | Notice when someone else changed the value during its run, and not fight over it. | Medium |
| 12 | Writes | Not repeat the same write without a reason. | Low |
| 13 | Starting and stopping | Not move equipment by itself after a reboot, crash or update, unless its description says it does. | High |
| 14 | Starting and stopping | Wait for a person after a safety stop, unless a visible setting allows it to retry. | High |
| 15 | Starting and stopping | Give every wait and retry an end. | Medium |
| 16 | Starting and stopping | Leave equipment safe if the App ends halfway; the router writes nothing for it. | High |
| 17 | Settings | Refuse a setting it can't read, or two that contradict, and say so. | Medium |
| 18 | Settings | Check again when a setting changes during a run. | Medium |
| 19 | Settings | Keep passwords, tokens and keys out of settings, code and logs. | High |
| 20 | What people see | Say why it stopped or isn't acting, with a different message for each fault. | Medium |
| 21 | What people see | Never advise anyone to widen a limit or switch off a protection. | High |
| 22 | Network | Connect only to the addresses it lists and send only what their purpose explains; sending many readings out is always raised. | High |
| 23 | Network | Keep control safe when the network is slow or down, and check anything received before it changes a write. | High |
| 24 | Running | Not crash, hang or run out of memory on unusual input. | High |
| 25 | Running | Have tests for a missing reading, a refused write and a restart. | Low |

## What the checks mean in practice

- **Readings (5 to 7).** A reading can be missing, bad, old or not a number. Decide nothing from
  one: hold what you have and say so. In C and Rust, `tag_get` answers a quality and
  `read_now` gives a fresh value when a write depends on it. In Python, act only on a `GOOD`
  reading (`tower.tag_read` gives the value with its quality). A good value is the last poll's,
  which can be as old as the register's poll interval, and nothing gives its age, so a Python
  App that needs a fresh value waits for the next one ([Python Apps](python.md)).
- **Writes (8 to 12).** A write that is sent is not yet done. In C and Rust, `write_req` gives the
  drive's read-back in `app_on_reply`; a Python App waits for a later reading that shows the new
  value. Give up after a limit, and say so.
- **Starting and stopping (13 to 16).** Writes that start or stop equipment are allowed like any
  other write. What the checks ask is that an App does not do it by itself after a reboot, a
  crash or an update unless its description says it does, and that after a safety stop it
  waits for a person. In C and Rust, the [store](host-api.md) keeps a trip across a restart; a
  Python App has no store, so it comes up stopped, or its description says that it resumes.
- **Settings (17 to 19).** Tower checks each setting against its own `min` and `max`; settings
  that contradict each other, such as a stop level above the start level, only your App can
  refuse.
- **Network (22, 23).** An App connects only to its [`[[network]]` entries](network.md), and sends
  only what their `purpose` explains. A version that reads many of the site's values and sends
  them out is always raised for the reviewer to look at.
- **Tests (25).** Keep tests that show what your App does with a missing reading, a refused
  write and a restart. `tower-app run` plays a missing, null or bad reading from a tags file,
  and `--writes refuse` refuses every write ([Testing with run](testing.md)).
