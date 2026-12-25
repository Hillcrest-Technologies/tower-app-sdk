//! A Tower App project on disk, and what each command does to it.
//!
//! A PROJECT is a directory with app.toml beside its source: a C one has
//! src/*.c (and include/, which `new` puts tower.h in), a Rust one has
//! Cargo.toml (a cdylib whose lib is named "app") and vendor/tower-app/, a
//! Python one has app.py (and licenses/). `build` writes build/app.wasm;
//! `pack` writes dist/. Which language is decided by Cargo.toml being
//! there, then app.py.
use crate::{could_not, manifest, module, preview, refused, screen, version, Fail};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    C,
    Rust,
    Python,
}

impl Lang {
    pub fn name(self) -> &'static str {
        match self {
            Lang::C => "C",
            Lang::Rust => "Rust",
            Lang::Python => "Python",
        }
    }
}

/// The SDK this binary carries, byte for byte.
pub const TOWER_H: &str = include_str!("../../tower.h");
const APP_TOML: &str = include_str!("../../templates/app.toml");
/// The same for every language: Tower reads it, not the App.
const SCREEN_TOML: &str = include_str!("../../templates/screen.toml");
const C_MAIN: &str = include_str!("../../templates/c/src/main.c");
const C_README: &str = include_str!("../../templates/c/README.md");
const C_GITIGNORE: &str = include_str!("../../templates/c/gitignore");
const RS_CARGO: &str = include_str!("../../templates/rust/Cargo.toml");
const RS_LIB: &str = include_str!("../../templates/rust/src/lib.rs");
const RS_README: &str = include_str!("../../templates/rust/README.md");
const RS_GITIGNORE: &str = include_str!("../../templates/rust/gitignore");
const CRATE_CARGO: &str = include_str!("../../rust/Cargo.toml");
const CRATE_LIB: &str = include_str!("../../rust/src/lib.rs");
/// The SDK's licence and notice: `new` puts them beside the SDK files it
/// copies into a project, so a project - and a bundle `pack` makes of it -
/// carries the text Apache-2.0 4(a) and 4(d) ask a redistributor to pass on
/// (MR !582 review #3).
const LICENSE: &str = include_str!("../../LICENSE");
const NOTICE: &str = include_str!("../../NOTICE");
const PY_APP_TOML: &str = include_str!("../../templates/python/app.toml");
const PY_MAIN: &str = include_str!("../../templates/python/app.py");
const PY_README: &str = include_str!("../../templates/python/README.md");
const PY_GITIGNORE: &str = include_str!("../../templates/python/gitignore");
/// What every Python App's app.wasm carries besides the author's code, and
/// so what a new Python project carries beside it: MicroPython and
/// wasi-libc are MIT (musl's notice with wasi-libc's), and the SDK's glue
/// (python/tower_py.c) is the SDK's Apache-2.0.
const PY_LICENSES: &[(&str, &str)] = &[
    ("licenses/micropython.txt", include_str!("../../python/licenses/micropython.txt")),
    ("licenses/wasi-libc.txt", include_str!("../../python/licenses/wasi-libc.txt")),
    ("licenses/musl.txt", include_str!("../../python/licenses/musl.txt")),
];

/// The C build, word for word agent-c/apps-sdk/build.sh's FLAGS (without
/// its -I, which is the project's here): no libc, no WASI, an 8 KiB stack
/// and two pages at the start. --compress-relocations writes each
/// call_indirect's table index as the one byte the router's engine reads
/// (module.rs padded_table_index); without it a function pointer makes a
/// module the router refuses. tests/cli.rs holds the two equal, so the
/// committed samples are what `tower-app build` makes of their source.
/// tower.h's head comment shows the same build, less -fno-builtin and the
/// --max-memory cap, which change nothing the host checks.
pub const C_FLAGS: &[&str] = &[
    "--target=wasm32-wasip1",
    "-O2",
    "-nostdlib",
    "-ffreestanding",
    "-fno-builtin",
    "-Wl,--no-entry",
    "-Wl,-z,stack-size=8192",
    "-Wl,--initial-memory=131072",
    "-Wl,--max-memory=4194304",
    "-Wl,--compress-relocations",
    "-Wl,--strip-all",
];

/// The same limits for a Rust App, as linker arguments to rustc on
/// wasm32-unknown-unknown (no WASI to begin with; a cdylib has no entry).
pub const RUST_LINK_ARGS: &[&str] = &[
    "-zstack-size=8192",
    "--initial-memory=131072",
    "--max-memory=4194304",
    "--compress-relocations",
    "--strip-all",
];

pub const RUST_TARGET: &str = "wasm32-unknown-unknown";

