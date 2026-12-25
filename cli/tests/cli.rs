//! tower-app, driven as an author drives it: the binary, in a directory.
//!
//! Three toolchains are outside cargo's reach: wasi-sdk (a C App's clang),
//! the Rust standard library for wasm32-unknown-unknown, and the SDK's
//! MicroPython (TOWER_PY, python/build.sh's output, with wasi-sdk) for a
//! Python App. A test that
//! needs one this machine has not SKIPS, saying so on stderr - unless
//! TOWER_APP_TEST_REQUIRE names it ("c", "rust", "python", or a list), and then it
//! fails. CI sets the ones its image has, so a toolchain gone missing there
//! is a red job, not a quiet skip.
use std::fs;
use std::io::Read;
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

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tower-app-test-{}-{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(BIN).current_dir(dir).args(args).output().expect("tower-app runs")
}

fn says(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let o = run(dir, args);
    assert_eq!(o.status.code(), Some(0), "tower-app {:?} in {}:\n{}", args, dir.display(), says(&o));
    says(&o)
}

/// Whether the toolchain `kind` needs is here; a skip is said, and is a
/// failure when TOWER_APP_TEST_REQUIRE names the kind.
fn have(kind: &str) -> bool {
    let here = match kind {
        "c" => {
            let w = std::env::var_os("WASI_SDK").map(PathBuf::from).unwrap_or_else(|| "/opt/wasi-sdk".into());
            w.join("bin/clang").is_file()
        }
        "rust" => {
            let o = Command::new("rustc").args(["--print", "target-libdir", "--target", "wasm32-unknown-unknown"]).output();
            matches!(o, Ok(o) if o.status.success() && Path::new(String::from_utf8_lossy(&o.stdout).trim()).is_dir())
        }
        "python" => {
            let w = std::env::var_os("WASI_SDK").map(PathBuf::from).unwrap_or_else(|| "/opt/wasi-sdk".into());
            let p = std::env::var_os("TOWER_PY").map(PathBuf::from).unwrap_or_else(|| "/opt/tower-py".into());
            w.join("bin/clang").is_file() && p.join("lib/libtowerpy.a").is_file() && p.join("bin/mpy-cross").is_file()
        }
        _ => unreachable!(),
    };
    if !here {
        let req = std::env::var("TOWER_APP_TEST_REQUIRE").unwrap_or_default();
        if req.split(',').any(|k| k.trim() == kind) {
            panic!("TOWER_APP_TEST_REQUIRE names {} and its toolchain is not here", kind);
        }
        eprintln!(
            "SKIPPED: no {} toolchain here ({}); the build-from-source half of this test did not run",
            kind,
            match kind {
                "c" => "wasi-sdk: set WASI_SDK",
                "python" => "wasi-sdk and the SDK's MicroPython: set WASI_SDK and TOWER_PY",
                _ => "rustup target add wasm32-unknown-unknown",
            }
        );
    }
    here
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let n = e.file_name();
        if n == "build" || n == "dist" || n == "target" {
            continue;
        }
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &to.join(&n));
        } else {
            fs::copy(e.path(), to.join(&n)).unwrap();
        }
    }
}

/// The bundle's entries, path -> bytes, in archive order.
fn bundle(path: &Path) -> Vec<(String, Vec<u8>)> {
    let f = fs::File::open(path).unwrap();
    let mut a = tar::Archive::new(flate2::read::GzDecoder::new(f));
    a.entries()
        .unwrap()
        .map(|e| {
            let mut e = e.unwrap();
            let p = e.path().unwrap().to_string_lossy().into_owned();
            let mut b = Vec::new();
            e.read_to_end(&mut b).unwrap();
            (p, b)
        })
        .collect()
}

/// The bundle holds what pack says, and SHA256SUMS is every other file's.
fn bundle_is_whole(path: &Path, root: &str, must: &[&str]) {
    use sha2::{Digest, Sha256};
    let entries = bundle(path);
    let names: Vec<&str> = entries.iter().map(|(p, _)| p.as_str()).collect();
    for m in must {
        assert!(names.contains(&format!("{}/{}", root, m).as_str()), "{} not in {:?}", m, names);
    }
    assert!(!names.iter().any(|n| n.contains("/build/") || n.contains("/target/") || n.contains("/dist/")), "{:?}", names);
    let sums = &entries.iter().find(|(p, _)| p.ends_with("/SHA256SUMS")).expect("SHA256SUMS").1;
    let sums = String::from_utf8_lossy(sums);
    let mut listed = 0;
    for (p, b) in &entries {
        if p.ends_with("/SHA256SUMS") {
            continue;
        }
        let rel = p.strip_prefix(&format!("{}/", root)).unwrap();
        let line = format!("{:x}  {}", Sha256::digest(b), rel);
        assert!(sums.lines().any(|l| l == line), "SHA256SUMS lacks {}", line);
        listed += 1;
    }
    assert_eq!(sums.lines().count(), listed, "SHA256SUMS lists a file the bundle does not hold");
}

// --- check: the router's parser --------------------------------------------

#[test]
fn check_refuses_every_refused_fixture() {
    let dir = shared().join("manifests/refused");
    let mut seen = 0;
    for e in fs::read_dir(&dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().map(|x| x != "toml").unwrap_or(true) {
            continue;
        }
        let text = fs::read_to_string(&p).unwrap();
        let want = text.lines().next().and_then(|l| l.strip_prefix("# refused: ")).unwrap_or_else(|| {
            panic!("{} does not start with `# refused: <words>`", p.display())
        });
        let d = scratch(&format!("refused-{}", p.file_stem().unwrap().to_string_lossy()));
        fs::copy(&p, d.join("app.toml")).unwrap();
        let o = run(&d, &["check"]);
        assert_eq!(o.status.code(), Some(1), "{} was not refused:\n{}", p.display(), says(&o));
        assert!(says(&o).contains(want), "{}: want \"{}\" in:\n{}", p.display(), want, says(&o));
        seen += 1;
    }
    // A glob that matched nothing would pass every assertion above.
    assert!(seen >= 10, "only {} refused fixtures in {}", seen, dir.display());
}

#[test]
fn check_takes_the_samples() {
    let d = scratch("pump-guard-manifest");
    fs::copy(shared().join("manifests/pump-guard.toml"), d.join("app.toml")).unwrap();
    let out = ok(&d, &["check"]);
    assert!(out.contains("pump-guard 1.0.0, api 1, memory_pages 2"), "{}", out);
    // api 1, still read, and said to be deprecated
    assert!(out.contains("note: api 1 is deprecated"), "{}", out);
    let out = ok(&sdk().join("examples/tank-alarm"), &["check"]);
    assert!(out.contains("tank-alarm 2.0.0, api 2") && out.contains("1 equipment, 1 uses, 3 settings"), "{}", out);
}

