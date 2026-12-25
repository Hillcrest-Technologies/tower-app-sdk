//! tower-app: make, build, check and pack a Tower App.
//!
//!   tower-app new <name> [--lang c|rust|python] [--dir PATH]
//!   tower-app build [DIR]
//!   tower-app check [DIR]
//!   tower-app pack  [DIR]
//!   tower-app run [DIR] [--tags FILE] [--grants FILE] [--hold N] [--ticks N]
//!                 [--no-build] [--docker] [--writes take|ignore|refuse]
//!                 [--network on|dev|off]
//!   tower-app submit [DIR] [--tower URL] [--no-source]
//!   tower-app preview [DIR]
//!
//! WHY ONE BINARY THAT CARRIES THE SDK. The command line embeds tower.h, the
//! tower-app crate and the starters (include_str! of the files beside it in
//! agent-c/apps-sdk/), and links the router's app.toml parser (build.rs), so
//! the API a new project is made against, the build's flags and the
//! manifest rules are all of one SDK version - the binary's.
//!
//! Exit codes, as agent-c/apps-sdk/build.sh's and .claude/docs-only.py's:
//! 0 done, 1 refused (the App, its manifest or its module is not one a
//! router runs), 2 could not (no such project, no toolchain, an I/O error).
mod docker;
mod manifest;
mod module;
mod preview;
mod project;
mod run;
mod screen;
mod submit;
mod version;

use std::path::PathBuf;
use std::process::ExitCode;

/// A command's failure: the exit code and the sentence to print.
#[derive(Debug)]
pub struct Fail(pub u8, pub String);

pub fn refused(s: impl Into<String>) -> Fail {
    Fail(1, s.into())
}
pub fn could_not(s: impl Into<String>) -> Fail {
    Fail(2, s.into())
}

const USAGE: &str = "\
tower-app - make, build, check and pack a Tower App

  tower-app new <name> [--lang c|rust|python] [--dir PATH]
                       a project from the SDK's starter (C unless --lang
                       rust or --lang python)
  tower-app build [DIR]  the App's app.wasm, into DIR/build/
  tower-app check [DIR]  app.toml with the router's own parser, and
                         screen.toml (what Tower draws for the App) and
                         build/app.wasm when they are there
  tower-app pack  [DIR]  build, then DIR/dist/<name>-<version>.tar.gz: the
                         source, its lock file, app.toml, app.wasm and
                         SHA256SUMS - what you submit to Tower
  tower-app run [DIR] [--tags FILE] [--grants FILE] [--hold N] [--ticks N]
                 [--no-build] [--docker] [--writes take|ignore|refuse]
                 [--network on|dev|off]
                         the App under the router's own App host, here: field
                         tags from FILE (default run/tags.csv), grants from
                         FILE (default run/grants.conf); prints what it
                         publishes, logs and writes, and what its
                         connections sent and received. The network is on
                         for an App that lists [[network]] unless the grants
                         or --network say otherwise; dev is a dev build's
                         (public internet hosts, no data limit). Inside the SDK's Docker
                         image where the host cannot run (macOS, Windows)
  tower-app submit [DIR] [--tower URL] [--no-source]
                         pack, then send the bundle to Tower for review, with
                         the key made on My Apps in TOWER_APP_KEY; the Tower
                         is URL or TOWER_APP_URL. Needs curl. --no-source
                         sends app.toml and app.wasm alone: Tower cannot
                         review the code, so only your own customers can
                         install it, never from the catalog
  tower-app preview [DIR]
                         the App's screens in Tower, as text: its values,
                         sentences, settings, buttons and the tags you
                         suggest, from app.toml and screen.toml

Exit codes: 0 done, 1 refused, 2 could not.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        None | Some("-h") | Some("--help") | Some("help") => {
            println!("{}", USAGE);
            Ok(())
        }
        Some("-V") | Some("--version") | Some("version") => {
            println!("tower-app {} (host api {})", env!("CARGO_PKG_VERSION"), manifest::api_version());
            Ok(())
        }
        Some("new") => cmd_new(&args[1..]),
        Some("build") => dir_arg(&args[1..]).and_then(|d| project::build(&d).map(|_| ())),
        Some("check") => dir_arg(&args[1..]).and_then(|d| project::check(&d)),
        Some("pack") => dir_arg(&args[1..]).and_then(|d| project::pack(&d)),
        Some("run") => cmd_run(&args[1..]),
        Some("preview") => dir_arg(&args[1..]).and_then(|d| project::preview(&d)),
        Some("submit") => cmd_submit(&args[1..]),
        Some(other) => Err(could_not(format!("tower-app has no command {} (tower-app --help)", other))),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(Fail(code, msg)) => {
            eprintln!("tower-app: {}", msg);
            ExitCode::from(code)
        }
    }
}