/// A Python App's link (python/build.sh made the library): no start files,
/// so the module has no _start or _initialize and tower_py.c's app_init
/// runs the constructors itself; a 64 KiB stack, tower_py.c's
/// TOWER_PY_STACK; libsetjmp, whose __wasm_longjmp is MicroPython's raise.
/// The two --exports are what pulls tower_py.o out of the archive: nothing
/// in the generated file refers to it, so without them the linker leaves
/// it out and the module exports nothing.
/// No --allow-undefined: a symbol nothing defines fails the link instead of
/// becoming an import the router refuses. The memory flags are added per
/// App (py_memory).
pub const PY_LINK_FLAGS: &[&str] = &[
    "--target=wasm32-wasip1",
    "-O2",
    "-nostartfiles",
    "-Wl,--no-entry",
    "-Wl,-z,stack-size=65536",
    "-Wl,--export=app_init",
    "-Wl,--export=app_tick",
    "-Wl,--compress-relocations",
    "-Wl,--strip-all",
];

/// The pages a Python App's module needs besides its heap and app.py's
/// bytecode: the stack and the interpreter's own data. The heap is the rest
/// of memory_pages less the bytecode (py_heap).
pub const PY_OVERHEAD_PAGES: i32 = 2;
/// The smallest heap worth starting MicroPython with.
pub const PY_MIN_HEAP: i64 = 64 * 1024;

fn io(what: &str, p: &Path, e: std::io::Error) -> Fail {
    could_not(format!("cannot {} {}: {}", what, p.display(), e))
}

pub fn lang_of(dir: &Path) -> Result<Lang, Fail> {
    if !dir.join("app.toml").is_file() {
        return Err(could_not(format!(
            "{} has no app.toml - not a Tower App project (tower-app new <name> makes one)",
            dir.display()
        )));
    }
    Ok(if dir.join("Cargo.toml").is_file() {
        Lang::Rust
    } else if dir.join("app.py").is_file() {
        Lang::Python
    } else {
        Lang::C
    })
}

/// app.toml, by the router's parser.
fn manifest_of(dir: &Path) -> Result<manifest::Summary, Fail> {
    manifest::load(&dir.join("app.toml")).map_err(refused)
}

/// app.toml, by the router's parser, with a version Tower can package
/// (version.rs): what check, pack and submit ask. Build, preview and run
/// take any version the router takes, so an App still runs on the desk.
fn sendable_manifest_of(dir: &Path) -> Result<manifest::Summary, Fail> {
    let m = manifest_of(dir)?;
    match version::problem(&m.version) {
        Some(why) => Err(refused(why)),
        None => Ok(m),
    }
}

/// screen.toml's bytes and what it declares (screen.rs), or None for an App
/// that has none - which is not a fault: the file is optional.
fn screen_of(dir: &Path, m: &manifest::Summary) -> Result<Option<(Vec<u8>, screen::Counts)>, Fail> {
    let p = dir.join("screen.toml");
    let b = match fs::read(&p) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io("read", &p, e)),
    };
    let text = std::str::from_utf8(&b).map_err(|_| refused("screen.toml is not UTF-8"))?;
    let toml = dir.join("app.toml");
    let app = fs::read_to_string(&toml).map_err(|e| io("read", &toml, e))?;
    let counts = screen::check(text, &app, m.api).map_err(refused)?;
    Ok(Some((b, counts)))
}

/// `tower-app preview`: both files held to `check`'s rules, then the App's
/// screens as text (preview.rs).
pub fn preview(dir: &Path) -> Result<(), Fail> {
    if !dir.join("app.toml").exists() {
        return Err(could_not(format!("{} has no app.toml", dir.display())));
    }
    let m = manifest_of(dir)?;
    if m.api < 2 {
        return Err(refused("preview needs app.toml to say api 2 or 3"));
    }
    let toml = dir.join("app.toml");
    let app = fs::read_to_string(&toml).map_err(|e| io("read", &toml, e))?;
    let screen = screen_of(dir, &m)?.map(|(b, _)| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    print!("{}", preview::draw(&m.name, &m.version, &app, &screen).map_err(refused)?);
    Ok(())
}

/// `check`'s line: what the file declares.
fn screen_line(c: &screen::Counts) -> String {
    let some = |n: usize, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 {}", one)),
        n => Some(format!("{} {}", n, many)),
    };
    let parts: Vec<String> = [
        c.start.then(|| "a start switch".to_string()),
        some(c.advanced, "advanced setting", "advanced settings"),
        some(c.limits, "limit", "limits"),
        some(c.shown, "value at the top", "values at the top"),
        some(c.says, "state sentence", "state sentences"),
        some(c.profiles, "profile", "profiles"),
    ]
    .into_iter()
    .flatten()
    .collect();
    if parts.is_empty() {
        return "screen.toml: nothing declared - Tower takes it".into();
    }
    format!("screen.toml: {} - Tower takes it", parts.join(", "))
}

// --- new ---------------------------------------------------------------

fn cargo_name_ok(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some(f) if f.is_ascii_alphabetic())
        && c.all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