/// The cases every manifest parser in this repository reads
/// (agent-c/tests/apps/manifest_cases.txt, S1): `tower-app check` takes
/// each "=== ok" case and refuses each "=== refused: <phrase>" one with a
/// sentence naming the phrase - through the router's own parser, so this is
/// the file holding check to the router, read here and copied nowhere.
#[test]
fn check_follows_the_shared_manifest_cases() {
    let path = shared().join("manifest_cases.txt");
    let src = fs::read_to_string(&path).unwrap();
    // The file's format, from its header: "=== ok" / "=== refused: <phrase>"
    // open a case; a line that is exactly "@api2" is the three lines below.
    let mut cases: Vec<(Option<String>, String)> = Vec::new();
    for line in src.split('\n') {
        if let Some(head) = line.strip_prefix("===") {
            let head = head.trim();
            let want = head.strip_prefix("refused:").map(|p| p.trim().to_string());
            assert!(want.is_some() || head == "ok", "an unknown case head: {}", line);
            cases.push((want, String::new()));
        } else if let Some((_, text)) = cases.last_mut() {
            if line == "@api2" {
                text.push_str("name = \"a\"\nversion = \"1\"\napi = 2\n");
            } else {
                text.push_str(line);
                text.push('\n');
            }
        }
    }
    let (mut ok_n, mut refused_n) = (0, 0);
    for (i, (want, text)) in cases.iter().enumerate() {
        let d = scratch(&format!("shared-{}", i));
        fs::write(d.join("app.toml"), text).unwrap();
        let o = run(&d, &["check"]);
        match want {
            None => {
                ok_n += 1;
                assert_eq!(o.status.code(), Some(0), "case {} should pass:\n{}\n{}", i, text, says(&o));
            }
            Some(phrase) => {
                refused_n += 1;
                assert_eq!(o.status.code(), Some(1), "case {} should be refused for \"{}\":\n{}\n{}", i, phrase, text, says(&o));
                assert!(says(&o).contains(phrase.as_str()), "case {}: want \"{}\" in:\n{}", i, phrase, says(&o));
            }
        }
    }
    // !580 shipped 76 cases (4 good), api 3's [[network]] brought it to 172
    // (8 good); a reader that found far fewer read the format wrong, and
    // every assertion above would pass on nothing.
    assert!(ok_n >= 8 && refused_n >= 164, "{} ok and {} refused cases in {}", ok_n, refused_n, path.display());
}

/// The version spellings Tower takes (agent-c/tests/apps/version_cases.txt,
/// read by Tower's intake test too): `check` takes each "ok" one and
/// refuses each "refused" one with the sentence saying what Tower takes.
#[test]
fn check_follows_the_shared_version_cases() {
    let path = shared().join("version_cases.txt");
    let src = fs::read_to_string(&path).unwrap();
    let (mut ok_n, mut refused_n) = (0, 0);
    for (i, line) in src.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (want, version) = line.split_once(' ').expect("a case is \"ok <version>\" or \"refused <version>\"");
        let d = scratch(&format!("version-{}", i));
        fs::write(d.join("app.toml"), format!("name = \"a\"\nversion = \"{}\"\napi = 2\n", version)).unwrap();
        let o = run(&d, &["check"]);
        match want {
            "ok" => {
                ok_n += 1;
                assert_eq!(o.status.code(), Some(0), "{} should pass:\n{}", version, says(&o));
            }
            "refused" => {
                refused_n += 1;
                assert_eq!(o.status.code(), Some(1), "{} should be refused:\n{}", version, says(&o));
                assert!(
                    says(&o).contains(&format!("version {} is not one Tower can package", version)),
                    "{}: {}",
                    version,
                    says(&o)
                );
            }
            other => panic!("an unknown case head: {}", other),
        }
    }
    // The file shipped with 14 ok and 20 refused cases; a reader that found
    // far fewer read the format wrong.
    assert!(ok_n >= 14 && refused_n >= 20, "{} ok and {} refused cases in {}", ok_n, refused_n, path.display());
}

/// pack, and so submit, refuse such a version before anything is built.
#[test]
fn pack_refuses_a_version_tower_cannot_package_before_building() {
    let d = scratch("version-pack");
    fs::create_dir_all(d.join("src")).unwrap();
    fs::write(d.join("src/main.c"), "int main(void) { return 0; }\n").unwrap();
    fs::write(d.join("app.toml"), "name = \"a\"\nversion = \"0.1.0-dev.x\"\napi = 2\n").unwrap();
    let o = run(&d, &["pack"]);
    assert_eq!(o.status.code(), Some(1), "{}", says(&o));
    assert!(says(&o).contains("version 0.1.0-dev.x is not one Tower can package"), "{}", says(&o));
    assert!(!d.join("build").exists(), "nothing is built: {}", says(&o));
    // A key of the right shape and no Tower to reach: the refusal comes
    // first, so nothing is sent anywhere.
    let o = Command::new(BIN)
        .current_dir(&d)
        .args(["submit", "--tower", "https://tower.invalid"])
        .env("TOWER_APP_KEY", "test_key_shape_only")
        .output()
        .expect("tower-app runs");
    assert_eq!(o.status.code(), Some(1), "{}", says(&o));
    assert!(says(&o).contains("is not one Tower can package"), "{}", says(&o));
}

/// An api-3 manifest: check says where the App may connect too.
#[test]
fn check_counts_an_api_3_app_s_network() {
    let d = scratch("api3-network");
    fs::create_dir_all(d.join("src")).unwrap();
    fs::write(d.join("src/main.c"), "int main(void) { return 0; }\n").unwrap();
    fs::write(
        d.join("app.toml"),
        "name = \"reports\"\nversion = \"1.0.0\"\napi = 3\n\
         [[network]]\nname = \"erp\"\ndirection = \"out\"\nprotocol = \"tls\"\n\
         host = \"api.partner.example\"\nport = 443\npurpose = \"Send run reports\"\n",
    )
    .unwrap();
    let out = ok(&d, &["check"]);
    assert!(out.contains("reports 1.0.0, api 3, ") && out.contains("0 equipment, 0 uses, 0 settings, 1 network, 0 publish - the router takes it"), "{}", out);
}

