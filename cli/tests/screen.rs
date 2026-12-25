//! screen.toml, as `tower-app check` and the packs hold it: the cases
//! Tower's own reader runs (tests/apps/screen_cases.txt, through
//! apps/catalog/test_app_screen.py there), driven through the binary.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn sdk() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// agent-c/tests/apps in Tower, router/tests/apps in the SDK's mirror.
fn shared() -> PathBuf {
    let mirror = sdk().join("router/tests/apps");
    if mirror.is_dir() {
        mirror
    } else {
        sdk().join("../tests/apps")
    }
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tower-app-screen-{}-{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tower-app")).current_dir(dir).args(args).output().expect("tower-app runs")
}

fn says(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

#[test]
fn check_follows_the_shared_screen_cases() {
    let src = fs::read_to_string(shared().join("screen_cases.txt")).unwrap();
    let mut cases: Vec<(Option<String>, String)> = Vec::new();
    for line in src.strip_suffix('\n').unwrap().split('\n') {
        if let Some(head) = line.strip_prefix("===") {
            let want = head.trim().strip_prefix("refused:").map(|p| p.trim().to_string());
            assert!(want.is_some() || head.trim() == "ok", "an unknown case head: {}", line);
            cases.push((want, String::new()));
        } else if let Some((_, text)) = cases.last_mut() {
            text.push_str(line);
            text.push('\n');
        }
    }
    let d = scratch("cases");
    fs::copy(shared().join("screen_app.toml"), d.join("app.toml")).unwrap();
    let (mut good, mut bad) = (0, 0);
    for (i, (want, text)) in cases.iter().enumerate() {
        fs::write(d.join("screen.toml"), text).unwrap();
        let o = run(&d, &["check"]);
        match want {
            None => {
                good += 1;
                assert_eq!(o.status.code(), Some(0), "case {} should pass:\n{}\n{}", i, text, says(&o));
                assert!(says(&o).contains("screen.toml: "), "{}", says(&o));
            }
            Some(phrase) => {
                bad += 1;
                assert_eq!(o.status.code(), Some(1), "case {} should be refused for \"{}\":\n{}\n{}", i, phrase, text, says(&o));
                assert!(says(&o).contains(phrase.as_str()), "case {}: want \"{}\" in:\n{}", i, phrase, says(&o));
            }
        }
    }
    // A reader that found far fewer would pass on nothing.
    assert!(good >= 12 && bad >= 109, "{} ok and {} refused", good, bad);
}

#[test]
fn an_app_with_none_says_nothing_of_it() {
    let d = scratch("none");
    fs::copy(shared().join("screen_app.toml"), d.join("app.toml")).unwrap();
    let o = run(&d, &["check"]);
    assert_eq!(o.status.code(), Some(0), "{}", says(&o));
    assert!(!says(&o).contains("screen.toml"), "{}", says(&o));
}

#[test]
fn an_api_1_app_may_not_have_one() {
    let d = scratch("api1");
    fs::copy(shared().join("manifests/pump-guard.toml"), d.join("app.toml")).unwrap();
    fs::write(d.join("screen.toml"), "").unwrap();
    let o = run(&d, &["check"]);
    assert_eq!(o.status.code(), Some(1), "{}", says(&o));
    assert!(says(&o).contains("screen.toml needs app.toml to say api 2 or 3"), "{}", says(&o));
}

/// The starters' file is all comment, and the sample's is one the check
/// takes.
#[test]
fn the_starters_and_the_sample_pass() {
    let d = scratch("starters");
    for (name, lang) in [("c1", "c"), ("r1", "rust"), ("p1", "python")] {
        let o = run(&d, &["new", name, "--lang", lang]);
        assert_eq!(o.status.code(), Some(0), "{}", says(&o));
        let text = fs::read_to_string(d.join(name).join("screen.toml")).unwrap();
        assert!(text.starts_with(&format!("# {}'s screens in Tower", name)), "{}", text);
        let o = run(&d.join(name), &["check"]);
        assert_eq!(o.status.code(), Some(0), "{}", says(&o));
        assert!(says(&o).contains("screen.toml: nothing declared"), "{}", says(&o));
    }
    let o = run(&sdk().join("examples/tank-alarm"), &["check"]);
    assert_eq!(o.status.code(), Some(0), "{}", says(&o));
    assert!(says(&o).contains("screen.toml: 1 value at the top"), "{}", says(&o));
}

/// A file Tower would refuse stops pack before anything is built, so it
/// needs no toolchain to say so.
#[test]
fn pack_refuses_what_tower_would() {
    let d = scratch("pack");
    assert_eq!(run(&d, &["new", "one"]).status.code(), Some(0));
    let p = d.join("one");
    fs::write(p.join("screen.toml"), "[show]\nuses = [\"gone\"]\n").unwrap();
    let o = run(&p, &["pack"]);
    assert_eq!(o.status.code(), Some(1), "{}", says(&o));
    assert!(says(&o).contains("[show] uses names gone, which no [[uses]] declares"), "{}", says(&o));
    assert!(!p.join("dist").exists());
}

// --- preview -----------------------------------------------------------

const MIXER: &str = r#"name = "mixer"
version = "1.2.0"
api = 3
memory_pages = 2
tick_ms = 1000

[[equipment]]
key = "motor"
label = "Motor"

[[uses]]
name = "speed"
label = "Motor speed"
equipment = "motor"
access = "read"
unit = "Hz"

[[uses]]
name = "mode"
label = "Operation mode"
equipment = "motor"
access = "read"

[[uses]]
name = "speed_set"
label = "Speed setpoint"
equipment = "motor"
access = "write"
unit = "Hz"
min = 0
max = 60

[[config]]
key = "enable"
label = "Mix"
type = "switch"
default = false
scope = "router"

[[config]]
key = "kind"
label = "Motor kind"
type = "choice"
choices = ["SMALL", "BIG-2"]
labels = ["Small", "Big, two speeds"]
default = "BIG-2"
scope = "router"

[[config]]
key = "target"
label = "Target speed"
type = "number"
default = 42.5
min = 0
max = 60
unit = "Hz"
scope = "router"

[[config]]
key = "every"
label = "Step every"
type = "duration"
default = "90s"
min = "5s"
max = "10m"
scope = "fleet"

[[config]]
key = "note"
label = "Note"
type = "text"
default = "{speed}"
scope = "router"

[[publish]]
key = "state"
label = "State"
every = "30s"

[[publish]]
key = "left_s"
label = "Time left"
unit = "s"
every = "30s"
"#;

const MIXER_SCREEN: &str = r#"[start]
setting = "enable"
start = "Start mixing"
stop = "Stop mixing"
question = "Start mixing now?"
lists = ["target"]

[settings]
advanced = ["note", "every"]

[[limit]]
setting = "target"
max = "speed"

[show]
uses = ["speed_set", "speed"]

[status]
key = "state"

[[say]]
value = 0
text = "Ready. {note} is the note, target {target}."

[[say]]
value = 3
text = "Done at {target}."
done = true

[[say]]
value = 9
text = "Waiting at {speed}, {left_s} left."
tone = "problem"
hint = "Set the motor to automatic."

[profile_setting]
setting = "kind"
equipment = "motor"

[[profile]]
stem = "acme-2"
equipment = "motor"
choice = "BIG-2"
tags = ["speed=Trends.Speed"]
not_needed = ["mode"]
"#;

const MIXER_PREVIEW: &str = r#"mixer 1.2.0 in Tower, once a router runs it. A sketch in text: no router is
asked, so a reading is "-" and each setting has your default.

THE APP'S PAGE
  [Running]  1.2.0 on <router>

  One of these, by the number you publish as "state":
         0  Ready. {speed} is the note, target 42.5 Hz.
         3  Done at 42.5 Hz.
            Finished: the start button is back.
         9  [problem] Waiting at <Motor speed>, <Time left> left.
            Set the motor to automatic.
     other  Running. Last status <age>.
            Also when the number, or a value in the sentence, is old.

  At the top, each with its age:
    Speed setpoint            - Hz
    Motor speed               - Hz

  Settings
    Motor kind                Big, two speeds   (one of: Small / Big, two speeds; from the router's equipment, once approved)
    Target speed              42.5 Hz   (0 to 60 Hz; on the router any to <Motor speed>)
    Advanced settings (2), closed until a person opens it:
    Step every                90 s   (5 s to 10 min; set for the fleet, not on one router)
    Note                      {speed}
    [Start mixing...]  [Save without starting]
    and once it is started: [Stop mixing...]  [Save]

AFTER [Start mixing...]
  Start mixing now?
    Router                    <router>
    Writes to                 Speed setpoint
    Target speed              42.5 Hz
    [Start mixing]  [Cancel]

AFTER [Stop mixing...]
  Stop mixing?
    Router                    <router>
    Writes to                 Speed setpoint
    [Stop mixing]  [Cancel]

SET UP, before the App is approved
  The administrator picks a tag for each. Yours are filled in where the
  router's equipment has that profile and that tag.

  Motor, profile acme-2
    Motor kind                Big, two speeds
    Motor speed               Trends.Speed
    Operation mode            (not needed)
    Speed setpoint            (to pick)   (writes)
"#;

fn project(name: &str, app: &str, screen: Option<&str>) -> PathBuf {
    let d = scratch(name);
    fs::write(d.join("app.toml"), app).unwrap();
    if let Some(s) = screen {
        fs::write(d.join("screen.toml"), s).unwrap();
    }
    d
}

#[test]
fn preview_prints_every_part() {
    let o = run(&project("preview", MIXER, Some(MIXER_SCREEN)), &["preview"]);
    assert_eq!(o.status.code(), Some(0), "{}", says(&o));
    let got = String::from_utf8(o.stdout).unwrap();
    assert!(got == MIXER_PREVIEW, "preview printed:\n{}", got);
}

/// No screen.toml: Tower's own choices, the first uses at the top and the
/// switch as a setting with Save.
#[test]
fn preview_without_the_file_is_what_tower_draws_anyway() {
    let o = run(&project("preview-none", MIXER, None), &["preview"]);
    let out = says(&o);
    assert_eq!(o.status.code(), Some(0), "{}", out);
    assert!(out.contains("Motor speed") && out.contains("[Save]"), "{}", out);
    assert!(out.contains("Mix ") && out.contains("Off"), "{}", out);
    assert!(!out.contains("AFTER [") && !out.contains("Last status"), "{}", out);
}

/// Nothing is drawn from a file `check` would refuse, or from api 1.
#[test]
fn preview_refuses_what_check_refuses() {
    let bad = project("preview-bad", MIXER, Some("[show]\nuses = [\"none\"]\n"));
    let o = run(&bad, &["preview"]);
    assert_eq!(o.status.code(), Some(1), "{}", says(&o));
    assert!(says(&o).contains("no [[uses]] declares") && o.stdout.is_empty(), "{}", says(&o));
    let old = "name = \"old\"\nversion = \"1.0.0\"\napi = 1\nmemory_pages = 1\ntick_ms = 1000\n";
    let o = run(&project("preview-old", old, None), &["preview"]);
    assert_eq!(o.status.code(), Some(1), "{}", says(&o));
    assert!(says(&o).contains("api 2 or 3"), "{}", says(&o));
    let o = run(&scratch("preview-empty"), &["preview"]);
    assert_eq!(o.status.code(), Some(2), "{}", says(&o));
}

/// A tab or a newline in a default reaches the terminal as a space.
#[test]
fn preview_prints_no_control_character() {
    let app = MIXER.replace("default = \"{speed}\"", "default = \"a\\tb\\nc\"");
    let o = run(&project("preview-ctl", &app, Some(MIXER_SCREEN)), &["preview"]);
    let out = String::from_utf8(o.stdout).unwrap();
    assert!(out.contains("a b c") && !out.contains('\t'), "{}", out);
}

/// Tower draws screen.toml only for an App with a [[uses]] (app_drawer.tab),
/// so an App without one is told so and reads no sentence it will not meet.
#[test]
fn preview_of_an_app_that_uses_nothing_says_the_file_is_not_drawn() {
    let table = |t: &str| t.starts_with("[[equipment]]") || t.starts_with("[[uses]]");
    let app: Vec<&str> = MIXER.split("\n\n").filter(|t| !table(t)).collect();
    let app = app.join("\n\n").replace("{speed}", "none");
    let screen = "[start]\nsetting = \"enable\"\nstart = \"Go\"\nstop = \"Halt\"\n\n\
                  [status]\nkey = \"state\"\n\n[[say]]\nvalue = 0\ntext = \"Ready.\"\n";
    let o = run(&project("preview-no-uses", &app, Some(screen)), &["preview"]);
    let out = says(&o);
    assert_eq!(o.status.code(), Some(0), "{}", out);
    assert!(!out.contains("Ready.") && !out.contains("One of these") && !out.contains("Last status"), "{}", out);
    assert!(out.contains("Tower draws [start], [status] and [show] only for an App"), "{}", out);
    assert!(out.contains("Mix ") && !out.contains("[Go"), "{}", out);
    // Without the file there is nothing to say about it.
    let o = run(&project("preview-no-uses-bare", &app, None), &["preview"]);
    assert_eq!(o.status.code(), Some(0), "{}", says(&o));
    assert!(!says(&o).contains("[start]"), "{}", says(&o));
}
