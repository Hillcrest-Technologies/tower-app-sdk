//! `tower-app run`, end to end: the samples' committed modules under the
//! router's own bus and App host (edge-runtime, edge-runtime-apps), fed a
//! tags file, read back from what run prints.
//!
//! The host binaries are agent-c/build.sh's (`runtime`, `apps`), found in
//! $TOWER_RUNTIME_DIR or agent-c/dist. Without them these tests SKIP, saying
//! so - unless TOWER_APP_TEST_REQUIRE names "run", and then they fail (CI
//! builds them first and names it). They need no wasi-sdk: each runs a
//! committed module with --no-build, which run still holds to the host's
//! module checks.
//!
//! Every App's tick_ms is cut to 100 in its scratch copy, so a run is a
//! second or two. Rows are held two ticks (--hold 2) unless a case says,
//! so every value is one the App surely reads (run.rs, BOUNDARY), and the
//! assertions are on the summary's folded sequences: what the App said,
//! in order, not how many ticks it said it for.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_tower-app");

fn sdk() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The router's test cases the CLI is held to: agent-c/tests/apps in Tower,
/// router/tests/apps in the SDK's mirror (tools/sdk-mirror/export.sh).
fn shared() -> PathBuf {
    let mirror = sdk().join("router/tests/apps");
    if mirror.is_dir() {
        mirror
    } else {
        sdk().join("../tests/apps")
    }
}

fn runtime_dir() -> Option<PathBuf> {
    let d = std::env::var_os("TOWER_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| sdk().join("../dist"));
    let has = |n: &[&str]| n.iter().any(|f| d.join(f).is_file());
    if has(&["edge-runtime", "edge-runtime-host"]) && has(&["edge-runtime-apps", "edge-runtime-apps-host"]) {
        Some(d)
    } else {
        None
    }
}

fn have_host() -> Option<PathBuf> {
    let d = runtime_dir();
    if d.is_none() {
        let req = std::env::var("TOWER_APP_TEST_REQUIRE").unwrap_or_default();
        if req.split(',').any(|k| k.trim() == "run") {
            panic!("TOWER_APP_TEST_REQUIRE names run and there is no edge-runtime/edge-runtime-apps (bash agent-c/build.sh runtime apps)");
        }
        eprintln!("SKIPPED: no edge-runtime and edge-runtime-apps here (bash agent-c/build.sh runtime apps, or TOWER_RUNTIME_DIR)");
    }
    if !cfg!(target_os = "linux") {
        eprintln!("SKIPPED: the App host runs on Linux only");
        return None;
    }
    d
}

/// A scratch project: `toml` as app.toml with tick_ms 100, `wasm` as
/// build/app.wasm, and run/ files as given.
fn project(name: &str, toml: &str, wasm: &Path, run_files: &[(&str, &str)]) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tower-app-run-test-{}-{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("build")).unwrap();
    fs::create_dir_all(d.join("run")).unwrap();
    let toml = if toml.contains("tick_ms") {
        toml.lines().map(|l| if l.starts_with("tick_ms") { "tick_ms = 100" } else { l }).collect::<Vec<_>>().join("\n") + "\n"
    } else {
        toml.replacen("api = 1\n", "api = 1\ntick_ms = 100\n", 1)
    };
    fs::write(d.join("app.toml"), toml).unwrap();
    fs::copy(wasm, d.join("build/app.wasm")).unwrap();
    for (f, body) in run_files {
        fs::write(d.join("run").join(f), body).unwrap();
    }
    d
}

fn run(dir: &Path, rt: &Path, args: &[&str]) -> Output {
    Command::new(BIN)
        .current_dir(dir)
        .env("TOWER_RUNTIME_DIR", rt)
        .arg("run")
        .args(args)
        .output()
        .expect("tower-app runs")
}