/// The starters are api 2, and check says what an api-2 manifest holds.
#[test]
fn the_starters_are_api_2() {
    let d = scratch("api2-starters");
    ok(&d, &["new", "c2"]);
    ok(&d, &["new", "r2", "--lang", "rust"]);
    ok(&d, &["new", "p2", "--lang", "python"]);
    for p in ["c2", "r2", "p2"] {
        let out = ok(&d.join(p), &["check"]);
        assert!(out.contains(", api 2, ") && out.contains("0 equipment, 0 uses, 1 settings - the router takes it"), "{}", out);
        assert!(!out.contains("deprecated"), "{}", out);
    }
}

#[test]
fn check_without_a_project_could_not() {
    let d = scratch("empty");
    let o = run(&d, &["check"]);
    assert_eq!(o.status.code(), Some(2), "{}", says(&o));
    assert!(says(&o).contains("no app.toml"), "{}", says(&o));
}

// --- new --------------------------------------------------------------------

#[test]
fn new_refuses_what_the_router_or_cargo_would() {
    let d = scratch("new-refused");
    let o = run(&d, &["new", "a.b"]);
    assert_eq!(o.status.code(), Some(1), "{}", says(&o));
    assert!(says(&o).contains("not an App name"), "{}", says(&o));
    let o = run(&d, &["new", "pump@2", "--lang", "rust"]);
    assert_eq!(o.status.code(), Some(1), "{}", says(&o));
    assert!(says(&o).contains("not a cargo package name"), "{}", says(&o));
    // an App name the router takes, in C
    ok(&d, &["new", "pump@2"]);
    let o = run(&d, &["new", "pump@2"]);
    assert_eq!(o.status.code(), Some(2), "{}", says(&o));
    assert!(says(&o).contains("not empty"), "{}", says(&o));
    let o = run(&d, &["new", "x", "--lang", "go"]);
    assert_eq!(o.status.code(), Some(2), "{}", says(&o));
}

#[test]
fn new_writes_a_project_the_router_takes() {
    let d = scratch("new-files");
    ok(&d, &["new", "demo"]);
    for f in ["app.toml", "src/main.c", "include/tower.h", "README.md", ".gitignore"] {
        assert!(d.join("demo").join(f).is_file(), "C starter lacks {}", f);
    }
    assert_eq!(fs::read(d.join("demo/include/tower.h")).unwrap(), fs::read(sdk().join("tower.h")).unwrap());
    let main = fs::read_to_string(d.join("demo/src/main.c")).unwrap();
    assert!(main.contains("\"app.demo.uptime_s\"") && !main.contains("{{"), "{}", main);
    ok(&d, &["new", "demo-rs", "--lang", "rust"]);
    for f in ["app.toml", "Cargo.toml", "src/lib.rs", "vendor/tower-app/Cargo.toml", "vendor/tower-app/src/lib.rs"] {
        assert!(d.join("demo-rs").join(f).is_file(), "Rust starter lacks {}", f);
    }
    assert_eq!(
        fs::read(d.join("demo-rs/vendor/tower-app/src/lib.rs")).unwrap(),
        fs::read(sdk().join("rust/src/lib.rs")).unwrap()
    );
    let out = ok(&d.join("demo-rs"), &["check"]);
    assert!(out.contains("demo-rs 0.1.0"), "{}", out);
    ok(&d, &["new", "demo-py", "--lang", "python"]);
    for f in ["app.toml", "app.py", "README.md", ".gitignore"] {
        assert!(d.join("demo-py").join(f).is_file(), "Python starter lacks {}", f);
    }
    let main = fs::read_to_string(d.join("demo-py/app.py")).unwrap();
    assert!(main.contains("\"app.demo-py.uptime_s\"") && !main.contains("{{"), "{}", main);
    let out = ok(&d.join("demo-py"), &["check"]);
    assert!(out.contains("demo-py 0.1.0, api 2, memory_pages 8"), "{}", out);
}

/// What every Python App's module carries besides the author's code -
/// MicroPython, wasi-libc (with musl's notice) and the SDK's glue - and so
/// what a new Python project carries, byte for byte the SDK's copies.
#[test]
fn a_python_project_carries_the_licences_of_what_its_module_holds() {
    let d = scratch("py-licences");
    ok(&d, &["new", "lp", "--lang", "python"]);
    for f in ["micropython.txt", "wasi-libc.txt", "musl.txt"] {
        assert_eq!(fs::read(d.join("lp/licenses").join(f)).unwrap(), fs::read(sdk().join("python/licenses").join(f)).unwrap(), "{}", f);
    }
    assert_eq!(fs::read(d.join("lp/licenses/LICENSE")).unwrap(), fs::read(sdk().join("LICENSE")).unwrap());
    assert_eq!(fs::read(d.join("lp/licenses/NOTICE")).unwrap(), fs::read(sdk().join("NOTICE")).unwrap());
    assert!(fs::read_to_string(d.join("lp/licenses/micropython.txt")).unwrap().contains("Damien P. George"));
    assert!(!fs::read_to_string(d.join("lp/app.py")).unwrap().contains("SPDX"), "app.py is the partner's");
}

/// The SDK's files a new project carries say their licence in their first
/// line, and the starter's own source - the partner's from then on - says
/// none (the SDK is Apache-2.0, Copyright Hillcrest, since 4 Dec 2026).
#[test]
fn new_projects_carry_the_sdk_licence_on_the_sdk_files_only() {
    const SPDX: &str = "SPDX-License-Identifier: Apache-2.0";
    let d = scratch("licence");
    ok(&d, &["new", "lc"]);
    ok(&d, &["new", "lr", "--lang", "rust"]);
    for f in ["lc/include/tower.h", "lr/vendor/tower.h", "lr/vendor/tower-app/src/lib.rs", "lr/vendor/tower-app/Cargo.toml"] {
        let text = fs::read_to_string(d.join(f)).unwrap();
        assert!(text.lines().next().unwrap_or("").contains(SPDX), "{} does not open with the SPDX line", f);
    }
    assert!(fs::read_to_string(d.join("lr/vendor/tower-app/Cargo.toml")).unwrap().contains("license = \"Apache-2.0\""));
    for f in ["lc/src/main.c", "lc/app.toml", "lr/src/lib.rs", "lr/Cargo.toml", "lr/app.toml"] {
        assert!(!fs::read_to_string(d.join(f)).unwrap().contains("SPDX"), "{} is the partner's, and carries a licence line", f);
    }
    for f in ["lc/README.md", "lr/README.md"] {
        assert!(fs::read_to_string(d.join(f)).unwrap().contains("Apache License 2.0"), "{} says nothing of the SDK files' licence", f);
    }
    // the licence and its NOTICE beside the SDK files in the NEW PROJECT,
    // byte for byte the SDK's (Apache-2.0 4(a), 4(d); review #3)
    for dir in ["lc/include", "lr/vendor"] {
        assert_eq!(fs::read(d.join(dir).join("LICENSE")).unwrap(), fs::read(sdk().join("LICENSE")).unwrap(), "{}/LICENSE", dir);
        assert_eq!(fs::read(d.join(dir).join("NOTICE")).unwrap(), fs::read(sdk().join("NOTICE")).unwrap(), "{}/NOTICE", dir);
    }
    assert!(fs::read_to_string(d.join("lc/include/NOTICE")).unwrap().contains("Copyright 2026 Hillcrest"));
}