pub fn new(name: &str, lang: Lang, dir: &Path) -> Result<(), Fail> {
    if !manifest::name_valid(name) {
        return Err(refused(format!(
            "{} is not an App name: 1 to 59 of letters, digits, _ @ + and - (the router's rule)",
            name
        )));
    }
    if lang == Lang::Rust && !cargo_name_ok(name) {
        return Err(refused(format!(
            "{} is an App name but not a cargo package name: for a Rust App, start with a letter and use letters, digits, _ and -",
            name
        )));
    }
    if dir.exists() && fs::read_dir(dir).map(|mut d| d.next().is_some()).unwrap_or(true) {
        return Err(could_not(format!("{} is there already and not empty", dir.display())));
    }
    let fill = |t: &str| t.replace("{{name}}", name);
    let mut files: Vec<(&str, String)> =
        vec![("app.toml", fill(if lang == Lang::Python { PY_APP_TOML } else { APP_TOML })), ("screen.toml", fill(SCREEN_TOML))];
    match lang {
        Lang::C => {
            files.push(("src/main.c", fill(C_MAIN)));
            files.push(("include/tower.h", TOWER_H.to_string()));
            files.push(("include/LICENSE", LICENSE.to_string()));
            files.push(("include/NOTICE", NOTICE.to_string()));
            files.push(("README.md", fill(C_README)));
            files.push((".gitignore", C_GITIGNORE.to_string()));
        }
        Lang::Rust => {
            files.push(("Cargo.toml", fill(RS_CARGO)));
            files.push(("src/lib.rs", fill(RS_LIB)));
            files.push(("vendor/tower-app/Cargo.toml", CRATE_CARGO.to_string()));
            files.push(("vendor/tower-app/src/lib.rs", CRATE_LIB.to_string()));
            // Where the crate's own test reads it (include_str!
            // "../../tower.h" from src/), so `cargo test -p tower-app` in the
            // project holds the vendored copy to the header too (!573
            // follow-up 2). Also the numbers' one source, beside the crate.
            files.push(("vendor/tower.h", TOWER_H.to_string()));
            files.push(("vendor/LICENSE", LICENSE.to_string()));
            files.push(("vendor/NOTICE", NOTICE.to_string()));
            files.push(("README.md", fill(RS_README)));
            files.push((".gitignore", RS_GITIGNORE.to_string()));
        }
        Lang::Python => {
            files.push(("app.py", fill(PY_MAIN)));
            for (rel, text) in PY_LICENSES {
                files.push((rel, text.to_string()));
            }
            files.push(("licenses/LICENSE", LICENSE.to_string()));
            files.push(("licenses/NOTICE", NOTICE.to_string()));
            files.push(("README.md", fill(PY_README)));
            files.push((".gitignore", PY_GITIGNORE.to_string()));
        }
    }
    for (rel, body) in &files {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).map_err(|e| io("make", parent, e))?;
        }
        fs::write(&p, body).map_err(|e| io("write", &p, e))?;
    }
    // The starter must be one the router takes: a name that passes the
    // name rule can still make a manifest it refuses only if the template
    // is wrong, and that is this SDK's bug to report, not the author's.
    let m = manifest_of(dir).map_err(|Fail(_, s)| refused(format!("the starter's app.toml is refused ({}) - an SDK bug", s)))?;
    println!(
        "made {} ({}) in {}\n  next: cd {} && tower-app build && tower-app check",
        m.name,
        lang.name(),
        dir.display(),
        dir.display()
    );
    Ok(())
}

// --- build -------------------------------------------------------------

fn c_sources(dir: &Path) -> Result<Vec<PathBuf>, Fail> {
    fn walk(d: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
        for e in fs::read_dir(d)? {
            let p = e?.path();
            if p.is_dir() {
                walk(&p, out)?;
            } else if p.extension().map(|x| x == "c").unwrap_or(false) {
                out.push(p);
            }
        }
        Ok(())
    }
    let src = dir.join("src");
    let mut v = Vec::new();
    if src.is_dir() {
        walk(&src, &mut v).map_err(|e| io("read", &src, e))?;
    }
    v.sort();
    if v.is_empty() {
        return Err(refused(format!("{} has no C source under src/", dir.display())));
    }
    Ok(v)
}

pub fn wasi_sdk() -> PathBuf {
    std::env::var_os("WASI_SDK").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/opt/wasi-sdk"))
}

fn build_c(dir: &Path, out: &Path) -> Result<(), Fail> {
    let wasi = wasi_sdk();
    let clang = wasi.join("bin").join(format!("clang{}", std::env::consts::EXE_SUFFIX));
    if !clang.is_file() {
        return Err(could_not(format!(
            "no wasi-sdk at {} (set WASI_SDK): a C App is built with wasi-sdk's clang",
            wasi.display()
        )));
    }
    // The SDK's tower.h, from this binary, behind the project's include/:
    // a project that keeps its own copy builds against that copy.
    let sdk_inc = dir.join("build").join(".sdk");
    fs::create_dir_all(&sdk_inc).map_err(|e| io("make", &sdk_inc, e))?;
    fs::write(sdk_inc.join("tower.h"), TOWER_H).map_err(|e| io("write", &sdk_inc, e))?;
    let mut cmd = Command::new(&clang);
    cmd.args(C_FLAGS);
    if dir.join("include").is_dir() {
        cmd.arg(format!("-I{}", dir.join("include").display()));
    }
    cmd.arg(format!("-I{}", sdk_inc.display()));
    cmd.arg("-o").arg(out);
    cmd.args(c_sources(dir)?);
    let st = cmd.status().map_err(|e| could_not(format!("cannot run {}: {}", clang.display(), e)))?;
    if !st.success() {
        return Err(refused("the C build failed (clang's message is above)"));
    }
    Ok(())
}