/// The project's directory, ABSOLUTE: cargo runs inside it, so a relative
/// path handed on (`--target-dir demo/target`) would be read from there and
/// mean demo/demo/target (MR !573 review #2).
fn dir_arg(args: &[String]) -> Result<PathBuf, Fail> {
    let d = match args {
        [] => PathBuf::from("."),
        [d] if !d.starts_with('-') => PathBuf::from(d),
        _ => return Err(could_not("this command takes one argument, the project's directory (default: here)")),
    };
    std::path::absolute(&d).map_err(|e| could_not(format!("cannot make {} absolute: {}", d.display(), e)))
}

fn cmd_submit(args: &[String]) -> Result<(), Fail> {
    let mut dir: Vec<String> = Vec::new();
    let mut tower = None;
    let mut no_source = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--tower" => match it.next() {
                Some(u) if !u.starts_with('-') => tower = Some(u.clone()),
                _ => return Err(could_not("--tower takes Tower's address, such as https://tower.example")),
            },
            "--no-source" => no_source = true,
            _ => dir.push(a.clone()),
        }
    }
    let d = dir_arg(&dir)?;
    submit::submit(&d, tower, no_source)
}

fn cmd_run(args: &[String]) -> Result<(), Fail> {
    let mut o = run::Opts {
        tags: None,
        grants: None,
        hold: 1,
        ticks: None,
        build: true,
        docker: false,
        writes: run::Writes::Take,
        network: None,
    };
    let mut dir = None;
    let mut it = args.iter();
    let num = |v: Option<&String>, flag: &str| -> Result<u64, Fail> {
        v.and_then(|s| s.parse::<u64>().ok())
            .filter(|n| *n > 0 && *n <= 100_000)
            .ok_or_else(|| could_not(format!("{} takes a whole number from 1", flag)))
    };
    while let Some(a) = it.next() {
        match a.as_str() {
            "--tags" => o.tags = Some(PathBuf::from(it.next().ok_or_else(|| could_not("--tags takes a CSV file"))?)),
            "--grants" => o.grants = Some(PathBuf::from(it.next().ok_or_else(|| could_not("--grants takes a file of [[app]] sections"))?)),
            "--hold" => o.hold = num(it.next(), "--hold")?,
            "--ticks" => o.ticks = Some(num(it.next(), "--ticks")?),
            "--no-build" => o.build = false,
            "--docker" => o.docker = true,
            "--writes" => {
                o.writes = match it.next().map(String::as_str) {
                    Some("take") => run::Writes::Take,
                    Some("ignore") => run::Writes::Ignore,
                    Some("refuse") => run::Writes::Refuse,
                    _ => return Err(could_not("--writes takes take, ignore or refuse")),
                }
            }
            "--network" => {
                o.network = match it.next().map(String::as_str) {
                    Some(w @ ("on" | "dev" | "off")) => Some(w.to_string()),
                    _ => return Err(could_not("--network takes on, dev or off")),
                }
            }
            s if s.starts_with('-') => return Err(could_not(format!("run has no option {}", s))),
            s if dir.is_none() => dir = Some(PathBuf::from(s)),
            s => return Err(could_not(format!("run takes one directory, and {} is a second", s))),
        }
    }
    // Absolute, as dir_arg makes it: run builds with cargo inside it.
    let dir = dir.unwrap_or_else(|| PathBuf::from("."));
    let dir = std::path::absolute(&dir).map_err(|e| could_not(format!("cannot make {} absolute: {}", dir.display(), e)))?;
    run::run(&dir, &o)
}

fn cmd_new(args: &[String]) -> Result<(), Fail> {
    let mut name = None;
    let mut lang = "c".to_string();
    let mut dir = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--lang" => lang = it.next().cloned().ok_or_else(|| could_not("--lang takes c, rust or python"))?,
            "--dir" => dir = Some(PathBuf::from(it.next().ok_or_else(|| could_not("--dir takes a path"))?)),
            s if s.starts_with('-') => return Err(could_not(format!("new has no option {}", s))),
            s if name.is_none() => name = Some(s.to_string()),
            s => return Err(could_not(format!("new takes one name, and {} is a second", s))),
        }
    }
    let name = name.ok_or_else(|| could_not("new needs the App's name: tower-app new <name>"))?;
    let lang = match lang.as_str() {
        "c" => project::Lang::C,
        "rust" => project::Lang::Rust,
        "python" => project::Lang::Python,
        other => return Err(could_not(format!("--lang is c, rust or python, not {}", other))),
    };
    let dir = dir.unwrap_or_else(|| PathBuf::from(&name));
    project::new(&name, lang, &dir)
}