// --- build, check, pack: the round trips ------------------------------------

#[test]
fn c_round_trip() {
    let d = scratch("c-trip");
    ok(&d, &["new", "trip"]);
    let p = d.join("trip");
    if !have("c") {
        return;
    }
    let out = ok(&p, &["build"]);
    assert!(out.contains("2 of 2 pages at start"), "{}", out);
    let out = ok(&p, &["check"]);
    assert!(out.contains("build/app.wasm: 2 of 2 pages at start - the router takes it"), "{}", out);
    ok(&p, &["pack"]);
    let tgz = p.join("dist/trip-0.1.0.tar.gz");
    bundle_is_whole(&tgz, "trip-0.1.0", &["app.toml", "app.wasm", "src/main.c", "include/tower.h", "include/LICENSE", "include/NOTICE", "SHA256SUMS"]);
    let first = fs::read(&tgz).unwrap();
    ok(&p, &["pack"]);
    assert_eq!(first, fs::read(&tgz).unwrap(), "pack is not deterministic");
}

/// A dev build's version (1.2.0-dev.41, Tower's dev channel, 2026-12-19)
/// is checked and packed like any other: the router's parser takes any
/// quoted version, and the bundle is named for it as written.
#[test]
fn a_dev_version_is_checked_and_packed_as_written() {
    let d = scratch("dev-trip");
    ok(&d, &["new", "devtrip"]);
    let p = d.join("devtrip");
    let toml = fs::read_to_string(p.join("app.toml")).unwrap();
    assert!(toml.contains("version = \"0.1.0\""), "{}", toml);
    fs::write(p.join("app.toml"), toml.replacen("version = \"0.1.0\"", "version = \"0.1.0-dev.41\"", 1)).unwrap();
    ok(&p, &["check"]);
    if !have("c") {
        return;
    }
    ok(&p, &["pack"]);
    bundle_is_whole(&p.join("dist/devtrip-0.1.0-dev.41.tar.gz"), "devtrip-0.1.0-dev.41", &["app.toml", "app.wasm", "SHA256SUMS"]);
}

#[test]
fn rust_round_trip() {
    let d = scratch("rust-trip");
    ok(&d, &["new", "trip-rs", "--lang", "rust"]);
    let p = d.join("trip-rs");
    if !have("rust") {
        return;
    }
    let out = ok(&p, &["build"]);
    assert!(out.contains("of 2 pages at start"), "{}", out);
    ok(&p, &["check"]);
    ok(&p, &["pack"]);
    bundle_is_whole(
        &p.join("dist/trip-rs-0.1.0.tar.gz"),
        "trip-rs-0.1.0",
        &["app.toml", "app.wasm", "Cargo.toml", "Cargo.lock", "src/lib.rs", "vendor/tower-app/src/lib.rs", "vendor/LICENSE", "vendor/NOTICE", "SHA256SUMS"],
    );
}

/// The committed sample is what `tower-app build` makes of its source:
/// build.sh and the command line are one build.
#[test]
fn tank_alarm_builds_to_its_committed_module() {
    let src = sdk().join("examples/tank-alarm");
    let d = scratch("tank").join("tank-alarm");
    copy_tree(&src, &d);
    if !have("c") {
        return;
    }
    ok(&d, &["build"]);
    assert_eq!(
        fs::read(d.join("build/app.wasm")).unwrap(),
        fs::read(src.join("tank-alarm.wasm")).unwrap(),
        "tower-app build of examples/tank-alarm is not the committed tank-alarm.wasm - run bash agent-c/apps-sdk/build.sh"
    );
    ok(&d, &["pack"]);
    let tgz = d.join("dist/tank-alarm-2.0.0.tar.gz");
    bundle_is_whole(&tgz, "tank-alarm-2.0.0", &["app.toml", "app.wasm", "src/main.c", "SHA256SUMS"]);
    // the committed module is a build output: the bundle's one app.wasm is pack's own build
    assert!(!bundle(&tgz).iter().any(|(p, _)| p.ends_with("tank-alarm.wasm")));
}

#[test]
fn python_round_trip() {
    let d = scratch("py-trip");
    ok(&d, &["new", "trip-py", "--lang", "python"]);
    let p = d.join("trip-py");
    if !have("python") {
        return;
    }
    let out = ok(&p, &["build"]);
    assert!(out.contains("8 of 8 pages at start") && out.contains("exception handling"), "{}", out);
    assert!(out.contains("imports tower.{"), "{}", out);
    let out = ok(&p, &["check"]);
    assert!(out.contains("build/app.wasm: 8 of 8 pages at start - the router takes it"), "{}", out);
    assert!(out.contains("edge-runtime 1.1 or newer"), "{}", out);
    ok(&p, &["pack"]);
    let tgz = p.join("dist/trip-py-0.1.0.tar.gz");
    bundle_is_whole(
        &tgz,
        "trip-py-0.1.0",
        &["app.toml", "app.wasm", "app.py", "licenses/micropython.txt", "licenses/wasi-libc.txt", "licenses/musl.txt", "licenses/LICENSE", "licenses/NOTICE", "SHA256SUMS"],
    );
    assert!(!bundle(&tgz).iter().any(|(p, _)| p.contains("app.mpy") || p.contains("app_py.c")), "a build file packed");
    let first = fs::read(&tgz).unwrap();
    ok(&p, &["pack"]);
    assert_eq!(first, fs::read(&tgz).unwrap(), "pack is not deterministic");
}