/// Whether the wasm32 standard library is there FOR THIS PROJECT: rustc run
/// in its directory, so a rust-toolchain.toml there picks the toolchain the
/// question is about, as it picks the one cargo builds with (!573
/// follow-up 5).
pub fn rust_target_installed(dir: &Path) -> bool {
    let out = Command::new(std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into()))
        .current_dir(dir)
        .args(["--print", "target-libdir", "--target", RUST_TARGET])
        .output();
    match out {
        Ok(o) if o.status.success() => Path::new(String::from_utf8_lossy(&o.stdout).trim()).is_dir(),
        _ => false,
    }
}

fn build_rust(dir: &Path, out: &Path) -> Result<(), Fail> {
    if !rust_target_installed(dir) {
        return Err(could_not(format!(
            "no Rust standard library for {} here: rustup target add {}",
            RUST_TARGET, RUST_TARGET
        )));
    }
    let target_dir = dir.join("target");
    let built = target_dir.join(RUST_TARGET).join("release").join("app.wasm");
    // Gone before cargo runs: a [lib] renamed after a good build leaves the
    // old module here, and a build that makes another file must not have
    // it copied as this source's (!573 follow-up 3).
    match fs::remove_file(&built) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io("remove", &built, e)),
        _ => {}
    }
    let flags: Vec<String> = RUST_LINK_ARGS.iter().map(|a| format!("-Clink-arg={}", a)).collect();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let st = Command::new(&cargo)
        .current_dir(dir)
        .args(["build", "--release", "--target", RUST_TARGET, "--target-dir"])
        .arg(&target_dir)
        // The App's own limits, whatever RUSTFLAGS or a .cargo/config say:
        // CARGO_ENCODED_RUSTFLAGS is the one cargo reads before both.
        .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\u{1f}"))
        .env_remove("RUSTFLAGS")
        .status()
        .map_err(|e| could_not(format!("cannot run {}: {}", cargo, e)))?;
    if !st.success() {
        return Err(refused("the Rust build failed (cargo's message is above)"));
    }
    fs::copy(&built, out).map_err(|e| {
        could_not(format!(
            "cargo built no {} ({}): is Cargo.toml's [lib] still name = \"app\", crate-type = [\"cdylib\"]?",
            built.display(),
            e
        ))
    })?;
    Ok(())
}

/// Where python/build.sh's output is: TOWER_PY, or the SDK image's.
pub fn tower_py() -> PathBuf {
    std::env::var_os("TOWER_PY").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/opt/tower-py"))
}

/// The bytecode's share of memory: its length rounded up to 4 KiB, which
/// keeps the heap aligned and is easy to say in build.sh's shell too.
pub fn py_mpy_share(mpy_len: usize) -> i64 {
    (mpy_len as i64 + 4095) / 4096 * 4096
}

/// The heap a Python App gets from memory_pages and its bytecode, or why it
/// gets none. app.py's bytecode is linked into the module's data beside the
/// heap, so it comes out of the heap: before the review of !751 (Codex 4368)
/// the heap was memory_pages less two pages whatever the bytecode, and an
/// app.mpy past the one page's room failed to link at every memory_pages,
/// with a message telling the author to raise it. BOUNDARY: the
/// interpreter's own data and bss still share the one page with nothing
/// else; libtowerpy growing past it fails every Python link, the SDK's to
/// fix and not the App's.
pub fn py_heap(memory_pages: i32, mpy_len: usize) -> Result<i64, String> {
    let heap = (memory_pages as i64 - PY_OVERHEAD_PAGES as i64) * 65536 - py_mpy_share(mpy_len);
    if heap < PY_MIN_HEAP {
        return Err(format!(
            "memory_pages {} leaves Python no heap: a Python App needs {} pages for its stack and interpreter, its bytecode ({} KiB of bytecode from app.py) and at least 64 KiB of heap - raise memory_pages",
            memory_pages,
            PY_OVERHEAD_PAGES,
            py_mpy_share(mpy_len) / 1024
        ));
    }
    Ok(heap)
}

/// The C file that makes a Python App of the library: app.py as mpy-cross
/// compiled it, and the heap (python/tower_py.c names both).
pub fn py_glue(mpy: &[u8], heap: i64) -> String {
    let mut out = String::with_capacity(mpy.len() * 4 + 256);
    out.push_str("/* Written by tower-app build: app.py, compiled by mpy-cross, and the\n * heap memory_pages leaves. */\n");
    out.push_str("const unsigned char tower_app_mpy[] = {");
    for (i, b) in mpy.iter().enumerate() {
        if i % 16 == 0 {
            out.push_str("\n   ");
        }
        out.push_str(&format!(" {},", b));
    }
    out.push_str(&format!(
        "\n}};\nconst unsigned long tower_app_mpy_len = {};\nunsigned char tower_heap[{}] __attribute__((aligned(16)));\nconst unsigned long tower_heap_len = {};\n",
        mpy.len(),
        heap,
        heap
    ));
    out
}