fn says(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

/// The summary's folded values for `tag`.
fn folded(out: &str, tag: &str) -> String {
    out.lines()
        .find_map(|l| l.strip_prefix(&format!("  {} ", tag)))
        .map(|v| v.trim().to_string())
        .unwrap_or_else(|| panic!("no {} in the summary:\n{}", tag, out))
}

/// tank-alarm is api 2: it reads its `level` use, which a router maps from
/// its own equipment. Here the equipment `tank1` and its register `level`,
/// so the use reads the tag `tank1.level` the tags files feed (S3: a use's
/// tag is `<equipment key>.<register>`). `extra` is more lines of the
/// [[app]] section - Tower's config values, say.
fn tank_grants(extra: &str) -> String {
    format!(
        "[[app]]\nname = \"tank-alarm\"\nversion = \"2.0.0\"\nroles = [\"tank=tank1\"]\nuses = [\"level:level:::\"]\n{}",
        extra
    )
}

#[test]
fn tank_alarm_alarms_with_its_deadband() {
    let Some(rt) = have_host() else { return };
    let ex = sdk().join("examples/tank-alarm");
    // 89 is inside high's deadband (90 - 2) and 11 inside low's (10 + 2):
    // an alarm that cleared there would read 0, 1, 0, 1, 0.
    let d = project(
        "tank",
        &fs::read_to_string(ex.join("app.toml")).unwrap(),
        &ex.join("tank-alarm.wasm"),
        &[
            ("tags.csv", "# the level, one row per two ticks\ntank1.level\n50\n95\n89\n95\n87\n50\n5\n11\n5\n13\n"),
            ("grants.conf", tank_grants("").as_str()),
        ],
    );
    let o = run(&d, &rt, &["--no-build", "--hold", "2"]);
    let out = says(&o);
    assert_eq!(o.status.code(), Some(0), "{}", out);
    assert_eq!(folded(&out, "app.tank-alarm.high"), "0, 1, 0", "{}", out);
    assert_eq!(folded(&out, "app.tank-alarm.low"), "0, 1, 0", "{}", out);
    assert!(out.contains("rows played: 10 of 10"), "{}", out);
    assert!(out.contains("log      info: watching the level"), "{}", out);
}

/// The Python sample is tank-alarm, and alarms as the C one does: the same
/// level, the same deadband, the same sequences, and both alarms BAD on a
/// reading that is text (review of !751, item 1) - under the engine every
/// router from edge-runtime 1.1~beta.1 runs, with MicroPython inside the
/// committed module.
#[test]
fn tank_alarm_py_alarms_as_the_c_one_does() {
    let Some(rt) = have_host() else { return };
    let ex = sdk().join("examples/tank-alarm-py");
    let d = project(
        "tank-py",
        &fs::read_to_string(ex.join("app.toml")).unwrap(),
        &ex.join("tank-alarm-py.wasm"),
        &[
            ("tags.csv", "tank1.level
50
95
89
95
87
50
5
11
5
13
n/a
"),
            ("grants.conf", "[[app]]
name = \"tank-alarm-py\"
version = \"1.0.0\"
roles = [\"tank=tank1\"]
uses = [\"level:level:::\"]
"),
        ],
    );
    let o = run(&d, &rt, &["--no-build", "--hold", "2"]);
    let out = says(&o);
    assert_eq!(o.status.code(), Some(0), "{}", out);
    assert_eq!(folded(&out, "app.tank-alarm-py.high"), "0, 1, 0, 0 (bad)", "{}", out);
    assert_eq!(folded(&out, "app.tank-alarm-py.low"), "0, 1, 0, 0 (bad)", "{}", out);
    assert!(out.contains("rows played: 11 of 11"), "{}", out);
    assert!(out.contains("log      info: watching the level"), "{}", out);
}

/// A Python App's collector runs only between calls (python/tower_py.c,
/// THE COLLECTOR): an App that makes more garbage than its heap over a few
/// ticks keeps running, a tick that wants more than the heap gets
/// MemoryError and the next tick runs, and an exception out of tick() is
/// logged with its line and does not end the App. Built from source, so it
/// needs the Python toolchain as well as the host.
#[test]
fn a_python_app_outlives_its_garbage_a_memory_error_and_an_exception() {
    let Some(rt) = have_host() else { return };
    let p = std::env::var_os("TOWER_PY").map(PathBuf::from).unwrap_or_else(|| "/opt/tower-py".into());
    if !p.join("lib/libtowerpy.a").is_file() {
        if std::env::var("TOWER_APP_TEST_REQUIRE").unwrap_or_default().split(',').any(|k| k.trim() == "python") {
            panic!("TOWER_APP_TEST_REQUIRE names python and there is no TOWER_PY");
        }
        eprintln!("SKIPPED: no Tower MicroPython here (TOWER_PY)");
        return;
    }
    let d = std::env::temp_dir().join(format!("tower-app-run-test-{}-pygc", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("app.toml"), "name = \"gc\"
version = \"0.1.0\"
api = 2
memory_pages = 8
tick_ms = 100
").unwrap();
    // About 200 KiB of garbage a tick against a 384 KiB heap; tick 4 asks
    // for 400 MB; tick 6 raises.
    fs::write(
        d.join("app.py"),
        "import tower
n = 0
keep = [1, 2, 3]

def tick():
    global n
    n += 1
    junk = [bytearray(1024) for _ in range(200)]
    if n == 4:
        hog = [bytearray(4096) for _ in range(100000)]
    if n == 6:
        raise ValueError('planned at tick 6')
    tower.tag_publish('app.gc.n', n)
    tower.tag_publish('app.gc.keep', sum(keep) + len(junk))
",
    )
    .unwrap();
    let o = run(&d, &rt, &["--ticks", "12"]);
    let out = says(&o);
    assert_eq!(o.status.code(), Some(0), "{}", out);
    // 4 (MemoryError) and 6 (raised) published nothing, and every tick
    // after them did. How many ticks a 12-tick run ends on varies by one
    // (12 or 13 seen), so the sequence is held up to 10.
    let n = folded(&out, "app.gc.n");
    assert!(n.starts_with("1, 2, 3, 5, 7, 8, 9, 10"), "{}", out);
    assert_eq!(folded(&out, "app.gc.keep"), "206", "{}", out);
    // MicroPython's message and traceback for a MemoryError are allocated
    // too; when the heap has no room left even for them it raises its
    // static MemoryError bare ("MemoryError: "), which a heap 4 KiB smaller
    // (the bytecode's share, review of !751) does here. Either is the call
    // ending, which is what this holds.
    assert!(out.contains("log      error: MemoryError:"), "{}", out);
    assert!(out.contains("log      error:   File \"app.py\", line 12, in tick"), "{}", out);
    assert!(out.contains("log      error: ValueError: planned at tick 6"), "{}", out);
}

/// tower.write_use and the refusals as exceptions, under the real host: a
/// value outside the router's range raises ValueError, a mapped write use
/// is then sent (True), a second inside its min_interval_ms is paced
/// (False), a use mapped to nothing raises ValueError, and so does a
/// tag_read of a name the App never declared. Built from source, so it needs the
/// Python toolchain as well as the host.
#[test]
fn a_python_app_writes_a_use_and_gets_refusals_as_exceptions() {
    let Some(rt) = have_host() else { return };
    let p = std::env::var_os("TOWER_PY").map(PathBuf::from).unwrap_or_else(|| "/opt/tower-py".into());
    if !p.join("lib/libtowerpy.a").is_file() {
        if std::env::var("TOWER_APP_TEST_REQUIRE").unwrap_or_default().split(',').any(|k| k.trim() == "python") {
            panic!("TOWER_APP_TEST_REQUIRE names python and there is no TOWER_PY");
        }
        eprintln!("SKIPPED: no Tower MicroPython here (TOWER_PY)");
        return;
    }
    let d = std::env::temp_dir().join(format!("tower-app-run-test-{}-pywu", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("run")).unwrap();
    fs::write(
        d.join("app.toml"),
        "name = \"pywu\"\nversion = \"0.1.0\"\napi = 2\nmemory_pages = 8\ntick_ms = 100\n\
         [[equipment]]\nkey = \"drive\"\nlabel = \"Drive\"\n\
         [[uses]]\nname = \"speed_set\"\nlabel = \"Speed\"\nequipment = \"drive\"\naccess = \"write\"\nmin = 30\nmax = 60\nmin_interval_ms = 60000\n\
         [[uses]]\nname = \"spare_set\"\nlabel = \"Spare\"\nequipment = \"drive\"\naccess = \"write\"\n",
    )
    .unwrap();
    // 1 for True, 0 for False, and the exception's class otherwise.
    fs::write(
        d.join("app.py"),
        "import tower\n\
         n = 0\n\n\
         def rc(f):\n    try:\n        return 1 if f() else 0\n    except ValueError:\n        return 20\n    except TypeError:\n        return 30\n    except RuntimeError:\n        return 40\n\n\
         def tick():\n    global n\n    n += 1\n    if n != 1:\n        return\n\
         \x20   tower.tag_publish('app.pywu.range', rc(lambda: tower.write_use('speed_set', 58)))\n\
         \x20   tower.tag_publish('app.pywu.sent', rc(lambda: tower.write_use('speed_set', 45)))\n\
         \x20   tower.tag_publish('app.pywu.again', rc(lambda: tower.write_use('speed_set', 46)))\n\
         \x20   tower.tag_publish('app.pywu.unmapped', rc(lambda: tower.write_use('spare_set', 1)))\n\
         \x20   tower.tag_publish('app.pywu.undeclared', rc(lambda: tower.tag_read('nothing')))\n",
    )
    .unwrap();
    fs::write(
        d.join("run/grants.conf"),
        "[[app]]\nname = \"pywu\"\nversion = \"0.1.0\"\nroles = [\"drive=vsd1\"]\nuses = [\"speed_set:VSD.Freq:35:55:\"]\n",
    )
    .unwrap();
    let o = run(&d, &rt, &["--ticks", "3"]);
    let out = says(&o);
    assert_eq!(o.status.code(), Some(0), "{}", out);
    assert_eq!(folded(&out, "app.pywu.sent"), "1", "{}", out);
    assert_eq!(folded(&out, "app.pywu.again"), "0", "{}", out);
    assert_eq!(folded(&out, "app.pywu.range"), "20", "{}", out);
    assert_eq!(folded(&out, "app.pywu.unmapped"), "20", "{}", out);
    assert_eq!(folded(&out, "app.pywu.undeclared"), "20", "{}", out);
    assert!(out.contains("sent by the host"), "{}", out);
}

#[test]
fn pump_guard_goes_bad_on_a_reading_that_is_not_a_number() {
    let Some(rt) = have_host() else { return };
    let d = project(
        "pump",
        &fs::read_to_string(shared().join("manifests/pump-guard.toml")).unwrap(),
        &sdk().join("examples/pump-guard.wasm"),
        &[("tags.csv", "pump1.freq\n50\n60\nn/a\n")],
    );
    let o = run(&d, &rt, &["--no-build", "--hold", "2"]);
    let out = says(&o);
    assert_eq!(o.status.code(), Some(0), "{}", out);
    assert_eq!(folded(&out, "app.pump-guard.alarm"), "0, 1, 0 (bad)", "{}", out);
    assert_eq!(folded(&out, "app.pump-guard.margin"), "5, -5", "{}", out);
}

#[test]
fn a_replay_plays_each_row_at_its_time() {
    let Some(rt) = have_host() else { return };
    let ex = sdk().join("examples/tank-alarm");
    let d = project(
        "replay",
        &fs::read_to_string(ex.join("app.toml")).unwrap(),
        &ex.join("tank-alarm.wasm"),
        &[("tags.csv", "t_ms,tank1.level\n0,50\n350,95@stale\n700,96\n"), ("grants.conf", tank_grants("").as_str())],
    );
    let o = run(&d, &rt, &["--no-build"]);
    let out = says(&o);
    assert_eq!(o.status.code(), Some(0), "{}", out);
    // a stale level is no reading: both alarms bad until a good one comes
    assert_eq!(folded(&out, "app.tank-alarm.high"), "0, 0 (bad), 1", "{}", out);
    assert!(out.contains("rows played: 3 of 3"), "{}", out);
}

const WRITER: &str = "name = \"writer\"\nversion = \"1\"\napi = 1\nmemory_pages = 2\ntick_ms = 100\n\
[[writes]]\nrole = \"drive\"\nregister = \"VSD.Freq\"\nmin = 0\nmax = 100\nmin_interval_ms = 100\n\
[[writes]]\nrole = \"drive\"\nregister = \"VSD.Ramp\"\n\
[[writes]]\nrole = \"drive\"\nregister = \"VSD.Wide\"\nmin = 0\nmax = 100\nmin_interval_ms = 1000\n\
[[writes]]\nrole = \"pump\"\nregister = \"P.Speed\"\n";

/// The writer test App (agent-c/tests/apps/src/writer.c) asks the host's
/// write gates on its first ticks: every refusal is shown with the host's
/// sentence, every write the grant allows is sent, and the stand-in module
/// takes it (`--writes take`, the default): it reads the value back and
/// shows it as the next poll.
#[test]
fn writes_show_refused_and_sent() {
    let Some(rt) = have_host() else { return };
    let grants = "[[app]]\nname = \"writer\"\nversion = \"1\"\nroles = [\"drive=vsd1\"]\n\
                  grants = [\"drive:VSD.Freq:30:60:500\", \"drive:VSD.Ramp:::\", \"drive:VSD.Wide:::\"]\n";
    let d = project("writer", WRITER, &shared().join("wasm/writer.wasm"), &[("grants.conf", grants)]);
    let o = run(&d, &rt, &["--no-build", "--ticks", "6"]);
    let out = says(&o);
    assert_eq!(o.status.code(), Some(0), "{}", out);
    assert!(out.contains("write    pump:P.Speed = 5  REFUSED: runtime.conf grants this App no pump:P.Speed"), "{}", out);
    assert!(out.contains("write    drive:VSD.Freq = 70 on vsd1  REFUSED: 70 is outside 30 to 60"), "{}", out);
    assert!(out.contains("write    drive:VSD.Freq = 45 on vsd1  sent by the host"), "{}", out);
    assert!(out.contains("vsd1.VSD.Freq = 45 taken by tower-app's stand-in module: read back 45"), "{}", out);
    assert!(out.contains("tags     vsd1.VSD.Freq = 45 (the write, as the next poll)"), "{}", out);
    assert_eq!(folded(&out, "app.writer.rc.not_granted"), "-2", "{}", out);
    assert_eq!(folded(&out, "app.writer.rc.sent"), "0", "{}", out);
}

/// A taken write, then a row that repeats the row before: the field holds
/// the write, and the App's tag_get reads what its read_now is answered,
/// as on a router, whose poll after the write publishes what the drive
/// holds (MR !836 review 2). A Rust App built here with the tower-app crate.
#[test]
fn a_taken_write_holds_for_tag_get_as_for_read_now() {
    let Some(rt) = have_host() else { return };
    if !Command::new("rustc")
        .args(["--print", "target-libdir", "--target", "wasm32-unknown-unknown"])
        .output()
        .map(|o| o.status.success() && Path::new(String::from_utf8_lossy(&o.stdout).trim()).is_dir())
        .unwrap_or(false)
    {
        let req = std::env::var("TOWER_APP_TEST_REQUIRE").unwrap_or_default();
        assert!(!req.split(',').any(|k| k.trim() == "rust"), "TOWER_APP_TEST_REQUIRE names rust and there is no wasm32 target");
        eprintln!("SKIPPED: no wasm32-unknown-unknown target here");
        return;
    }
    let d = std::env::temp_dir().join(format!("tower-app-run-test-{}-held", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let o = Command::new(BIN).current_dir(&d).args(["new", "held", "--lang", "rust"]).output().unwrap();
    assert!(o.status.success(), "{}", says(&o));
    let p = d.join("held");
    fs::write(
        p.join("app.toml"),
        "name = \"held\"\nversion = \"0.1.0\"\napi = 2\nmemory_pages = 2\ntick_ms = 100\n\
         [[equipment]]\nkey = \"drive\"\nlabel = \"Drive\"\n\
         [[uses]]\nname = \"speed_set\"\nlabel = \"Speed\"\nequipment = \"drive\"\naccess = \"write\"\nmin = 30\nmax = 60\n\
         [[uses]]\nname = \"freq\"\nlabel = \"Frequency\"\nequipment = \"drive\"\naccess = \"read\"\n",
    )
    .unwrap();
    // Tick 1 writes 45 (the field takes it); rows hold 40 the whole run, so
    // every row after the first repeats the one before. Tick 6, three rows
    // on, publishes tag_get's value and asks read_now, whose answer it
    // publishes too.
    fs::write(
        p.join("src/lib.rs"),
        "#![no_std]\nuse core::cell::Cell;\nuse tower_app::{read_now, tag_get, tag_publish, write_use, Quality};\n\
         struct T(Cell<u32>);\nunsafe impl Sync for T {}\nstatic N: T = T(Cell::new(0));\n\
         #[no_mangle]\npub extern \"C\" fn app_init() {}\n\
         #[no_mangle]\npub extern \"C\" fn app_on_reply(_ask: i32, status: i32, v: f64) {\n\
             let _ = tag_publish(\"app.held.read_now\", if status == 0 { v } else { status as f64 }, Quality::Good);\n}\n\
         #[no_mangle]\npub extern \"C\" fn app_tick() {\n    N.0.set(N.0.get() + 1);\n\
             if N.0.get() == 1 { let _ = write_use(\"speed_set\", 45.0); }\n\
             if N.0.get() == 6 {\n\
                 let v = match tag_get(\"freq\") { Ok((v, _)) => v, Err(e) => e.raw() as f64 };\n\
                 let _ = tag_publish(\"app.held.tag_get\", v, Quality::Good);\n\
                 let _ = read_now(\"freq\");\n    }\n}\n",
    )
    .unwrap();
    fs::create_dir_all(p.join("run")).unwrap();
    fs::write(
        p.join("run/grants.conf"),
        "[[app]]\nname = \"held\"\nversion = \"0.1.0\"\nroles = [\"drive=vsd1\"]\n\
         uses = [\"speed_set:VSD.Freq:35:55:\", \"freq:VSD.Freq:::\"]\n",
    )
    .unwrap();
    fs::write(p.join("run/tags.csv"), "vsd1.VSD.Freq\n40\n40\n40\n40\n40\n40\n40\n40\n40\n40\n").unwrap();
    let o = run(&p, &rt, &["--ticks", "10", "--hold", "1"]);
    let out = says(&o);
    assert_eq!(o.status.code(), Some(0), "{}", out);
    assert!(out.contains("taken by tower-app's stand-in module: read back 45"), "{}", out);
    assert_eq!(folded(&out, "app.held.tag_get"), "45", "{}", out);
    assert_eq!(folded(&out, "app.held.read_now"), "45", "{}", out);
}

/// No grants file: the host gives the App no write at all, and says so.
#[test]
fn without_grants_every_write_is_refused() {
    let Some(rt) = have_host() else { return };
    let d = project("writer-nogrant", WRITER, &shared().join("wasm/writer.wasm"), &[]);
    let o = run(&d, &rt, &["--no-build", "--ticks", "3"]);
    let out = says(&o);
    assert_eq!(o.status.code(), Some(0), "{}", out);
    assert!(out.contains("host     writer lists writes and has no grant: it may write nothing"), "{}", out);
    assert!(out.contains("writes: 0 sent"), "{}", out);
    assert_eq!(folded(&out, "app.writer.rc.sent"), "-2", "{}", out);
}

#[test]
fn a_tags_file_that_does_not_read_is_refused_before_anything_starts() {
    let Some(rt) = have_host() else { return };
    let ex = sdk().join("examples/tank-alarm");
    let d = project(
        "badtags",
        &fs::read_to_string(ex.join("app.toml")).unwrap(),
        &ex.join("tank-alarm.wasm"),
        &[("tags.csv", "t_ms,tank1.level\nsoon,50\n")],
    );
    let o = run(&d, &rt, &["--no-build"]);
    assert_eq!(o.status.code(), Some(1), "{}", says(&o));
    assert!(says(&o).contains("t_ms soon is not whole milliseconds"), "{}", says(&o));
}

/// tank-alarm's settings, under the real host (!573 follow-up 1): a level
/// of 85 is judged by whichever high threshold the settings leave. At api 2
/// a setting is Tower's value for the router - the [[app]] section's
/// `config` - else the manifest's default; `grants` is None for no section
/// at all.
fn tank_with(name: &str, grants: Option<String>) -> (Option<i32>, String) {
    let Some(rt) = have_host() else { return (None, String::new()) };
    let ex = sdk().join("examples/tank-alarm");
    let toml = fs::read_to_string(ex.join("app.toml")).unwrap();
    let mut files: Vec<(&str, &str)> = vec![("tags.csv", "tank1.level\n85\n")];
    if let Some(g) = &grants {
        files.push(("grants.conf", g.as_str()));
    }
    let d = project(name, &toml, &ex.join("tank-alarm.wasm"), &files);
    let o = run(&d, &rt, &["--no-build", "--hold", "2"]);
    (o.status.code(), says(&o))
}

#[test]
fn tank_alarm_keeps_its_default_only_for_a_missing_setting() {
    // no value from Tower: the manifest's default high, 90, so 85 is no
    // high alarm
    let (code, out) = tank_with("tank-missing", Some(tank_grants("")));
    if code.is_none() {
        return;
    }
    assert_eq!(code, Some(0), "{}", out);
    assert_eq!(folded(&out, "app.tank-alarm.high"), "0", "{}", out);
}

#[test]
fn tank_alarm_refuses_a_setting_that_is_not_a_number() {
    // there and unreadable: both alarms bad, never the default's "no alarm"
    let (code, out) = tank_with("tank-word", Some(tank_grants("config = [\"high=ninety\"]\n")));
    if code.is_none() {
        return;
    }
    assert_eq!(code, Some(0), "{}", out);
    assert_eq!(folded(&out, "app.tank-alarm.high"), "0 (bad)", "{}", out);
    assert_eq!(folded(&out, "app.tank-alarm.low"), "0 (bad)", "{}", out);
    assert!(out.contains("log      error: settings refused"), "{}", out);
}

#[test]
fn tank_alarm_reads_the_longest_setting_whole() {
    // 255 bytes, the longest value a setting may hold: 80, so 85 IS a high
    // alarm
    let long = format!("80.{}", "0".repeat(252));
    assert_eq!(long.len(), 255);
    let (code, out) = tank_with("tank-long", Some(tank_grants(&format!("config = [\"high={}\"]\n", long))));
    if code.is_none() {
        return;
    }
    assert_eq!(code, Some(0), "{}", out);
    assert_eq!(folded(&out, "app.tank-alarm.high"), "1", "{}", out);
}

#[test]
fn tank_alarm_reads_a_setting_tower_writes_with_an_exponent() {
    // MR !583 review #1: Tower stores a number setting in Python's shortest
    // spelling, which has an exponent below 1e-4 ("1e-05") and from 1e16
    // ("1e+16"); 85.0 reaches the App as "85". "8.5e+01" stands in for the
    // "+" form at a level the test can reach. tower_strtod, which tank-alarm
    // reads its settings with, must read both: the alarms are judged (85 is
    // at high), not published bad as a refused setting.
    let (code, out) = tank_with(
        "tank-exp",
        Some(tank_grants("config = [\"deadband=1e-05\", \"high=8.5e+01\"]\n")),
    );
    if code.is_none() {
        return;
    }
    assert_eq!(code, Some(0), "{}", out);
    assert!(!out.contains("settings refused"), "{}", out);
    assert_eq!(folded(&out, "app.tank-alarm.high"), "1", "{}", out);
    assert_eq!(folded(&out, "app.tank-alarm.low"), "0", "{}", out);
}

// --- MR !575 review: a run that did not happen is not a pass -----------------

/// The App host ends half way through the run (here: killed by a wrapper a
/// second in). The run must fail, saying so - not time out to "nothing
/// published" and exit 0 (review #1).
#[cfg(unix)]
#[test]
fn a_host_that_dies_mid_run_fails_the_run() {
    use std::os::unix::fs::PermissionsExt;
    let Some(rt) = have_host() else { return };
    let real = |names: &[&str]| names.iter().map(|n| rt.join(n)).find(|p| p.is_file()).unwrap();
    let w = std::env::temp_dir().join(format!("tower-app-run-test-{}-dying-host-bin", std::process::id()));
    let _ = fs::remove_dir_all(&w);
    fs::create_dir_all(&w).unwrap();
    std::os::unix::fs::symlink(real(&["edge-runtime", "edge-runtime-host"]), w.join("edge-runtime")).unwrap();
    let apps = real(&["edge-runtime-apps", "edge-runtime-apps-host"]);
    fs::write(
        w.join("edge-runtime-apps"),
        format!("#!/bin/sh\n\"{}\" \"$@\" &\npid=$!\nsleep 1\nkill -9 $pid\nwait $pid\nexit 137\n", apps.display()),
    )
    .unwrap();
    fs::set_permissions(w.join("edge-runtime-apps"), fs::Permissions::from_mode(0o755)).unwrap();

    let ex = sdk().join("examples/tank-alarm");
    let d = project("dying-host", &fs::read_to_string(ex.join("app.toml")).unwrap(), &ex.join("tank-alarm.wasm"),
                    &[("tags.csv", "tank1.level\n50\n")]);
    let started = std::time::Instant::now();
    let o = run(&d, &w, &["--no-build", "--ticks", "50"]); // 5 s of ticks
    let out = says(&o);
    assert_eq!(o.status.code(), Some(2), "{}", out);
    assert!(out.contains("the App host (edge-runtime-apps) ended during the run"), "{}", out);
    assert!(started.elapsed() < std::time::Duration::from_secs(4), "the run waited out its ticks: {}", out);
}

/// An app_init that takes longer than the whole run: --ticks counts from
/// the App's first tick, so the ticks asked for still run (review #2). Built
/// from Rust source here, since no committed module has a slow app_init.
#[test]
fn ticks_count_from_the_first_tick_not_the_fork() {
    let Some(rt) = have_host() else { return };
    let d = std::env::temp_dir().join(format!("tower-app-run-test-{}-slow-init", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let o = Command::new(BIN).current_dir(&d).args(["new", "slow", "--lang", "rust"]).output().unwrap();
    assert!(o.status.success(), "{}", says(&o));
    let p = d.join("slow");
    // the rust toolchain check is cli.rs's: here it is required with the host
    if !Command::new("rustc")
        .args(["--print", "target-libdir", "--target", "wasm32-unknown-unknown"])
        .output()
        .map(|o| o.status.success() && Path::new(String::from_utf8_lossy(&o.stdout).trim()).is_dir())
        .unwrap_or(false)
    {
        let req = std::env::var("TOWER_APP_TEST_REQUIRE").unwrap_or_default();
        assert!(!req.split(',').any(|k| k.trim() == "rust"), "TOWER_APP_TEST_REQUIRE names rust and there is no wasm32 target");
        eprintln!("SKIPPED: no wasm32-unknown-unknown target here");
        return;
    }
    let toml = fs::read_to_string(p.join("app.toml")).unwrap().replace("tick_ms = 1000", "tick_ms = 100");
    fs::write(p.join("app.toml"), toml).unwrap();
    fs::write(
        p.join("src/lib.rs"),
        "#![no_std]\nuse core::cell::Cell;\nuse tower_app::{now_ms, tag_publish, Quality};\n\
         struct T(Cell<f64>);\nunsafe impl Sync for T {}\nstatic N: T = T(Cell::new(0.0));\n\
         #[no_mangle]\npub extern \"C\" fn app_init() {\n    let t0 = now_ms();\n    while now_ms() - t0 < 600 {}\n}\n\
         #[no_mangle]\npub extern \"C\" fn app_tick() {\n    N.0.set(N.0.get() + 1.0);\n    \
         let _ = tag_publish(\"app.slow.ticks\", N.0.get(), Quality::Good);\n}\n",
    )
    .unwrap();
    // 3 ticks = 300 ms, half the 600 ms app_init: timed from the fork, this
    // run would end before the first tick and publish nothing
    let o = run(&p, &rt, &["--ticks", "3"]);
    let out = says(&o);
    assert_eq!(o.status.code(), Some(0), "{}", out);
    // Today's host gives run no word for the first tick, so the clock starts
    // at the App's first publish - which is this App's first tick. With the
    // runtime cut that logs "<App> ticked", the clock starts there instead,
    // and the line is checked; until the host prints it, that half SKIPS.
    // Either way the ticks asked for must run.
    if out.contains("host     slow ticked: app_init returned") {
        assert!(out.contains("app.slow.ticks = 3"), "{}", out);
    } else {
        eprintln!("SKIPPED (half): this App host does not print the \"ticked\" line yet - it comes with the next runtime cut; timed from the App's first publish");
    }
    assert!(folded(&out, "app.slow.ticks").starts_with("1, 2"), "{}", out);
}

// --- MR !575 re-review: a QUIET App, which never publishes, logs or writes --

/// A module whose app_init and app_tick do nothing: run has no sign of its
/// first tick and falls back to the fork. Written byte by byte, so no
/// toolchain is needed. Types: ()->(); two functions; one page; exports
/// app_init = 0, app_tick = 1.
const QUIET_WASM: &[u8] = &[
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, // magic, version
    0x01, 0x04, 0x01, 0x60, 0x00, 0x00, // type ()->()
    0x03, 0x03, 0x02, 0x00, 0x00, // two functions
    0x05, 0x03, 0x01, 0x00, 0x01, // memory, 1 page
    0x07, 0x17, 0x02, // two exports
    0x08, b'a', b'p', b'p', b'_', b'i', b'n', b'i', b't', 0x00, 0x00,
    0x08, b'a', b'p', b'p', b'_', b't', b'i', b'c', b'k', 0x00, 0x01,
    0x0a, 0x07, 0x02, 0x02, 0x00, 0x0b, 0x02, 0x00, 0x0b, // two empty bodies
];

/// A scratch project for the quiet App at `tick_ms`, its tick kept as given.
fn quiet(name: &str, tick_ms: u64, tags: Option<&str>) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tower-app-run-test-{}-{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("build")).unwrap();
    fs::create_dir_all(d.join("run")).unwrap();
    fs::write(
        d.join("app.toml"),
        format!("name = \"quiet\"\nversion = \"1.0.0\"\napi = 1\nmemory_pages = 2\ntick_ms = {}\nreads = [\"a.x\"]\n", tick_ms),
    )
    .unwrap();
    fs::write(d.join("build/app.wasm"), QUIET_WASM).unwrap();
    if let Some(t) = tags {
        fs::write(d.join("run/tags.csv"), t).unwrap();
    }
    d
}

/// The seconds a run line was printed at, and its text.
fn timeline(out: &str) -> Vec<(f64, String)> {
    out.lines()
        .filter_map(|l| {
            let t = l.trim_start();
            let (sec, rest) = t.split_once("s  ")?;
            Some((sec.parse::<f64>().ok()?, rest.trim().to_string()))
        })
        .collect()
}

/// SLOW, about 23 s, on purpose: a quiet App whose tick is longer than the
/// 20 s run waits for the host to start it. The 20 s bounds only that wait;
/// the wait for a sign of the first tick is tick_ms + 3 s, so this App runs
/// rather than being failed as "not started" (re-review #1).
#[test]
fn slow_a_quiet_app_with_a_20_s_tick_runs() {
    let Some(rt) = have_host() else { return };
    let d = quiet("quiet-20s", 20000, None);
    let o = run(&d, &rt, &["--no-build", "--ticks", "1"]);
    let out = says(&o);
    assert_eq!(o.status.code(), Some(0), "{}", out);
    // today's host: the fallback to the fork; a host that logs "ticked"
    // (the next runtime cut) gives run that line instead
    assert!(
        out.contains("the App has said nothing since it was started: timing the run from its start")
            || out.contains("host     quiet ticked: app_init returned"),
        "{}",
        out
    );
    assert!(!out.contains("did not start the App"), "{}", out);
}

/// The rows held while run waits for a quiet App's sign go out on the
/// fork's tick grid afterwards, one per tick and half a tick before each,
/// never bunched to catch up - so the App reads every one (re-review #2).
#[test]
fn a_quiet_app_gets_its_held_rows_one_per_tick() {
    let Some(rt) = have_host() else { return };
    let d = quiet("quiet-rows", 2000, Some("a.x\n1\n2\n3\n4\n"));
    let o = run(&d, &rt, &["--no-build", "--ticks", "6"]);
    let out = says(&o);
    assert_eq!(o.status.code(), Some(0), "{}", out);
    let tl = timeline(&out);
    let fork = tl.iter().find(|(_, l)| l.starts_with("host") && l.contains("quiet 1.0.0 started (pid")).expect("the fork line").0;
    let rows: Vec<f64> = tl.iter().filter(|(_, l)| l.starts_with("tags") && !l.ends_with("= 1")).map(|(t, _)| *t).collect();
    assert_eq!(rows.len(), 3, "rows 2, 3 and 4 were not all played:\n{}", out);
    for w in rows.windows(2) {
        assert!(w[1] - w[0] >= 1.6, "rows bunched ({:?}):\n{}", rows, out);
    }
    for t in &rows {
        // the App ticks at the fork + 2k s; a row lands about mid-way
        let phase = (t - fork).rem_euclid(2.0);
        assert!((0.6..=1.4).contains(&phase), "a row at {} is {} s into a tick, not between two:\n{}", t, phase, out);
    }
    assert!(out.contains("rows played: 4 of 4"), "{}", out);
}

// --- MR !575 review #10: run from outside the project ------------------------

/// `tower-app run kid` from kid's parent: run builds first, with cargo
/// INSIDE the project, so a relative path handed on would be read a level
/// too deep (the fix in !575's run, made absolute as build's is). Builds
/// from source, so it needs the wasm32 target as well as the host.
#[test]
fn run_builds_and_runs_a_project_named_from_its_parent() {
    let Some(rt) = have_host() else { return };
    if !Command::new("rustc")
        .args(["--print", "target-libdir", "--target", "wasm32-unknown-unknown"])
        .output()
        .map(|o| o.status.success() && Path::new(String::from_utf8_lossy(&o.stdout).trim()).is_dir())
        .unwrap_or(false)
    {
        let req = std::env::var("TOWER_APP_TEST_REQUIRE").unwrap_or_default();
        assert!(!req.split(',').any(|k| k.trim() == "rust"), "TOWER_APP_TEST_REQUIRE names rust and there is no wasm32 target");
        eprintln!("SKIPPED: no wasm32-unknown-unknown target here");
        return;
    }
    let d = std::env::temp_dir().join(format!("tower-app-run-test-{}-parent", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let o = Command::new(BIN).current_dir(&d).args(["new", "kid", "--lang", "rust"]).output().unwrap();
    assert!(o.status.success(), "{}", says(&o));
    let toml = fs::read_to_string(d.join("kid/app.toml")).unwrap().replace("tick_ms = 1000", "tick_ms = 100");
    fs::write(d.join("kid/app.toml"), toml).unwrap();
    let o = Command::new(BIN)
        .current_dir(&d)
        .env("TOWER_RUNTIME_DIR", &rt)
        .args(["run", "kid", "--ticks", "3"])
        .output()
        .unwrap();
    let out = says(&o);
    assert_eq!(o.status.code(), Some(0), "{}", out);
    assert!(out.contains("publish  app.kid.uptime_s"), "{}", out);
    assert!(!d.join("kid/kid").exists(), "cargo wrote a nested kid/kid/target");
}

/// A tags file with quoted fields and numbers JSON would refuse, played to
/// the real host: every row reaches the App (MR !575 review #3, #4).
#[test]
fn quoted_fields_and_loose_numbers_reach_the_app() {
    let Some(rt) = have_host() else { return };
    let ex = sdk().join("examples/tank-alarm");
    let d = project(
        "loose-numbers",
        &fs::read_to_string(ex.join("app.toml")).unwrap(),
        &ex.join("tank-alarm.wasm"),
        // +95 and .5: Rust numbers, not JSON ones - the host would drop them
        &[
            ("tags.csv", "\"tank1.level\",\"note\"\n50,\"a, b\"\n+95,x\n.5,\"y\"\n"),
            ("grants.conf", tank_grants("").as_str()),
        ],
    );
    let o = run(&d, &rt, &["--no-build", "--hold", "2"]);
    let out = says(&o);
    assert_eq!(o.status.code(), Some(0), "{}", out);
    assert!(out.contains("tags     tank1.level = 95.0, note = \"x\""), "{}", out);
    assert!(out.contains("tags     tank1.level = 0.5, note = \"y\""), "{}", out);
    assert!(out.contains("note = \"a, b\""), "{}", out);
    assert_eq!(folded(&out, "app.tank-alarm.high"), "0, 1, 0", "{}", out);
    assert_eq!(folded(&out, "app.tank-alarm.low"), "0, 1", "{}", out);
}

/// api 2 with no mapping: a router (or a run) whose [[app]] section maps
/// `level` to nothing - here, no section at all, which is every router until
/// Tower delivers one - gives tank-alarm no reading, so both alarms go out
/// bad and the host says which use is unmapped (S3).
#[test]
fn tank_alarm_without_a_mapping_reads_no_level() {
    let (code, out) = tank_with("tank-unmapped", None);
    if code.is_none() {
        return;
    }
    assert_eq!(code, Some(0), "{}", out);
    assert_eq!(folded(&out, "app.tank-alarm.high"), "0 (bad)", "{}", out);
    assert_eq!(folded(&out, "app.tank-alarm.low"), "0 (bad)", "{}", out);
}

/// write_use at api 2, under the real host: a write use the grant maps is
/// sent to its register on the bound equipment, one it maps to nothing is
/// refused with the host's sentence, and api 1's role-and-register form is
/// refused at api 2. A Rust App built here with the tower-app crate.
#[test]
fn write_use_sends_a_mapped_use_and_refuses_the_rest() {
    let Some(rt) = have_host() else { return };
    if !Command::new("rustc")
        .args(["--print", "target-libdir", "--target", "wasm32-unknown-unknown"])
        .output()
        .map(|o| o.status.success() && Path::new(String::from_utf8_lossy(&o.stdout).trim()).is_dir())
        .unwrap_or(false)
    {
        let req = std::env::var("TOWER_APP_TEST_REQUIRE").unwrap_or_default();
        assert!(!req.split(',').any(|k| k.trim() == "rust"), "TOWER_APP_TEST_REQUIRE names rust and there is no wasm32 target");
        eprintln!("SKIPPED: no wasm32-unknown-unknown target here");
        return;
    }
    let d = std::env::temp_dir().join(format!("tower-app-run-test-{}-write-use", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let o = Command::new(BIN).current_dir(&d).args(["new", "wu", "--lang", "rust"]).output().unwrap();
    assert!(o.status.success(), "{}", says(&o));
    let p = d.join("wu");
    fs::write(
        p.join("app.toml"),
        "name = \"wu\"\nversion = \"0.1.0\"\napi = 2\nmemory_pages = 2\ntick_ms = 100\n\
         [[equipment]]\nkey = \"drive\"\nlabel = \"Drive\"\n\
         [[uses]]\nname = \"speed_set\"\nlabel = \"Speed\"\nequipment = \"drive\"\naccess = \"write\"\nmin = 30\nmax = 60\n\
         [[uses]]\nname = \"spare_set\"\nlabel = \"Spare\"\nequipment = \"drive\"\naccess = \"write\"\n",
    )
    .unwrap();
    fs::write(
        p.join("src/lib.rs"),
        "#![no_std]\nuse core::cell::Cell;\nuse tower_app::{tag_publish, write, write_use, Error, Quality};\n\
         struct T(Cell<u32>);\nunsafe impl Sync for T {}\nstatic N: T = T(Cell::new(0));\n\
         fn rc(r: Result<(), Error>) -> f64 { match r { Ok(()) => 0.0, Err(e) => e.raw() as f64 } }\n\
         #[no_mangle]\npub extern \"C\" fn app_init() {}\n\
         #[no_mangle]\npub extern \"C\" fn app_tick() {\n    N.0.set(N.0.get() + 1);\n    if N.0.get() != 1 { return; }\n\
             let _ = tag_publish(\"app.wu.rc.sent\", rc(write_use(\"speed_set\", 45.0)), Quality::Good);\n\
             let _ = tag_publish(\"app.wu.rc.unmapped\", rc(write_use(\"spare_set\", 1.0)), Quality::Good);\n\
             let _ = tag_publish(\"app.wu.rc.api1\", rc(write(\"drive\", \"VSD.Freq\", 45.0)), Quality::Good);\n}\n",
    )
    .unwrap();
    fs::create_dir_all(p.join("run")).unwrap();
    fs::write(
        p.join("run/grants.conf"),
        "[[app]]\nname = \"wu\"\nversion = \"0.1.0\"\nroles = [\"drive=vsd1\"]\nuses = [\"speed_set:VSD.Freq:35:55:\"]\n",
    )
    .unwrap();
    let o = run(&p, &rt, &["--ticks", "3"]);
    let out = says(&o);
    assert_eq!(o.status.code(), Some(0), "{}", out);
    assert_eq!(folded(&out, "app.wu.rc.sent"), "0", "{}", out);
    assert_eq!(folded(&out, "app.wu.rc.unmapped"), "-2", "{}", out);
    assert_eq!(folded(&out, "app.wu.rc.api1"), "-5", "{}", out);
    assert!(out.contains("sent by the host"), "{}", out);
    assert!(out.contains("answered by tower-app's stand-in module"), "{}", out);
}
