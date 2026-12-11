//! Compiles the router's app.toml parser into tower-app.
//!
//! The SAME translation units agent-c/build.sh links for its manifest test
//! (`==> the App manifest (app.toml)`): apps_manifest.c, subject.c (the
//! bus's subject grammar the reads patterns are held to) and util.c (its
//! trim()), plus cli/csrc/manifest_shim.c. Nothing is copied: the paths
//! reach out of the SDK into agent-c/src, so a change to the parser is in
//! the next `cargo build` of the command line.
//!
//! THE MIRROR (K5): in the SDK's GitHub mirror, which
//! tools/sdk-mirror/export.sh writes, those files are router/src/ beside
//! cli/, and this looks there first. Its util.h and util.c are cut to the
//! buf_t type and trim() - all the parser takes from them - so util.c there
//! is the same one function on every platform, and the Windows cut below
//! finds it as it finds it in Tower's.
//!
//! WINDOWS (x86_64-pc-windows-gnu, MinGW-w64), with no edit to agent-c/src.
//! Three things there are POSIX, and each is met here rather than split out
//! of the parser's files, which another thread is changing:
//!   - runtime.h includes <sys/socket.h> for socklen_t in a declaration the
//!     parser never calls: cli/csrc/mingw/sys/socket.h is first on the
//!     include path and brings Winsock's socklen_t;
//!   - apps_manifest.c's app_fopen_regular opens with O_NONBLOCK, which
//!     Windows has not (there is no FIFO to wait on there): it is defined as
//!     _O_BINARY, so the open is the byte-for-byte one a router's is - not
//!     the text mode that would turn CRLF into LF and stop at a ^Z;
//!   - util.c is the agent's whole helper file (sockets, /proc, statvfs)
//!     and the parser needs only its trim(): on Windows that one function
//!     is cut out of util.c's own text at build time, so it is still the
//!     router's code, and this build fails if it cannot find it.
//! BOUNDARY: only `check` (and new, build, pack, which call it) run on
//! Windows; `run` needs Linux and goes through Docker (cli/src/docker.rs).
//! MSVC is not a target: MinGW's <unistd.h> and fdopen are what the parser
//! leans on.
use std::path::PathBuf;

fn main() {
    let here = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let mirror = here.join("../router/src");
    let src = if mirror.is_dir() { mirror } else { here.join("../../src") };
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let mut b = cc::Build::new();
    let mut units = vec![
        src.join("runtime/apps_manifest.c"),
        src.join("runtime/subject.c"),
        here.join("csrc/manifest_shim.c"),
    ];
    if os == "windows" {
        if env != "gnu" {
            panic!(
                "tower-app on Windows builds for x86_64-pc-windows-gnu (MinGW-w64): \
                 the router's app.toml parser needs <unistd.h> and fdopen, which MSVC has not"
            );
        }
        let util = std::fs::read_to_string(src.join("util.c")).expect("agent-c/src/util.c");
        let start = util.find("\nchar *trim(char *s)\n{").expect("util.c has no `char *trim(char *s)` to take");
        let end = start + util[start..].find("\n}\n").expect("util.c's trim() has no end") + 3;
        let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("util_trim.c");
        std::fs::write(
            &out,
            format!(
                "/* trim() cut from agent-c/src/util.c by cli/build.rs */\n\
                 #include <ctype.h>\n#include <string.h>\n{}",
                &util[start..end]
            ),
        )
        .unwrap();
        units.push(out);
        b.include(here.join("csrc/mingw")).define("O_NONBLOCK", "_O_BINARY");
    } else {
        units.push(src.join("util.c"));
    }
    b.include(&src).warnings(false).flag_if_supported("-Wno-unused-parameter");
    for u in &units {
        println!("cargo:rerun-if-changed={}", u.display());
        b.file(u);
    }
    println!("cargo:rerun-if-changed={}", src.join("util.c").display());
    println!("cargo:rerun-if-changed={}", src.join("runtime/apps.h").display());
    println!("cargo:rerun-if-changed={}", src.join("runtime/runtime.h").display());
    println!("cargo:rerun-if-changed={}", src.join("util.h").display());
    println!("cargo:rerun-if-changed={}", here.join("csrc/mingw/sys/socket.h").display());
    b.compile("towermanifest");
}