/// The MicroPython library a Python App links: libtowerpy-net.a, with
/// tower.net_* and app_on_net, for an App whose app.toml lists [[network]];
/// libtowerpy-pub.a, with tower.publish, for one that lists [[publish]];
/// libtowerpy-net-pub.a for both; else libtowerpy.a (python/tower_py.c THE
/// NETWORK says why there are several: a module that imports a newer call
/// installs only on a runtime that serves it, so one library would hold
/// every Python App to the newest).
pub fn py_lib_name(nnet: i32, npub: i32) -> &'static str {
    match (nnet > 0, npub > 0) {
        (true, true) => "libtowerpy-net-pub.a",
        (true, false) => "libtowerpy-net.a",
        (false, true) => "libtowerpy-pub.a",
        (false, false) => "libtowerpy.a",
    }
}

fn build_python(dir: &Path, out: &Path, memory_pages: i32, nnet: i32, npub: i32) -> Result<(), Fail> {
    let wasi = wasi_sdk();
    let clang = wasi.join("bin").join(format!("clang{}", std::env::consts::EXE_SUFFIX));
    let py = tower_py();
    let lib = py.join("lib").join(py_lib_name(nnet, npub));
    let mpy_cross = py.join("bin").join(format!("mpy-cross{}", std::env::consts::EXE_SUFFIX));
    if !clang.is_file() {
        return Err(could_not(format!(
            "no wasi-sdk at {} (set WASI_SDK): a Python App is linked with wasi-sdk's clang - or build it in the SDK's image",
            wasi.display()
        )));
    }
    if (nnet > 0 || npub > 0) && !lib.is_file() && py.join("lib").join("libtowerpy.a").is_file() {
        return Err(could_not(format!(
            "{} has no {}, which an App that lists {} links: it is the MicroPython of an older SDK - rebuild it with the SDK's python/build.sh, or build in the SDK's image",
            py.display(),
            py_lib_name(nnet, npub),
            if npub > 0 { "[[publish]]" } else { "[[network]]" }
        )));
    }
    if !lib.is_file() || !mpy_cross.is_file() {
        return Err(could_not(format!(
            "no Tower MicroPython at {} (set TOWER_PY): build it in the SDK's image, which has it, or make one with the SDK's python/build.sh",
            py.display()
        )));
    }
    let sdk = dir.join("build").join(".sdk");
    fs::create_dir_all(&sdk).map_err(|e| io("make", &sdk, e))?;
    let mpy = sdk.join("app.mpy");
    let _ = fs::remove_file(&mpy);
    // -s app.py: the name a traceback gives, whatever the path was.
    let st = Command::new(&mpy_cross)
        .current_dir(dir)
        .args(["-s", "app.py", "-o"])
        .arg(&mpy)
        .arg("app.py")
        .status()
        .map_err(|e| could_not(format!("cannot run {}: {}", mpy_cross.display(), e)))?;
    if !st.success() {
        return Err(refused("app.py does not compile (mpy-cross's message is above)"));
    }
    let bytes = fs::read(&mpy).map_err(|e| io("read", &mpy, e))?;
    let heap = py_heap(memory_pages, bytes.len()).map_err(refused)?;
    let glue = sdk.join("app_py.c");
    fs::write(&glue, py_glue(&bytes, heap)).map_err(|e| io("write", &glue, e))?;
    let pages_bytes = memory_pages as i64 * 65536;
    let st = Command::new(&clang)
        .args(PY_LINK_FLAGS)
        .arg(format!("-Wl,--initial-memory={}", pages_bytes))
        .arg(format!("-Wl,--max-memory={}", pages_bytes.max(4194304)))
        .arg("-o")
        .arg(out)
        .arg(&glue)
        .arg(&lib)
        .arg("-lsetjmp")
        .status()
        .map_err(|e| could_not(format!("cannot run {}: {}", clang.display(), e)))?;
    if !st.success() {
        return Err(refused(
            "the Python link failed (clang's message is above); the heap is sized to what app.py's bytecode leaves, so this is the SDK's to fix, not app.py's - report it with that message",
        ));
    }
    Ok(())
}

/// build/app.wasm from the source, held to the host's checks against
/// app.toml. Returns its path and bytes. A module the host would refuse is
/// removed, so nothing can pack it.
pub fn build(dir: &Path) -> Result<(PathBuf, Vec<u8>), Fail> {
    let lang = lang_of(dir)?;
    let m = manifest_of(dir)?;
    let bdir = dir.join("build");
    fs::create_dir_all(&bdir).map_err(|e| io("make", &bdir, e))?;
    let out = bdir.join("app.wasm");
    let _ = fs::remove_file(&out);
    match lang {
        Lang::C => build_c(dir, &out)?,
        Lang::Rust => build_rust(dir, &out)?,
        Lang::Python => build_python(dir, &out, m.memory_pages, m.nnet, m.npub)?,
    }
    let bytes = fs::read(&out).map_err(|e| io("read", &out, e))?;
    match module::check(&bytes, m.memory_pages as u64) {
        Ok(shape) => {
            println!(
                "built {} ({} bytes, {} of {} pages at start, imports {})",
                out.display(),
                bytes.len(),
                shape.start_pages,
                m.memory_pages,
                if shape.imports.is_empty() { "nothing".to_string() } else { format!("tower.{{{}}}", shape.imports.join(", ")) }
            );
            if module::uses_exceptions(&bytes) {
                println!("{}", module::EXCEPTIONS_NOTE);
            }
            if module::uses_asks(&bytes) {
                println!("{}", module::asks_note());
            }
            if module::uses_net(&bytes) {
                println!("{}", module::net_note());
            }
            if module::uses_pub(&bytes) {
                if m.npub == 0 {
                    let _ = fs::remove_file(&out);
                    return Err(refused(module::PUB_UNLISTED.to_string()));
                }
                println!("{}", module::pub_note());
            }
            Ok((out, bytes))
        }
        Err(why) => {
            let _ = fs::remove_file(&out);
            Err(refused(format!("the router would refuse this app.wasm:\n  {}", why.join("\n  "))))
        }
    }
}