/// The network sample is what `tower-app build` makes of it, and its
/// module imports the network calls and exports app_on_net.
#[test]
fn level_post_builds_to_its_committed_module() {
    let src = sdk().join("examples/level-post");
    let d = scratch("level-post").join("level-post");
    copy_tree(&src, &d);
    let out = ok(&d, &["check"]);
    assert!(out.contains("api 3") && out.contains("1 network, 0 publish - the router takes it"), "{}", out);
    if !have("c") {
        return;
    }
    let out = ok(&d, &["build"]);
    assert!(out.contains("net_connect") && out.contains("imports the network calls"), "{}", out);
    assert_eq!(
        fs::read(d.join("build/app.wasm")).unwrap(),
        fs::read(src.join("level-post.wasm")).unwrap(),
        "tower-app build of examples/level-post is not the committed level-post.wasm - run bash agent-c/apps-sdk/build.sh"
    );
}

/// A Python App that lists [[network]] is linked with libtowerpy-net.a,
/// so its module imports the network calls and exports app_on_net; one
/// that does not imports none of them, and so installs on the routers it
/// did before (python/tower_py.c THE NETWORK).
#[test]
fn only_a_python_app_that_lists_network_imports_the_network_calls() {
    let d = scratch("py-net");
    ok(&d, &["new", "netpy", "--lang", "python"]);
    let p = d.join("netpy");
    if !have("python") {
        return;
    }
    let out = ok(&p, &["build"]);
    assert!(!out.contains("net_connect") && !out.contains("network calls"), "{}", out);
    let toml = fs::read_to_string(p.join("app.toml")).unwrap().replace("api = 2", "api = 3")
        + "\n[[network]]\nname = \"api\"\ndirection = \"out\"\nprotocol = \"tls\"\nhost = \"api.partner.example\"\nport = 443\npurpose = \"Send readings\"\n";
    fs::write(p.join("app.toml"), toml).unwrap();
    fs::write(
        p.join("app.py"),
        "import tower\n\nh = None\n\ndef tick():\n    global h\n    if h is None:\n        h = tower.net_connect(\"api\")\n\ndef on_net(handle, event, why):\n    if event == tower.CONNECTED:\n        tower.net_send(handle, b\"hello\")\n    elif event in (tower.CLOSED, tower.REFUSED):\n        tower.log(\"closed %d\" % why)\n",
    )
    .unwrap();
    let out = ok(&p, &["build"]);
    assert!(out.contains("net_connect") && out.contains("net_close"), "{}", out);
    assert!(out.contains("imports the network calls") && out.contains("edge-runtime 1.2.0 or newer"), "{}", out);
    let out = ok(&p, &["check"]);
    assert!(out.contains("1 network, 0 publish - the router takes it") && out.contains("imports the network calls"), "{}", out);
}

/// A Python App that lists [[publish]] is linked with libtowerpy-pub.a, so
/// its module imports publish and check says which runtime it needs; one
/// that lists none imports nothing of it (python/tower_py.c PUBLISH).
#[test]
fn only_a_python_app_that_lists_publish_imports_publish() {
    let d = scratch("py-pub");
    ok(&d, &["new", "pubpy", "--lang", "python"]);
    let p = d.join("pubpy");
    if !have("python") {
        return;
    }
    let out = ok(&p, &["build"]);
    assert!(!out.contains("imports publish"), "{}", out);
    let toml = fs::read_to_string(p.join("app.toml")).unwrap().replace("api = 2", "api = 3")
        + "\n[[publish]]\nkey = \"level\"\nlabel = \"Level\"\nevery = \"1m\"\n";
    fs::write(p.join("app.toml"), toml).unwrap();
    fs::write(p.join("app.py"), "import tower\n\nn = 0\n\ndef tick():\n    global n\n    n += 1\n    tower.publish(\"level\", n)\n").unwrap();
    let out = ok(&p, &["build"]);
    assert!(out.contains("publish") && out.contains("imports publish") && out.contains("edge-runtime 1.2.0 or newer"), "{}", out);
    let out = ok(&p, &["check"]);
    assert!(out.contains("0 network, 1 publish - the router takes it") && out.contains("imports publish"), "{}", out);
}

