//! A Tower App project on disk, and what each command does to it.
//!
//! A PROJECT is a directory with app.toml beside its source: a C one has
//! src/*.c (and include/, which `new` puts tower.h in), a Rust one has
//! Cargo.toml (a cdylib whose lib is named "app") and vendor/tower-app/.
//! `build` writes build/app.wasm; `pack` writes dist/. Which language is
//! decided by Cargo.toml being there.
use crate::{could_not, manifest, module, refused, Fail};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    C,
    Rust,
}

/// The SDK this binary carries, byte for byte.
pub const TOWER_H: &str = include_str!("../../tower.h");
const APP_TOML: &str = include_str!("../../templates/app.toml");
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

/// The C build, word for word agent-c/apps-sdk/build.sh's FLAGS (without
/// its -I, which is the project's here): no libc, no WASI, an 8 KiB stack
/// and two pages at the start. tests/cli.rs holds the two equal, so the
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
    "-Wl,--strip-all",
];

/// The same limits for a Rust App, as linker arguments to rustc on
/// wasm32-unknown-unknown (no WASI to begin with; a cdylib has no entry).
pub const RUST_LINK_ARGS: &[&str] = &[
    "-zstack-size=8192",
    "--initial-memory=131072",
    "--max-memory=4194304",
    "--strip-all",
];

pub const RUST_TARGET: &str = "wasm32-unknown-unknown";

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
    Ok(if dir.join("Cargo.toml").is_file() { Lang::Rust } else { Lang::C })
}

/// app.toml, by the router's parser.
fn manifest_of(dir: &Path) -> Result<manifest::Summary, Fail> {
    manifest::load(&dir.join("app.toml")).map_err(refused)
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
    let mut files: Vec<(&str, String)> = vec![("app.toml", fill(APP_TOML))];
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
        if lang == Lang::C { "C" } else { "Rust" },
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
    let m = manifest_of(dir)?;
    // Each api's own sections: api 2 names what the App uses by meaning,
    // api 1 names tags (apps.h, THE MANIFEST'S TWO SHAPES).
    if m.api >= 2 {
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
            Ok(s) => println!("build/app.wasm: {} of {} pages at start - the router takes it", s.start_pages, m.memory_pages),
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
    let m = manifest_of(dir)?;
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
/// app.toml and app.wasm alone with their SHA256SUMS - no source, no lock
/// file. Tower reads what this holds and refuses a bundle sent without
/// source that holds anything else (apps/partners/bundle.py).
pub fn pack_without_source(dir: &Path) -> Result<PathBuf, Fail> {
    let m = manifest_of(dir)?;
    let (_, wasm) = build(dir)?;
    let p = dir.join("app.toml");
    let toml = fs::read(&p).map_err(|e| io("read", &p, e))?;
    write_bundle(dir, &m, vec![("app.toml".into(), toml, 0o644), ("app.wasm".into(), wasm, 0o644)])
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