// --- check -------------------------------------------------------------

pub fn check(dir: &Path) -> Result<(), Fail> {
    lang_of(dir)?;
    let m = sendable_manifest_of(dir)?;
    // Each api's own sections: api 2 names what the App uses by meaning,
    // api 1 names tags (apps.h, THE MANIFEST'S TWO SHAPES).
    if m.api >= 3 {
        // api 3 is api 2's shape plus [[network]] and [[publish]] (apps.h,
        // THE MANIFEST'S API 3): the same line, where the App may connect
        // and what it sends to the platform.
        println!(
            "app.toml: {} {}, api {}, memory_pages {}, tick_ms {}, {} equipment, {} uses, {} settings, {} network, {} publish - the router takes it",
            m.name, m.version, m.api, m.memory_pages, m.tick_ms, m.nequipment, m.nuses, m.nconfig, m.nnet, m.npub
        );
    } else if m.api >= 2 {
        println!(
            "app.toml: {} {}, api {}, memory_pages {}, tick_ms {}, {} equipment, {} uses, {} settings - the router takes it",
            m.name, m.version, m.api, m.memory_pages, m.tick_ms, m.nequipment, m.nuses, m.nconfig
        );
    } else {
        println!(
            "app.toml: {} {}, api {}, memory_pages {}, tick_ms {}, {} reads, {} config, {} writes - the router takes it",
            m.name, m.version, m.api, m.memory_pages, m.tick_ms, m.nreads, m.nconfig, m.nwrites
        );
        println!(
            "note: api 1 is deprecated - routers still run it, and new Apps use api 2: [[equipment]], [[uses]] and [[config]] in place of reads, [[writes]] and [config]"
        );
    }
    if let Some((_, c)) = screen_of(dir, &m)? {
        println!("{}", screen_line(&c));
    }
    let own = dir.join("include").join("tower.h");
    if let Ok(h) = fs::read_to_string(&own) {
        if h != TOWER_H {
            println!(
                "note: include/tower.h is not this SDK's ({}); the build uses yours",
                env!("CARGO_PKG_VERSION")
            );
        }
    }
    let wasm = dir.join("build").join("app.wasm");
    match module::read(&wasm) {
        Ok(b) => match module::check(&b, m.memory_pages as u64) {
            Ok(s) => {
                println!("build/app.wasm: {} of {} pages at start - the router takes it", s.start_pages, m.memory_pages);
                if module::uses_exceptions(&b) {
                    println!("{}", module::EXCEPTIONS_NOTE);
                }
                if module::uses_asks(&b) {
                    println!("{}", module::asks_note());
                }
                if module::uses_net(&b) {
                    println!("{}", module::net_note());
                }
                if module::uses_pub(&b) {
                    if m.npub == 0 {
                        return Err(refused(module::PUB_UNLISTED.to_string()));
                    }
                    println!("{}", module::pub_note());
                }
            }
            Err(why) => return Err(refused(format!("the router would refuse build/app.wasm:\n  {}", why.join("\n  ")))),
        },
        // Only a module that is not there is "not built": one that cannot
        // be read is a check that did not happen (MR !573 review #5).
        Err(module::ReadErr::Missing) => println!("build/app.wasm: not built (tower-app build)"),
        Err(e) => return Err(e.fail(&wasm)),
    }
    Ok(())
}

// --- pack --------------------------------------------------------------

/// Top-level entries pack never takes: what build, pack and cargo write,
/// the version control's own, and a SHA256SUMS - pack writes its own, and
/// an unpacked bundle's old one is not source (MR !573 review #6).
const NOT_SOURCE: &[&str] = &["build", "dist", "target", ".git", "SHA256SUMS"];