/// A C App that calls publish and lists no [[publish]] is refused by build
/// and check, as Tower refuses it (wasm_publish.one_app).
#[test]
fn a_module_that_publishes_with_no_publish_table_is_refused() {
    let d = scratch("c-pub-unlisted");
    ok(&d, &["new", "pubc", "--lang", "c"]);
    let p = d.join("pubc");
    if !have("c") {
        return;
    }
    let main = fs::read_to_string(p.join("src/main.c")).unwrap();
    let main = main.replacen("TOWER_EXPORT(app_tick) void app_tick(void)\n{\n", "TOWER_EXPORT(app_tick) void app_tick(void)\n{\n    tower_publish(\"level\", 1.0);\n", 1);
    assert!(main.contains("tower_publish"), "the starter's app_tick moved: {}", main);
    fs::write(p.join("src/main.c"), main).unwrap();
    let o = run(&p, &["build"]);
    assert_eq!(o.status.code(), Some(1), "build was not refused:
{}", says(&o));
    let out = says(&o);
    assert!(out.contains("imports publish and app.toml lists no [[publish]]"), "{}", out);
}

/// The committed Python sample is what `tower-app build` makes of it:
/// build.sh's py_build_into and the command line are one build.
#[test]
fn tank_alarm_py_builds_to_its_committed_module() {
    let src = sdk().join("examples/tank-alarm-py");
    let d = scratch("tank-py").join("tank-alarm-py");
    copy_tree(&src, &d);
    if !have("python") {
        return;
    }
    ok(&d, &["build"]);
    assert_eq!(
        fs::read(d.join("build/app.wasm")).unwrap(),
        fs::read(src.join("tank-alarm-py.wasm")).unwrap(),
        "tower-app build of examples/tank-alarm-py is not the committed tank-alarm-py.wasm - run bash agent-c/apps-sdk/build.sh"
    );
}

#[test]
fn build_refuses_python_that_does_not_compile_and_a_heap_too_small() {
    let d = scratch("py-refused");
    ok(&d, &["new", "badpy", "--lang", "python"]);
    let p = d.join("badpy");
    if !have("python") {
        return;
    }
    fs::write(p.join("app.py"), "import tower\ndef tick(:\n    pass\n").unwrap();
    let o = run(&p, &["build"]);
    assert_eq!(o.status.code(), Some(1), "{}", says(&o));
    assert!(says(&o).contains("SyntaxError") && says(&o).contains("app.py does not compile"), "{}", says(&o));
    assert!(!p.join("build/app.wasm").exists());
    fs::write(p.join("app.py"), "def tick():\n    pass\n").unwrap();
    let toml = fs::read_to_string(p.join("app.toml")).unwrap().replace("memory_pages = 8", "memory_pages = 2");
    fs::write(p.join("app.toml"), toml).unwrap();
    let o = run(&p, &["build"]);
    assert_eq!(o.status.code(), Some(1), "{}", says(&o));
    assert!(says(&o).contains("memory_pages 2 leaves Python no heap"), "{}", says(&o));
}

/// app.py's bytecode is linked into the module beside the heap, so the heap
/// is what memory_pages leaves after it (review of !751, Codex 4368): an App
/// with more bytecode than one page builds, and one whose bytecode
/// leaves no heap is refused in a sentence that names the bytecode.
#[test]
fn a_python_app_with_more_bytecode_than_a_page_builds() {
    let d = scratch("py-big");
    ok(&d, &["new", "bigpy", "--lang", "python"]);
    let p = d.join("bigpy");
    if !have("python") {
        return;
    }
    // About 100 KiB of string constants, which mpy-cross keeps in the
    // bytecode: four times what the one page beside the stack had room for.
    let mut src = String::from("import tower\nTABLE = (\n");
    for i in 0..400 {
        src.push_str(&format!("    \"{:03}{}\",\n", i, "x".repeat(250)));
    }
    src.push_str(")\n\ndef tick():\n    tower.tag_publish(\"app.bigpy.n\", len(TABLE))\n");
    fs::write(p.join("app.py"), &src).unwrap();
    let o = run(&p, &["build"]);
    assert_eq!(o.status.code(), Some(0), "{}", says(&o));
    assert!(p.join("build/app.wasm").exists());
    let toml = fs::read_to_string(p.join("app.toml")).unwrap().replace("memory_pages = 8", "memory_pages = 4");
    fs::write(p.join("app.toml"), toml).unwrap();
    let o = run(&p, &["build"]);
    assert_eq!(o.status.code(), Some(1), "{}", says(&o));
    assert!(says(&o).contains("memory_pages 4 leaves Python no heap") && says(&o).contains("of bytecode"), "{}", says(&o));
}

// --- build refuses what the host refuses ------------------------------------

#[test]
fn build_refuses_a_c_module_the_host_would() {
    let d = scratch("c-refused");
    ok(&d, &["new", "bad"]);
    let p = d.join("bad");
    if !have("c") {
        return;
    }
    // More memory at the start than app.toml allows.
    let toml = fs::read_to_string(p.join("app.toml")).unwrap().replace("memory_pages = 2", "memory_pages = 1");
    fs::write(p.join("app.toml"), &toml).unwrap();
    let o = run(&p, &["build"]);
    assert_eq!(o.status.code(), Some(1), "{}", says(&o));
    assert!(says(&o).contains("starts with 2 pages of memory (64 KiB each), and app.toml allows 1"), "{}", says(&o));
    assert!(!p.join("build/app.wasm").exists(), "a refused module was left to pack");
    // An import that is not the host API's.
    fs::write(p.join("app.toml"), toml.replace("memory_pages = 1", "memory_pages = 2")).unwrap();
    fs::write(
        p.join("src/extra.c"),
        "__attribute__((import_module(\"env\"), import_name(\"sleep\"))) void sleep_ms(int);\n\
         __attribute__((export_name(\"nap\"))) void nap(void) { sleep_ms(1); }\n",
    )
    .unwrap();
    let o = run(&p, &["build"]);
    assert_eq!(o.status.code(), Some(1), "{}", says(&o));
    assert!(says(&o).contains("imports env.sleep, which is not this host's API"), "{}", says(&o));
}

#[test]
fn build_refuses_a_rust_module_the_host_would() {
    let d = scratch("rust-refused");
    ok(&d, &["new", "bad-rs", "--lang", "rust"]);
    let p = d.join("bad-rs");
    if !have("rust") {
        return;
    }
    let lib = fs::read_to_string(p.join("src/lib.rs")).unwrap();
    fs::write(
        p.join("src/lib.rs"),
        format!(
            "{}\n#[link(wasm_import_module = \"wasi_snapshot_preview1\")]\nextern \"C\" {{ fn sched_yield() -> i32; }}\n\
             #[no_mangle]\npub extern \"C\" fn app_on_tag(_h: i32, _n: i32, _v: f64, _q: i32) {{ unsafe {{ sched_yield(); }} }}\n",
            lib
        ),
    )
    .unwrap();
    let o = run(&p, &["build"]);
    assert_eq!(o.status.code(), Some(1), "{}", says(&o));
    assert!(says(&o).contains("imports wasi_snapshot_preview1.sched_yield"), "{}", says(&o));
}

// --- the !573 review's cases ----------------------------------------------------

/// Built and packed from the PARENT directory: cargo runs inside the
/// project, so a relative --target-dir would land a directory deeper and the
/// copy would take nothing, or an older module (review #2).
#[test]
fn a_rust_project_builds_and_packs_from_its_parent_directory() {
    let d = scratch("rust-parent");
    ok(&d, &["new", "kid", "--lang", "rust"]);
    if !have("rust") {
        return;
    }
    let out = ok(&d, &["build", "kid"]);
    assert!(out.contains("pages at start"), "{}", out);
    assert!(!d.join("kid/kid").exists(), "cargo wrote a nested kid/kid/target");
    // a later build from the parent takes THIS source, not a module left over
    let lib = fs::read_to_string(d.join("kid/src/lib.rs")).unwrap();
    fs::write(d.join("kid/src/lib.rs"), lib.replace("\"started\"", "\"started again\"")).unwrap();
    ok(&d, &["pack", "kid"]);
    let built = fs::read(d.join("kid/build/app.wasm")).unwrap();
    let packed = bundle(&d.join("kid/dist/kid-0.1.0.tar.gz"));
    let w = &packed.iter().find(|(p, _)| p.ends_with("/app.wasm")).unwrap().1;
    assert_eq!(&built, w);
    assert!(built.windows(13).any(|x| x == b"started again"), "the packed module is not the edited source's build");
}

/// An executable keeps its bit in the bundle, and an unpacked bundle's old
/// SHA256SUMS is not packed as source (review #6, #7).
#[cfg(unix)]
#[test]
fn pack_keeps_exec_bits_and_writes_its_own_sums() {
    use std::os::unix::fs::PermissionsExt;
    let d = scratch("pack-modes");
    ok(&d, &["new", "modes", "--lang", "rust"]);
    let p = d.join("modes");
    if !have("rust") {
        return;
    }
    fs::create_dir_all(p.join("tools")).unwrap();
    fs::write(p.join("tools/gen.sh"), "#!/bin/sh\necho hi\n").unwrap();
    fs::set_permissions(p.join("tools/gen.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(p.join("SHA256SUMS"), "0000  stale\n").unwrap();
    ok(&p, &["pack"]);
    let f = fs::File::open(p.join("dist/modes-0.1.0.tar.gz")).unwrap();
    let mut a = tar::Archive::new(flate2::read::GzDecoder::new(f));
    let mut modes = std::collections::BTreeMap::new();
    let mut sums = String::new();
    for e in a.entries().unwrap() {
        let mut e = e.unwrap();
        let path = e.path().unwrap().to_string_lossy().into_owned();
        modes.insert(path.clone(), e.header().mode().unwrap());
        if path.ends_with("/SHA256SUMS") {
            e.read_to_string(&mut sums).unwrap();
        }
    }
    assert_eq!(modes["modes-0.1.0/tools/gen.sh"], 0o755, "{:?}", modes);
    assert_eq!(modes["modes-0.1.0/app.toml"], 0o644, "{:?}", modes);
    assert_eq!(modes.keys().filter(|k| k.ends_with("SHA256SUMS")).count(), 1, "{:?}", modes);
    assert!(!sums.contains("stale") && sums.contains("  tools/gen.sh"), "{}", sums);
}

/// A build/app.wasm that is there and cannot be read is a check that did not
/// happen, not "not built" (review #5).
#[test]
fn check_could_not_read_a_module_that_is_there() {
    let d = scratch("unreadable");
    ok(&d, &["new", "u"]);
    fs::create_dir_all(d.join("u/build/app.wasm")).unwrap();
    let o = run(&d.join("u"), &["check"]);
    assert_eq!(o.status.code(), Some(2), "{}", says(&o));
    assert!(says(&o).contains("cannot read"), "{}", says(&o));
}

// --- !573's follow-ups ----------------------------------------------------------

/// The crate a new Rust project vendors runs its own tests there: they read
/// tower.h at ../../tower.h, which `new` writes as vendor/tower.h
/// (follow-up 2). Host tests only, so no wasm target is needed.
#[test]
fn the_vendored_crate_tests_pass_in_a_new_project() {
    let d = scratch("vendored-tests");
    ok(&d, &["new", "vt", "--lang", "rust"]);
    assert_eq!(fs::read(d.join("vt/vendor/tower.h")).unwrap(), fs::read(sdk().join("tower.h")).unwrap());
    let o = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .current_dir(d.join("vt"))
        .args(["test", "-q", "-p", "tower-app"])
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", says(&o));
    assert!(says(&o).contains("test result: ok"), "{}", says(&o));
}

/// A [lib] renamed after a good build: cargo makes another file, and the
/// old app.wasm is not copied as this source's module (follow-up 3).
#[test]
fn a_stale_module_is_never_copied() {
    let d = scratch("stale");
    ok(&d, &["new", "stale", "--lang", "rust"]);
    let p = d.join("stale");
    if !have("rust") {
        return;
    }
    ok(&p, &["build"]);
    let toml = fs::read_to_string(p.join("Cargo.toml")).unwrap().replace("name = \"app\"", "name = \"other\"");
    fs::write(p.join("Cargo.toml"), toml).unwrap();
    let o = run(&p, &["build"]);
    assert_eq!(o.status.code(), Some(2), "{}", says(&o));
    assert!(says(&o).contains("cargo built no"), "{}", says(&o));
    assert!(!p.join("build/app.wasm").exists(), "a module was left in build/");
}

/// check reads build/app.wasm as the host does: a FIFO there is refused,
/// not waited on, and a module over 4 MiB is refused unread (follow-up 4).
#[cfg(unix)]
#[test]
fn check_refuses_a_fifo_and_a_huge_module_unread() {
    let d = scratch("fifo");
    ok(&d, &["new", "f"]);
    let p = d.join("f");
    fs::create_dir_all(p.join("build")).unwrap();
    let path = std::ffi::CString::new(p.join("build/app.wasm").to_str().unwrap()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o644) }, 0);
    let mut child = Command::new(BIN)
        .current_dir(&p)
        .arg("check")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() > until {
            let _ = child.kill();
            panic!("check blocked on a FIFO named build/app.wasm");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let o = child.wait_with_output().unwrap();
    assert_eq!(o.status.code(), Some(2), "{}", says(&o));
    assert!(says(&o).contains("not a regular file"), "{}", says(&o));

    fs::remove_file(p.join("build/app.wasm")).unwrap();
    fs::write(p.join("build/app.wasm"), vec![0u8; 4 * 1024 * 1024 + 1]).unwrap();
    let o = run(&p, &["check"]);
    assert_eq!(o.status.code(), Some(1), "{}", says(&o));
    assert!(says(&o).contains("more than 4194304 bytes"), "{}", says(&o));
}

/// A file name that is not UTF-8 is refused by pack, never converted into
/// a name another file may already have (follow-up 7). Linux only: macOS
/// file systems refuse such names themselves.
#[cfg(target_os = "linux")]
#[test]
fn pack_refuses_a_name_that_is_not_utf8() {
    use std::os::unix::ffi::OsStrExt;
    let d = scratch("utf8");
    ok(&d, &["new", "u8", "--lang", "rust"]);
    let p = d.join("u8");
    if !have("rust") {
        return;
    }
    fs::write(p.join(std::ffi::OsStr::from_bytes(b"notes-\xff.txt")), "x").unwrap();
    let o = run(&p, &["pack"]);
    assert_eq!(o.status.code(), Some(1), "{}", says(&o));
    assert!(says(&o).contains("is not UTF-8"), "{}", says(&o));
}

// --- the rest -----------------------------------------------------------------

fn submit(dir: &Path, env: &[(&str, &str)], args: &[&str]) -> Output {
    let mut c = Command::new(BIN);
    c.current_dir(dir).arg("submit").args(args).env_remove("TOWER_APP_KEY").env_remove("TOWER_APP_URL");
    for (k, v) in env {
        c.env(k, v);
    }
    c.output().expect("tower-app runs")
}

/// K6a: submit asks for its Tower and its key BEFORE it builds anything,
/// sends only over HTTPS (or to this machine), and could-not is 2.
#[test]
fn submit_wants_a_tower_and_a_key_first() {
    let d = scratch("submit-first");
    let o = submit(&d, &[], &[]);
    assert_eq!(o.status.code(), Some(2), "{}", says(&o));
    assert!(says(&o).contains("which Tower? Pass --tower"), "{}", says(&o));
    let o = submit(&d, &[("TOWER_APP_KEY", "tak_00")], &["--tower", "http://tower.example"]);
    assert_eq!(o.status.code(), Some(2), "{}", says(&o));
    assert!(says(&o).contains("is not an https:// address"), "{}", says(&o));
    let o = submit(&d, &[("TOWER_APP_URL", "https://tower.example")], &[]);
    assert_eq!(o.status.code(), Some(2), "{}", says(&o));
    assert!(says(&o).contains("TOWER_APP_KEY does not hold a key"), "{}", says(&o));
}

/// K6a: submit packs and hands curl the bundle, the key on curl's STDIN
/// and never on its command line, and prints Tower's answer. A stand-in
/// curl first on PATH records what it was given and answers as Tower
/// would.
#[cfg(unix)]
#[test]
fn submit_sends_the_bundle_with_the_key_on_stdin() {
    // A Rust starter, not a C one: test:apps-sdk has Rust's wasm32 target
    // and no wasi-sdk (TOWER_APP_TEST_REQUIRE=rust,run), and a C project
    // returned here before asserting anything - cargo still said "ok"
    // (MR !646's review, ask 2).
    use std::os::unix::fs::PermissionsExt;
    let d = scratch("submit-send");
    ok(&d, &["new", "sent", "--lang", "rust"]);
    let p = d.join("sent");
    if !have("rust") {
        return;
    }
    let bin = d.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let curl = bin.join("curl");
    fs::write(
        &curl,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > {d}/args\ncat > {d}/stdin\npwd > {d}/cwd\nprintf '%s\\n201' '{{\"app\":\"sent\",\"version\":\"0.1.0\",\"state\":\"checks_running\",\"state_label\":\"Checks running\",\"page\":\"https://t/admin/my-apps/\"}}'\n",
            d = d.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let o = submit(&p, &[("PATH", &path), ("TOWER_APP_KEY", "tak_feed"), ("TOWER_APP_URL", "https://t/")], &[]);
    assert_eq!(o.status.code(), Some(0), "{}", says(&o));
    assert!(says(&o).contains("sent sent 0.1.0: Checks running. Follow it on My Apps: https://t/admin/my-apps/"), "{}", says(&o));
    let args = fs::read_to_string(d.join("args")).unwrap();
    assert!(!args.contains("tak_feed"), "the key is on curl's command line:\n{}", args);
    assert!(args.contains("bundle=@sent-0.1.0.tar.gz;type=application/gzip"), "{}", args);
    assert!(args.contains("https://t/api/v1/apps/submissions"), "{}", args);
    assert_eq!(fs::read_to_string(d.join("stdin")).unwrap(), "header = \"Authorization: Bearer tak_feed\"\n");
    assert!(fs::read_to_string(d.join("cwd")).unwrap().trim().ends_with("sent/dist"));
    bundle_is_whole(&p.join("dist/sent-0.1.0.tar.gz"), "sent-0.1.0", &["app.toml", "app.wasm", "SHA256SUMS", "Cargo.toml", "Cargo.lock", "src/lib.rs"]);
}

/// K6d: submit --no-source sends app.toml and app.wasm alone, and says so
/// in the request's no_source field - Tower then runs the manifest checks
/// only and offers the version to the partner's own customers.
#[cfg(unix)]
#[test]
fn submit_no_source_sends_the_module_and_manifest_alone() {
    use std::os::unix::fs::PermissionsExt;
    let d = scratch("submit-no-source");
    ok(&d, &["new", "kept", "--lang", "rust"]);
    let p = d.join("kept");
    if !have("rust") {
        return;
    }
    let bin = d.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let curl = bin.join("curl");
    fs::write(
        &curl,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > {d}/args\ncat > /dev/null\nprintf '%s\\n201' '{{\"app\":\"kept\",\"version\":\"0.1.0\",\"state\":\"waiting_review\",\"state_label\":\"Waiting for review\",\"page\":\"https://t/admin/my-apps/\"}}'\n",
            d = d.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let o = submit(&p, &[("PATH", &path), ("TOWER_APP_KEY", "tak_feed"), ("TOWER_APP_URL", "https://t/")], &["--no-source"]);
    assert_eq!(o.status.code(), Some(0), "{}", says(&o));
    let args = fs::read_to_string(d.join("args")).unwrap();
    assert!(args.contains("no_source=1"), "{}", args);
    let kept = p.join("dist/kept-0.1.0.tar.gz");
    bundle_is_whole(&kept, "kept-0.1.0", &["app.toml", "app.wasm", "screen.toml", "SHA256SUMS"]);
    let names: Vec<String> = bundle(&kept).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names.len(), 4, "app.toml, app.wasm, screen.toml (words for Tower, not source) and their sums, and no more: {:?}", names);
}

/// A Python App sent without source carries its licenses/ as `pack` does:
/// its module holds MicroPython, wasi-libc and musl. Its app.py stays.
#[cfg(unix)]
#[test]
fn submit_no_source_carries_a_python_apps_licenses() {
    use std::os::unix::fs::PermissionsExt;
    let d = scratch("submit-no-source-py");
    ok(&d, &["new", "kept-py", "--lang", "python"]);
    let p = d.join("kept-py");
    if !have("python") {
        return;
    }
    let bin = d.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let curl = bin.join("curl");
    fs::write(
        &curl,
        "#!/bin/sh\ncat > /dev/null\nprintf '%s\\n201' '{\"app\":\"kept-py\",\"version\":\"0.1.0\",\"state\":\"waiting_review\",\"state_label\":\"Waiting for review\",\"page\":\"https://t/admin/my-apps/\"}'\n",
    )
    .unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let o = submit(&p, &[("PATH", &path), ("TOWER_APP_KEY", "tak_feed"), ("TOWER_APP_URL", "https://t/")], &["--no-source"]);
    assert_eq!(o.status.code(), Some(0), "{}", says(&o));
    bundle_is_whole(
        &p.join("dist/kept-py-0.1.0.tar.gz"),
        "kept-py-0.1.0",
        &["app.toml", "app.wasm", "screen.toml", "licenses/micropython.txt", "licenses/wasi-libc.txt", "licenses/musl.txt", "licenses/LICENSE", "licenses/NOTICE", "SHA256SUMS"],
    );
    let names: Vec<String> = bundle(&p.join("dist/kept-py-0.1.0.tar.gz")).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names.len(), 9, "app.toml, app.wasm, screen.toml (words for Tower, not source), the licenses and their sums, and no more: {:?}", names);
}
