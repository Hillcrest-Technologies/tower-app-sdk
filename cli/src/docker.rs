//! `tower-app run` where the router's binaries cannot run: inside the SDK's
//! Docker image (agent-c/apps-sdk/docker/Dockerfile), which holds them, the
//! toolchains and a Linux tower-app.
//!
//! WHY DOCKER. The App host is Linux code - fork, pipes, prctl, RLIMIT_AS
//! (mod_apps.c) - so on macOS and Windows it runs in a Linux container, or
//! it does not run. The project directory is mounted at /work and the same
//! `tower-app run` arguments are passed through; the build inside writes
//! build/ (and target/) in that directory, as a local build would.
//!
//! BOUNDARY. An author's image is built once from the repository (the
//! command is in the message below; the published copy is private, for
//! Tower's own App builder) and found by
//! its tag, tower-app-sdk:<this SDK's version>. A path given to run that is
//! outside the project directory is not mounted, and is refused here.
use crate::run::Opts;
use crate::{could_not, Fail};
use std::path::Path;
use std::process::Command;

pub fn image() -> String {
    std::env::var("TOWER_APP_IMAGE").unwrap_or_else(|_| format!("tower-app-sdk:{}", env!("CARGO_PKG_VERSION")))
}

fn docker_ok() -> bool {
    Command::new("docker").arg("version").output().map(|o| o.status.success()).unwrap_or(false)
}

fn image_present(img: &str) -> bool {
    Command::new("docker").args(["image", "inspect", img]).output().map(|o| o.status.success()).unwrap_or(false)
}

/// The arguments of this `run`, with paths made the container's.
fn passed_args(dir: &Path, o: &Opts) -> Result<Vec<String>, Fail> {
    let mut out = vec!["run".to_string()];
    let inside = |flag: &str, p: &Path| -> Result<String, Fail> {
        let abs = std::path::absolute(p).map_err(|e| could_not(e.to_string()))?;
        let rel = abs.strip_prefix(dir).map_err(|_| {
            could_not(format!(
                "{} {} is outside the project directory, which is all the container sees: put it in the project (run/ is the place)",
                flag,
                p.display()
            ))
        })?;
        Ok(format!("/work/{}", rel.to_string_lossy().replace('\\', "/")))
    };
    if let Some(t) = &o.tags {
        out.push("--tags".into());
        out.push(inside("--tags", t)?);
    }
    if let Some(g) = &o.grants {
        out.push("--grants".into());
        out.push(inside("--grants", g)?);
    }
    out.push("--hold".into());
    out.push(o.hold.to_string());
    if let Some(t) = o.ticks {
        out.push("--ticks".into());
        out.push(t.to_string());
    }
    if !o.build {
        out.push("--no-build".into());
    }
    out.push("--writes".into());
    out.push(o.writes.word().into());
    if let Some(n) = &o.network {
        out.push("--network".into());
        out.push(n.clone());
    }
    Ok(out)
}

/// `docker run` up to the image, for the project at `dir`.
///
/// --init: tower-app is not PID 1, which the kernel gives no default
/// signal handling, so Ctrl+C stops a long run (MR !575 review #8).
///
/// On Linux, --user with the caller's uid and gid: with rootful Docker the
/// build/ and target/ the container writes in the project would otherwise
/// be root's (review #7). That user has no home in the image, so HOME and
/// CARGO_HOME point at /tmp - a Rust App's build writes cargo's cache
/// there; its dependencies are vendored, so nothing is fetched. Docker
/// Desktop (macOS, Windows) maps ownership itself and needs neither.
pub fn docker_args(dir: &Path, img: &str) -> Vec<String> {
    let mut a: Vec<String> = vec!["run".into(), "--rm".into(), "--init".into()];
    #[cfg(target_os = "linux")]
    {
        let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
        a.push("--user".into());
        a.push(format!("{}:{}", uid, gid));
        a.extend(["-e".into(), "HOME=/tmp".into(), "-e".into(), "CARGO_HOME=/tmp/cargo-home".into()]);
    }
    a.extend(["-v".into(), format!("{}:/work", dir.display()), "-w".into(), "/work".into(), img.to_string()]);
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docker_runs_with_init_and_on_linux_as_the_caller() {
        let a = docker_args(Path::new("/p"), "img:1");
        assert_eq!(&a[..3], ["run", "--rm", "--init"]);
        assert_eq!(a.last().map(String::as_str), Some("img:1"));
        assert!(a.windows(2).any(|w| w[0] == "-v" && w[1] == "/p:/work"), "{:?}", a);
        let user = a.iter().position(|x| x == "--user");
        // Compiled per target, not branched on at run time: libc's getuid
        // exists only on unix, and a cfg!() branch is still compiled on
        // Windows (MR !582 review #2).
        #[cfg(target_os = "linux")]
        {
            let u = &a[user.expect("--user on Linux") + 1];
            let want = unsafe { format!("{}:{}", libc::getuid(), libc::getgid()) };
            assert_eq!(u, &want);
            assert!(a.iter().any(|x| x == "CARGO_HOME=/tmp/cargo-home"), "{:?}", a);
        }
        #[cfg(not(target_os = "linux"))]
        assert!(user.is_none(), "{:?}", a);
    }
}

pub fn run_inside(dir: &Path, o: &Opts) -> Result<(), Fail> {
    let why = if cfg!(target_os = "linux") {
        "no edge-runtime and edge-runtime-apps here (set TOWER_RUNTIME_DIR, or build them: bash agent-c/build.sh runtime apps)"
    } else {
        "the App host is Linux code"
    };
    if !docker_ok() {
        return Err(could_not(format!(
            "tower-app run needs the router's App host, and {}. Install Docker (Docker Desktop on macOS and Windows) and run it again: it runs inside the SDK's image.",
            why
        )));
    }
    let img = image();
    if !image_present(&img) {
        return Err(could_not(format!(
            "tower-app run uses Docker here ({}), and there is no image {} yet. Build it once, from the Tower repository:\n  docker build -t {} -f agent-c/apps-sdk/docker/Dockerfile .",
            why, img, img
        )));
    }
    let dir = std::path::absolute(dir).map_err(|e| could_not(e.to_string()))?;
    let args = passed_args(&dir, o)?;
    eprintln!("tower-app: running inside {} ({})", img, why);
    let st = Command::new("docker")
        .args(docker_args(&dir, &img))
        .arg("tower-app")
        .args(&args)
        .status()
        .map_err(|e| could_not(format!("cannot run docker: {}", e)))?;
    match st.code() {
        Some(0) => Ok(()),
        Some(1) => Err(Fail(1, "the run inside the container was refused (above)".into())),
        _ => Err(could_not("the run inside the container could not finish (above)")),
    }
}