fn sources(dir: &Path) -> Result<Vec<PathBuf>, Fail> {
    fn walk(root: &Path, d: &Path, out: &mut Vec<PathBuf>) -> Result<(), Fail> {
        for e in fs::read_dir(d).map_err(|e| io("read", d, e))? {
            let e = e.map_err(|e| io("read", d, e))?;
            let p = e.path();
            let rel = p.strip_prefix(root).unwrap().to_path_buf();
            let ft = e.file_type().map_err(|e| io("read", &p, e))?;
            if d == root && NOT_SOURCE.iter().any(|n| rel.as_os_str() == *n) {
                continue;
            }
            if ft.is_symlink() {
                return Err(refused(format!(
                    "{} is a symbolic link: a bundle holds files, so copy what it points at",
                    rel.display()
                )));
            }
            if ft.is_dir() {
                walk(root, &p, out)?;
                continue;
            }
            // Not UTF-8: refused, because the bundle's paths are text and a
            // lossy conversion could fold two names into one (!573
            // follow-up 7).
            let n = match p.file_name().and_then(|n| n.to_str()) {
                Some(n) => n,
                None => {
                    return Err(refused(format!(
                        "{} has a name that is not UTF-8: a bundle's paths are text, so rename it",
                        rel.to_string_lossy()
                    )))
                }
            };
            if d != root && rel.to_str().is_none() {
                return Err(refused(format!(
                    "{} is under a directory whose name is not UTF-8: a bundle's paths are text, so rename it",
                    rel.to_string_lossy()
                )));
            }
            // A module is a build output wherever it sits; the bundle's
            // one app.wasm is the build pack just made.
            if n.ends_with(".wasm") || n.ends_with(".tar.gz") {
                continue;
            }
            out.push(rel);
        }
        Ok(())
    }
    let mut v = Vec::new();
    walk(dir, dir, &mut v)?;
    v.sort();
    Ok(v)
}

/// A version or name as a path component: anything but [A-Za-z0-9._+-]
/// becomes _ (app.toml's version is any quoted string of up to 32).
fn component(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || "._+-".contains(c) { c } else { '_' }).collect()
}

fn unix_path(p: &Path) -> String {
    p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
}

#[cfg(unix)]
fn executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(p).map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

/// Windows keeps no exec bit: every file packs as 0644 there.
#[cfg(not(unix))]
fn executable(_: &Path) -> bool {
    false
}

/// The submission bundle (pack's doc is the module's).
///
/// BOUNDARY, for whoever builds submitted source in Tower: a Rust bundle
/// can carry a build.rs (and its dependencies theirs), and cargo RUNS it at
/// build time - building a submission is running the author's code, so
/// that build needs a sandbox of its own (MR !573 review #10). Nothing here
/// runs a bundle.
pub fn pack(dir: &Path) -> Result<(), Fail> {
    pack_to(dir).map(|_| ())
}

/// pack, and the bundle's path: what `tower-app submit` sends.
pub fn pack_to(dir: &Path) -> Result<PathBuf, Fail> {
    let lang = lang_of(dir)?;
    let m = sendable_manifest_of(dir)?;
    // Before the build: a file Tower would refuse is said in a second.
    screen_of(dir, &m)?;
    let (_, wasm) = build(dir)?;
    if lang == Lang::Rust && !dir.join("Cargo.lock").is_file() {
        return Err(refused("no Cargo.lock: the bundle carries it so Tower's build of the source resolves the dependencies yours did"));
    }
    // (path, bytes, mode): a file the author marked executable - a script
    // a build.rs runs, say - keeps its bit (MR !573 review #7).
    let mut entries: Vec<(String, Vec<u8>, u32)> = Vec::new();
    for rel in sources(dir)? {
        let p = dir.join(&rel);
        let b = fs::read(&p).map_err(|e| io("read", &p, e))?;
        entries.push((unix_path(&rel), b, if executable(&p) { 0o755 } else { 0o644 }));
    }
    entries.push(("app.wasm".into(), wasm, 0o644));
    write_bundle(dir, &m, entries)
}

/// The bundle `tower-app submit --no-source` sends (K6d): build, then
/// app.toml, app.wasm and screen.toml when there is one, with their
/// SHA256SUMS - no source, no lock file -
/// and the files directly under licenses/. A Python App's module holds
/// MicroPython, wasi-libc and musl, whose notices go wherever the module
/// goes, as `pack` sends them (the follow-up to the SDK docs read-through,
/// 2026-12-21). Tower reads what this holds and refuses a bundle sent
/// without source that holds anything else (apps/partners/bundle.py
/// no_source_ok). BOUNDARY: a folder below licenses/ is not packed, since
/// Tower refuses it as source by another name.
pub fn pack_without_source(dir: &Path) -> Result<PathBuf, Fail> {
    let m = sendable_manifest_of(dir)?;
    let screen = screen_of(dir, &m)?;
    let (_, wasm) = build(dir)?;
    let p = dir.join("app.toml");
    let toml = fs::read(&p).map_err(|e| io("read", &p, e))?;
    let mut entries = vec![("app.toml".into(), toml, 0o644), ("app.wasm".into(), wasm, 0o644)];
    if let Some((b, _)) = screen {
        entries.push(("screen.toml".into(), b, 0o644));
    }
    let lic = dir.join("licenses");
    if lic.is_dir() {
        for e in fs::read_dir(&lic).map_err(|e| io("read", &lic, e))? {
            let e = e.map_err(|e| io("read", &lic, e))?;
            let ft = e.file_type().map_err(|err| io("read", &e.path(), err))?;
            let name = match e.file_name().to_str() {
                Some(n) if ft.is_file() => n.to_string(),
                _ => continue,
            };
            let b = fs::read(e.path()).map_err(|err| io("read", &e.path(), err))?;
            entries.push((format!("licenses/{}", name), b, 0o644));
        }
    }
    write_bundle(dir, &m, entries)
}

fn write_bundle(dir: &Path, m: &manifest::Summary, mut entries: Vec<(String, Vec<u8>, u32)>) -> Result<PathBuf, Fail> {
    let root = format!("{}-{}", component(&m.name), component(&m.version));
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut sums = String::new();
    for (rel, b, _) in &entries {
        sums.push_str(&format!("{:x}  {}\n", Sha256::digest(b), rel));
    }
    entries.push(("SHA256SUMS".into(), sums.into_bytes(), 0o644));

    let ddir = dir.join("dist");
    fs::create_dir_all(&ddir).map_err(|e| io("make", &ddir, e))?;
    let out = ddir.join(format!("{}.tar.gz", root));
    let f = fs::File::create(&out).map_err(|e| io("write", &out, e))?;
    // Deterministic: no times, no owners, sorted, so the same project packs
    // to the same bytes and a reviewer can compare two submissions by hash.
    let gz = flate2::GzBuilder::new().mtime(0).write(f, flate2::Compression::best());
    let mut tar = tar::Builder::new(gz);
    for (rel, b, mode) in &entries {
        let mut h = tar::Header::new_ustar();
        h.set_size(b.len() as u64);
        h.set_mode(*mode);
        h.set_mtime(0);
        h.set_uid(0);
        h.set_gid(0);
        h.set_entry_type(tar::EntryType::Regular);
        tar.append_data(&mut h, format!("{}/{}", root, rel), &b[..]).map_err(|e| io("write", &out, e))?;
    }
    let gz = tar.into_inner().map_err(|e| io("write", &out, e))?;
    let mut f = gz.finish().map_err(|e| io("write", &out, e))?;
    f.flush().map_err(|e| io("write", &out, e))?;
    println!("packed {} ({} files and SHA256SUMS) - submit this file", out.display(), entries.len() - 1);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// build.sh's FLAGS="..." less its -I: the committed samples and
    /// `tower-app build` are one build.
    #[test]
    fn c_flags_are_build_sh_s() {
        let sh = include_str!("../../build.sh");
        let start = sh.find("\nFLAGS=\"").expect("build.sh has FLAGS=\"") + 8;
        let body = &sh[start..start + sh[start..].find('"').unwrap()];
        let words: Vec<&str> = body.split_whitespace().filter(|w| !w.starts_with("-I")).collect();
        assert_eq!(words, C_FLAGS);
    }

    /// The Python link is build.sh's, word for word, so the committed
    /// Python sample is what `tower-app build` makes.
    #[test]
    fn py_flags_are_build_sh_s() {
        let sh = include_str!("../../build.sh");
        let start = sh.find("\nPY_FLAGS=\"").expect("build.sh has PY_FLAGS=\"") + 11;
        let body = &sh[start..start + sh[start..].find('"').unwrap()];
        assert_eq!(body.split_whitespace().collect::<Vec<_>>(), PY_LINK_FLAGS);
    }

    #[test]
    fn a_python_heap_is_memory_pages_less_two() {
        assert_eq!(py_heap(8, 0), Ok(6 * 65536));
        assert_eq!(py_heap(8, 1), Ok(6 * 65536 - 4096));
        assert_eq!(py_heap(8, 4096), Ok(6 * 65536 - 4096));
        assert_eq!(py_heap(8, 4097), Ok(6 * 65536 - 8192));
        assert_eq!(py_heap(3, 0), Ok(65536));
        let e = py_heap(2, 0).unwrap_err();
        assert!(e.contains("memory_pages 2 leaves Python no heap"), "{}", e);
        let e = py_heap(3, 1).unwrap_err();
        assert!(e.contains("memory_pages 3 leaves Python no heap") && e.contains("4 KiB of bytecode"), "{}", e);
    }

    #[test]
    fn the_glue_holds_the_bytes_and_the_heap() {
        let g = py_glue(&[77, 6, 0], 131072);
        assert!(g.contains(" 77, 6, 0,") && g.contains("tower_app_mpy_len = 3;"), "{}", g);
        assert!(g.contains("tower_heap[131072]") && g.contains("tower_heap_len = 131072;"), "{}", g);
    }

    /// The Rust App's link limits are the C App's.
    #[test]
    fn rust_limits_are_the_c_build_s() {
        for a in RUST_LINK_ARGS {
            let as_c = format!("-Wl,{}", a.replace("-zstack-size", "-z,stack-size"));
            assert!(C_FLAGS.contains(&as_c.as_str()), "{} is not a C flag", a);
        }
    }

    #[test]
    fn component_keeps_versions_and_tames_the_rest() {
        assert_eq!(component("1.0.0-beta+2"), "1.0.0-beta+2");
        assert_eq!(component("a/b c"), "a_b_c");
    }

    #[test]
    fn cargo_names() {
        assert!(cargo_name_ok("tank-alarm"));
        assert!(!cargo_name_ok("2tank"));
        assert!(!cargo_name_ok("a@b"));
    }
}
