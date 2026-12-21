//! `tower-app run`: the App on this computer, under the router's own App
//! host.
//!
//! WHAT RUNS IT. Not a copy of the host: edge-runtime (the bus) and
//! edge-runtime-apps (mod_apps.c on WAMR 2.4.5's classic interpreter), the
//! same sources a router runs, built for this machine by agent-c/build.sh
//! (`runtime`, `apps`) or shipped in the SDK's Docker image. This file only
//! sets them up and plays the field: it lays the App out as a router does
//! (<base>/apps/<name>/app.toml + app.wasm), starts both, and is one more
//! client of the bus that
//!   - publishes the field tags from a CSV file, one row per tick_ms (or
//!     per --hold ticks), or at each row's own time when the first column
//!     is t_ms - a recorded series replayed;
//!   - prints every tag.app.<name>.> publish, every log line the host
//!     writes for the App, and every record on rt.apps.<name>.write: each
//!     write the App asked for, refused with the host's sentence or sent;
//!   - stands in for the Modbus module on rt.modbus.<key>.read and .write,
//!     over a field of its own: the tags the rows published, by the
//!     module's names (<key>.<register>). A read answers the field's value
//!     of that register now; a write is taken, ignored or refused as
//!     --writes says (Writes), and a taken one is published as the next
//!     poll would publish it. Nothing reaches a drive, a port or a
//!     network: the bus listens on 127.0.0.1 only.
//!
//! Grants are a runtime.conf fragment of [[app]] sections (apps_grants.c's
//! format), handed to the host with --grants; the App's [config] values
//! are app.toml's, read by the host as a router reads them.
//!
//! THE NETWORK (api 3, the network plan's step 3, 2026-12-20). The host's
//! own network engine (apps_net.c) runs here as on a router, with the same
//! checks: only the [[network]] entries app.toml lists, the addresses no
//! App reaches (this machine, its local networks, a VPN) refused, the
//! limits, TLS with the "tls" entries' trust. Unlike every other channel
//! here these connections are real: an App that connects reaches the
//! internet. The grants say whether the network is on (`network`, Tower's
//! word on a router); one that does not is given `network = "on"` for an
//! App that lists [[network]] - a run is how its author tries its entries -
//! and --network on|dev|off overrides either. What every entry sent,
//! received, opened and was refused is printed once the host has stopped
//! (it keeps the counts in <store-dir>/<name>.net, net_save).
//!
//! PUBLISH (api 3, board O, 2026-12-21). A [[publish]] key's values are
//! tag.app.<name>.<key> on the bus, printed with the rest, and the summary
//! names the platform key a router sends each as (app_<name>.<key>, the
//! name's characters other than letters, digits and _ as _). A value the
//! host dropped for coming too soon never reaches the bus, so it is not
//! printed: what is printed is what a router would send.
//!
//! BOUNDARY. The host, the engine and the bus are the router's; the field
//! is not. Tags arrive when the file says, not when a Modbus poll would,
//! and a write's answer is this stand-in's, not a drive's - a write the
//! host SENT could still be refused by the Modbus module against the
//! equipment's profile. The tick clock is the host's: rows are paced to
//! tick_ms from the App's start, not locked to its ticks, so a row held for
//! one tick can be read twice or missed; --hold 2 or more makes each row
//! one the App surely reads. The network's checks read the routing table
//! of where the host runs: inside the SDK's Docker image that is the
//! container's, so this machine's own LAN is outside it and an "on"
//! entry naming it reaches it as the internet - a router refuses it. A
//! dev build refuses every private address by its range (apps_net.h
//! appnet_private), so --network dev does not reach it either.
use crate::{could_not, manifest, project, refused, Fail};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Opts {
    pub tags: Option<PathBuf>,
    pub grants: Option<PathBuf>,
    pub hold: u64,
    pub ticks: Option<u64>,
    pub build: bool,
    pub docker: bool,
    pub writes: Writes,
    /// --network: on, dev or off, over what the grants say.
    pub network: Option<String>,
}

/// What the Modbus module's stand-in does with a write (--writes): take it
/// - read back the value written, which the field then holds until a row
/// says otherwise -, ignore it - read back what the field held before, a
/// drive that answered and did not move -, or refuse it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Writes {
    Take,
    Ignore,
    Refuse,
}

impl Writes {
    pub fn word(self) -> &'static str {
        match self {
            Writes::Take => "take",
            Writes::Ignore => "ignore",
            Writes::Refuse => "refuse",
        }
    }
}

// --- the tags file ----------------------------------------------------------

/// One row: when (ms from the start, for a replay) and each tag's record.
struct Row {
    at_ms: Option<u64>,
    cells: Vec<(String, String, String)>, // tag, record JSON, as shown
}

/// One field of a CSV line: its text, whether it was quoted, and the
/// quality written after a quoted field's closing quote ("text"@stale).
#[derive(Debug, PartialEq)]
struct Field {
    text: String,
    quoted: bool,
    quality: Option<String>,
}

/// A CSV line split into fields, RFC 4180's quoting: a field in double
/// quotes may hold commas, and "" inside it is one quote (MR !575 review
/// #4: a split on every comma broke "pump,offline" and kept a quoted
/// header's quotes in the tag name). Spaces around a field are dropped.
fn split_csv(line: &str) -> Result<Vec<Field>, String> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    loop {
        while chars.peek() == Some(&' ') || chars.peek() == Some(&'\t') {
            chars.next();
        }
        if chars.peek() == Some(&'"') {
            chars.next();
            let mut text = String::new();
            loop {
                match chars.next() {
                    None => return Err("a quoted field has no closing quote".into()),
                    Some('"') if chars.peek() == Some(&'"') => {
                        chars.next();
                        text.push('"');
                    }
                    Some('"') => break,
                    Some(c) => text.push(c),
                }
            }
            let mut rest = String::new();
            while let Some(&c) = chars.peek() {
                if c == ',' {
                    break;
                }
                rest.push(c);
                chars.next();
            }
            let rest = rest.trim();
            let quality = match rest.strip_prefix('@') {
                Some(q) if matches!(q, "good" | "stale" | "bad") => Some(q.to_string()),
                None if rest.is_empty() => None,
                _ => return Err(format!("{:?} after a quoted field is not @good, @stale or @bad", rest)),
            };
            out.push(Field { text, quoted: true, quality });
        } else {
            let mut text = String::new();
            while let Some(&c) = chars.peek() {
                if c == ',' {
                    break;
                }
                text.push(c);
                chars.next();
            }
            out.push(Field { text: text.trim().to_string(), quoted: false, quality: None });
        }
        match chars.next() {
            Some(',') => continue,
            None => return Ok(out),
            Some(_) => unreachable!(),
        }
    }
}

/// A field as a tag record and as shown: a number, null, or text, with an
/// optional @good, @stale or @bad quality. A number goes out as JSON - as
/// typed when it already is JSON, re-written when Rust reads it and JSON
/// does not (+1, 01, .5, 1.): the host drops a record that is not JSON
/// (MR !575 review #3). A quoted field is always text.
fn cell(f: &Field) -> Option<(String, String)> {
    if !f.quoted && f.text.is_empty() {
        return None;
    }
    let (val, q): (&str, &str) = if f.quoted {
        (&f.text, f.quality.as_deref().unwrap_or("good"))
    } else {
        match f.text.rsplit_once('@') {
            Some((v, q)) if matches!(q, "good" | "stale" | "bad") => (v.trim(), q),
            _ => (&f.text, "good"),
        }
    };
    let v = if f.quoted {
        serde_json::to_string(val).unwrap()
    } else if val == "null" {
        "null".to_string()
    } else if serde_json::from_str::<serde_json::Number>(val).is_ok() {
        val.to_string()
    } else {
        match val.parse::<f64>().ok().filter(|x| x.is_finite()).and_then(serde_json::Number::from_f64) {
            Some(n) => n.to_string(),
            None => serde_json::to_string(val).unwrap(),
        }
    };
    let shown_v = if f.quoted { format!("\"{}\"", val) } else { v.clone() };
    let shown = if q == "good" { shown_v } else { format!("{} ({})", shown_v, q) };
    Some((format!("{{\"v\":{},\"q\":\"{}\",\"src\":\"tower-app\"}}", v, q), shown))
}

fn read_tags(path: &Path) -> Result<Vec<Row>, Fail> {
    let text = fs::read_to_string(path).map_err(|e| could_not(format!("cannot read {}: {}", path.display(), e)))?;
    let bad = |n: usize, why: String| refused(format!("{} line {}: {}", path.display(), n, why));
    // (line number, line), comments and blank lines left out
    let mut lines = text
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, l.trim()))
        .filter(|(_, l)| !l.is_empty() && !l.starts_with('#'));
    let head: Vec<String> = match lines.next() {
        Some((n, h)) => split_csv(h).map_err(|e| bad(n, e))?.into_iter().map(|f| f.text).collect(),
        None => return Err(refused(format!("{} has no header row (the tag names)", path.display()))),
    };
    let timed = head.first().map(|h| h == "t_ms").unwrap_or(false);
    let names = if timed { &head[1..] } else { &head[..] };
    if names.is_empty() || names.iter().any(|n| n.is_empty()) {
        return Err(refused(format!("{}'s header names no tags, or an empty one", path.display())));
    }
    // Each column is published as tag.<name>: a name the bus refuses (a
    // space, a wildcard, an empty part) would go out as a broken PUB, so it
    // is refused here by the runtime's own rule, naming the column (MR !582
    // review #1).
    for (i, name) in names.iter().enumerate() {
        if !crate::manifest::tag_name_valid(name) {
            return Err(refused(format!(
                "{}'s column {} ({:?}) is not a tag name: dot-separated parts of printable ASCII, no spaces, no * or >, at most 200 characters",
                path.display(),
                i + if timed { 2 } else { 1 },
                name
            )));
        }
    }
    let mut rows = Vec::new();
    let mut prev: Option<(u64, usize)> = None;
    for (n, l) in lines {
        let f = split_csv(l).map_err(|e| bad(n, e))?;
        if f.len() != head.len() {
            return Err(bad(n, format!("{} fields, and the header has {}", f.len(), head.len())));
        }
        let at_ms = if timed {
            let t = f[0].text.parse::<u64>().map_err(|_| bad(n, format!("t_ms {} is not whole milliseconds", f[0].text)))?;
            // A replay plays in time order: a row before the one above it
            // would be played late, out of order (MR !575 review #5).
            if let Some((p, pn)) = prev {
                if t < p {
                    return Err(bad(n, format!("t_ms {} is before line {}'s {}: a replay's rows go in time order", t, pn, p)));
                }
            }
            prev = Some((t, n));
            Some(t)
        } else {
            None
        };
        let vals = if timed { &f[1..] } else { &f[..] };
        let cells = names
            .iter()
            .zip(vals)
            .filter_map(|(name, v)| cell(v).map(|(rec, shown)| (name.clone(), rec, shown)))
            .collect();
        rows.push(Row { at_ms, cells });
    }
    Ok(rows)
}

// --- where the router's binaries are ----------------------------------------

/// edge-runtime and edge-runtime-apps for this machine: $TOWER_RUNTIME_DIR,
/// beside this binary, or the repository's agent-c/dist (build.sh's names
/// end -host there).
pub fn find_runtime() -> Option<(PathBuf, PathBuf)> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = std::env::var_os("TOWER_RUNTIME_DIR") {
        dirs.push(d.into());
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            dirs.push(d.to_path_buf());
        }
    }
    dirs.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist"));
    for d in dirs {
        let pick = |names: &[&str]| names.iter().map(|n| d.join(n)).find(|p| p.is_file());
        if let (Some(rt), Some(apps)) = (
            pick(&["edge-runtime", "edge-runtime-host"]),
            pick(&["edge-runtime-apps", "edge-runtime-apps-host"]),
        ) {
            return Some((rt, apps));
        }
    }
    None
}

// --- the bus, from this side ------------------------------------------------

enum Ev {
    Msg { subject: String, reply: Option<String>, data: Vec<u8> },
    Host(String),
    /// The App host's stderr closed: it ended, or is ending.
    HostGone,
    BusGone,
}

struct Bus {
    w: Arc<Mutex<TcpStream>>,
}

impl Bus {
    fn send(&self, s: &[u8]) -> std::io::Result<()> {
        self.w.lock().unwrap().write_all(s)
    }
    fn publish(&self, subject: &str, reply: Option<&str>, data: &[u8]) -> std::io::Result<()> {
        let mut m = match reply {
            Some(r) => format!("PUB {} {} {}\r\n", subject, r, data.len()).into_bytes(),
            None => format!("PUB {} {}\r\n", subject, data.len()).into_bytes(),
        };
        m.extend_from_slice(data);
        m.extend_from_slice(b"\r\n");
        self.send(&m)
    }
}

fn dial(port: u16, tx: Sender<Ev>) -> Result<Bus, String> {
    let until = Instant::now() + Duration::from_secs(10);
    let s = loop {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(s) => break s,
            Err(e) if Instant::now() > until => return Err(format!("edge-runtime never listened on {}: {}", port, e)),
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    s.set_nodelay(true).ok();
    let w = Arc::new(Mutex::new(s.try_clone().map_err(|e| e.to_string())?));
    let bus = Bus { w: w.clone() };
    bus.send(b"CONNECT {\"verbose\":false,\"pedantic\":false,\"name\":\"tower-app-run\"}\r\n").map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let mut r = BufReader::new(s);
        let mut line = String::new();
        loop {
            line.clear();
            if r.read_line(&mut line).unwrap_or(0) == 0 {
                let _ = tx.send(Ev::BusGone);
                return;
            }
            let l = line.trim_end();
            if l == "PING" {
                let _ = w.lock().unwrap().write_all(b"PONG\r\n");
            } else if let Some(rest) = l.strip_prefix("MSG ") {
                let f: Vec<&str> = rest.split(' ').collect();
                let (subject, reply, n) = match f.len() {
                    3 => (f[0], None, f[2]),
                    4 => (f[0], Some(f[2].to_string()), f[3]),
                    _ => continue,
                };
                let n: usize = n.parse().unwrap_or(0);
                let mut data = vec![0u8; n + 2];
                if r.read_exact(&mut data).is_err() {
                    let _ = tx.send(Ev::BusGone);
                    return;
                }
                data.truncate(n);
                let _ = tx.send(Ev::Msg { subject: subject.to_string(), reply, data });
            }
        }
    });
    Ok(bus)
}

// --- the run ------------------------------------------------------------------

struct Proc(Child);

impl Drop for Proc {
    /// SIGTERM, as a router's init stops a module, then wait; the host's
    /// children end when it does (their heartbeat pipe closes).
    fn drop(&mut self) {
        #[cfg(unix)]
        unsafe {
            libc::kill(self.0.id() as i32, libc::SIGTERM);
        }
        let until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < until {
            if let Ok(Some(_)) = self.0.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> Result<u16, Fail> {
    let l = TcpListener::bind("127.0.0.1:0").map_err(|e| could_not(format!("no free port on 127.0.0.1: {}", e)))?;
    Ok(l.local_addr().unwrap().port())
}

fn shown_json(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => format!("\"{}\"", s),
        other => other.to_string(),
    }
}

/// A tag record as "v" or "v (q)".
fn shown_record(data: &[u8]) -> String {
    match serde_json::from_slice::<serde_json::Value>(data) {
        Ok(r) => {
            let v = r.get("v").map(shown_json).unwrap_or_else(|| "?".into());
            match r.get("q").and_then(|q| q.as_str()) {
                Some("good") | None => v,
                Some(q) => format!("{} ({})", v, q),
            }
        }
        Err(_) => String::from_utf8_lossy(data).into_owned(),
    }
}

/// A record on rt.apps.<name>.write, as one line.
fn shown_write(data: &[u8]) -> (String, &'static str) {
    let r: serde_json::Value = match serde_json::from_slice(data) {
        Ok(r) => r,
        Err(_) => return (String::from_utf8_lossy(data).into_owned(), "other"),
    };
    let s = |k: &str| r.get(k).and_then(|v| v.as_str()).unwrap_or("");
    let what = match (s("role"), s("register")) {
        ("", "") => String::new(),
        (role, reg) => {
            let v = r.get("value").map(|v| v.to_string()).unwrap_or_else(|| "(not a number)".into());
            let on = if s("equipment").is_empty() { String::new() } else { format!(" on {}", s("equipment")) };
            format!("{}:{} = {}{}", role, reg, v, on)
        }
    };
    match s("verdict") {
        "refused" => (format!("{}  REFUSED: {}", if what.is_empty() { "(a write)".into() } else { what }, s("why")), "refused"),
        "sent" => (format!("{}  sent by the host (id {})", what, s("id")), "sent"),
        "answered" => {
            // The module's reply, as the host logged it: the stand-in's
            // (stand_in), so what it says is what --writes made it say.
            let rp = r.get("reply");
            let said = match rp.and_then(|x| x.get("ok")).and_then(|x| x.as_bool()) {
                Some(true) => match rp.and_then(|x| x.get("readback")) {
                    Some(b) => format!("ok, read back {}", b),
                    None => "ok".to_string(),
                },
                Some(false) => format!(
                    "failed: {}",
                    rp.and_then(|x| x.get("detail")).and_then(|x| x.as_str()).unwrap_or("")
                ),
                None => "no reply the host could read".to_string(),
            };
            (format!("id {}  answered by tower-app's stand-in module: {}", s("id"), said), "answered")
        }
        v => (format!("{} {}", v, String::from_utf8_lossy(data)), "other"),
    }
}

pub fn run(dir: &Path, o: &Opts) -> Result<(), Fail> {
    project::lang_of(dir)?;
    let m = manifest::load(&dir.join("app.toml")).map_err(refused)?;
    let (rt_bin, apps_bin) = match find_runtime() {
        Some(b) if cfg!(target_os = "linux") && !o.docker => b,
        _ => return crate::docker::run_inside(dir, o),
    };

    // The rows first: a file that does not read is refused before anything starts.
    let tags = o.tags.clone().or_else(|| Some(dir.join("run/tags.csv")).filter(|p| p.is_file()));
    let rows = match &tags {
        Some(p) => read_tags(p)?,
        None => Vec::new(),
    };
    let grants = o.grants.clone().or_else(|| Some(dir.join("run/grants.conf")).filter(|p| p.is_file()));

    let wasm = if o.build {
        project::build(dir)?.1
    } else {
        let p = dir.join("build/app.wasm");
        let b = match crate::module::read(&p) {
            Ok(b) => b,
            Err(crate::module::ReadErr::Missing) => {
                return Err(could_not(format!("no {} - run without --no-build, or tower-app build", p.display())))
            }
            Err(e) => return Err(e.fail(&p)),
        };
        crate::module::check(&b, m.memory_pages as u64)
            .map_err(|why| refused(format!("the router would refuse build/app.wasm:\n  {}", why.join("\n  "))))?;
        b
    };

    let base = std::env::temp_dir().join(format!("tower-app-run-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let adir = base.join("apps").join(&m.name);
    fs::create_dir_all(&adir).map_err(|e| could_not(format!("cannot make {}: {}", adir.display(), e)))?;
    fs::copy(dir.join("app.toml"), adir.join("app.toml")).map_err(|e| could_not(e.to_string()))?;
    fs::write(adir.join("app.wasm"), &wasm).map_err(|e| could_not(e.to_string()))?;
    let netted = netted_grants(&base, &m, grants.as_deref(), o.network.as_deref())?;
    let shown = grants.clone();
    let net = Net { given: shown.as_deref(), grants: netted.as_deref() };
    let r = drive(&base, &rt_bin, &apps_bin, &m, &rows, &net, o);
    let _ = fs::remove_dir_all(&base);
    r
}

/// The run's grants: the file given (run/grants.conf or --grants), and
/// the one the host is handed when the run set `network` in it.
struct Net<'a> {
    given: Option<&'a Path>,
    grants: Option<&'a Path>,
}

/// The network a run gives the App: --network, else the grants' own
/// `network`, else "on" for an App that lists [[network]] and nothing for
/// one that does not (the host's "off"). Returns the grants file the host
/// is handed when it differs from the one given, and says which word won.
fn netted_grants(base: &Path, m: &manifest::Summary, grants: Option<&Path>, flag: Option<&str>) -> Result<Option<PathBuf>, Fail> {
    let text = match grants {
        Some(g) => fs::read_to_string(g).map_err(|e| could_not(format!("cannot read {}: {}", g.display(), e)))?,
        None => String::new(),
    };
    let said = grants_network(&text, &m.name);
    let word = match (flag, &said) {
        (Some(f), _) => f.to_string(),
        (None, Some(w)) => {
            println!("tower-app run: network {} (the grants' network)", w);
            return Ok(None);
        }
        (None, None) if m.nnet > 0 => "on".to_string(),
        (None, None) => return Ok(None),
    };
    println!(
        "tower-app run: network {}{}",
        word,
        match (flag, word.as_str()) {
            (Some(_), _) => " (--network)".to_string(),
            (None, _) => format!(" - {} lists {} [[network]] and the grants do not say; --network off runs it as a router before Tower turns it on", m.name, m.nnet),
        }
    );
    let out = base.join("netted-grants.conf");
    fs::write(&out, with_network(&text, &m.name, &m.version, &word)).map_err(|e| could_not(e.to_string()))?;
    Ok(Some(out))
}

/// The value of `network` in the [[app]] section named `name`, if it has one.
/// A grants line without its `#` comment, trimmed: a `#` outside a quoted
/// value ends the line, one inside a string stays, a backslash escaping the
/// next character there - the runtime's line reader (apps_grants.c) does the
/// same, so `[[app]] # the tank` is the App's section here as it is on the
/// router (the review of !895, round 4 - a trailing comment hid the section
/// and the run added a second one the runtime refused).
fn bare(line: &str) -> &str {
    let (mut instr, mut esc) = (false, false);
    for (i, c) in line.char_indices() {
        if instr {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                instr = false;
            }
        } else if c == '"' {
            instr = true;
        } else if c == '#' {
            return line[..i].trim();
        }
    }
    line.trim()
}

pub fn grants_network(text: &str, name: &str) -> Option<String> {
    // Section by section: TOML does not order keys, so the App's section
    // is found by its name wherever the name sits, and its network read
    // from the whole section (the review of !895 - a section with network
    // before name was read as saying nothing, and the run turned it on).
    let mut found = None;
    let mut sec: Option<(bool, Option<String>)> = None;
    let close = |sec: &mut Option<(bool, Option<String>)>, found: &mut Option<String>| {
        if let Some((true, Some(w))) = sec.take() {
            *found = Some(w);
        }
    };
    for line in text.lines() {
        let t = bare(line);
        if t.starts_with('[') {
            close(&mut sec, &mut found);
            sec = if t == "[[app]]" { Some((false, None)) } else { None };
            continue;
        }
        if let (Some(s), Some((k, v))) = (sec.as_mut(), t.split_once('=')) {
            let (k, v) = (k.trim(), v.trim().trim_matches('"'));
            if k == "name" {
                s.0 = v == name;
            } else if k == "network" {
                s.1 = Some(v.to_string());
            }
        }
    }
    close(&mut sec, &mut found);
    found
}

/// The grants with `network = "<word>"` in the App's [[app]] section: the
/// key replaced where the section has it, added after its name where it
/// has not, and a section of its own (name, version, network) where there
/// is none.
pub fn with_network(text: &str, name: &str, version: &str, word: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::with_capacity(lines.len() + 4);
    let mut i = 0;
    let mut placed = false;
    while i < lines.len() {
        let t = bare(lines[i]);
        if t == "[[app]]" {
            // the section runs to the next header
            let mut j = i + 1;
            while j < lines.len() && !bare(lines[j]).starts_with('[') {
                j += 1;
            }
            let sec = &lines[i..j];
            let mine = sec.iter().any(|l| bare(l).split_once('=').is_some_and(|(k, v)| k.trim() == "name" && v.trim().trim_matches('"') == name));
            if mine && !placed {
                out.push(lines[i].to_string());
                for l in &sec[1..] {
                    let key = bare(l).split_once('=').map(|(k, _)| k.trim());
                    if key == Some("network") {
                        continue;
                    }
                    out.push(l.to_string());
                    if key == Some("name") {
                        out.push(format!("network = \"{}\"", word));
                    }
                }
                placed = true;
            } else {
                out.extend(sec.iter().map(|l| l.to_string()));
            }
            i = j;
            continue;
        }
        out.push(lines[i].to_string());
        i += 1;
    }
    if !placed {
        out.push(String::new());
        out.push("# tower-app run: this App's network (--network, or on for an App that lists [[network]])".to_string());
        out.push("[[app]]".to_string());
        out.push(format!("name = \"{}\"", name));
        out.push(format!("version = \"{}\"", version));
        out.push(format!("network = \"{}\"", word));
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
}

/// app_on_net's reasons (tower.h TOWER_NET_R_*), for the counts' last error.
const NET_REASONS: [&str; 15] = [
    "none",
    "not listed",
    "blocked",
    "the connection limit",
    "the data limit",
    "network off",
    "the name did not resolve",
    "timed out",
    "every address refused it",
    "idle",
    "the far end closed",
    "an error once open",
    "no TLS on this runtime",
    "TLS",
    "no CA bundle",
];

/// What the host kept of the App's network this month: one line per
/// entry, from <store-dir>/<name>.net (mod_apps.c net_load's grammar:
/// "m <month>", then "e <entry> tx rx opened failed rf0..rf4 last_ok
/// last_err why", the entry by its name and "*" for none). The refusals
/// are counted in five kinds (apps_net.h APPNET_RF_*: not listed,
/// blocked, the connection limits, the data limit, off).
pub fn net_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() != 14 || f[0] != "e" {
            continue;
        }
        let n = |i: usize| f[i].parse::<u64>().unwrap_or(0);
        let name = if f[1] == "*" {
            "no entry (a name app.toml does not list, or a dev build's own destination)".to_string()
        } else {
            f[1].to_string()
        };
        let refused: u64 = (6..11).map(n).sum();
        let mut s = format!(
            "{}: sent {} bytes, received {}, {} connections opened, {} failed, {} refused",
            name,
            n(2),
            n(3),
            n(4),
            n(5),
            refused
        );
        let why = n(13) as usize;
        if n(12) > 0 {
            s.push_str(&format!("; last error: {}", NET_REASONS.get(why).copied().unwrap_or("another reason")));
        }
        out.push(s);
    }
    out
}

fn drive(
    base: &Path,
    rt_bin: &Path,
    apps_bin: &Path,
    m: &manifest::Summary,
    rows: &[Row],
    net: &Net,
    o: &Opts,
) -> Result<(), Fail> {
    let grants = net.given;
    let tick = m.tick_ms.max(1) as u64;
    let hold = o.hold.max(1);
    let port = free_port()?;
    let listen = format!("127.0.0.1:{}", port);
    let _rt = Proc(
        Command::new(rt_bin)
            .args(["--listen", &listen])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| could_not(format!("cannot start {}: {}", rt_bin.display(), e)))?,
    );
    let (tx, rx) = channel::<Ev>();
    let bus = dial(port, tx.clone()).map_err(could_not)?;
    let sub = format!(
        "SUB tag.app.{n}.> 1\r\nSUB rt.apps.{n}.write 2\r\nSUB rt.modbus.> 3\r\n",
        n = m.name
    );
    bus.send(sub.as_bytes()).map_err(|e| could_not(e.to_string()))?;

    // The stand-in's field: each tag's value as the rows and the taken
    // writes left it.
    let field: std::cell::RefCell<BTreeMap<String, serde_json::Value>> = Default::default();
    let rowed: std::cell::RefCell<BTreeMap<String, serde_json::Value>> = Default::default();
    let t0 = Instant::now();
    let say = |what: &str, text: &str| println!("{:>8.3}s  {:<8} {}", t0.elapsed().as_secs_f64(), what, text);
    let publish_row = |r: &Row| {
        // A row moves the stand-in's field where its value differs from
        // the row before's: a taken write holds until a row says
        // otherwise, not until a row says the same again. Where it holds,
        // the tag carries the field's value, as a router's poll after the
        // write does, so tag_get and read_now agree (MR !836 review 2).
        let mut shown = Vec::new();
        for (tag, rec, s) in &r.cells {
            let mut j = serde_json::from_str::<serde_json::Value>(rec).ok();
            let v = j.as_ref().and_then(|j| j.get("v").cloned()).unwrap_or(serde_json::Value::Null);
            let mut body = rec.clone();
            let mut said = format!("{} = {}", tag, s);
            if rowed.borrow().get(tag) != Some(&v) {
                field.borrow_mut().insert(tag.clone(), v.clone());
                rowed.borrow_mut().insert(tag.clone(), v);
            } else if let (Some(held), Some(o)) = (
                field.borrow().get(tag).filter(|h| **h != v).cloned(),
                j.as_mut().and_then(|j| j.as_object_mut()),
            ) {
                said = format!("{} = {} (the row repeats {}, so the taken write holds)", tag, held, s);
                o.insert("v".to_string(), held);
                body = serde_json::Value::Object(o.clone()).to_string();
            }
            let _ = bus.publish(&format!("tag.{}", tag), None, body.as_bytes());
            shown.push(said);
        }
        if !shown.is_empty() {
            say("tags", &shown.join(", "));
        }
    };

    println!(
        "tower-app run: {} {} under edge-runtime-apps ({}), tick {} ms{}",
        m.name,
        m.version,
        apps_bin.display(),
        tick,
        match grants {
            Some(g) => format!(", grants {}", g.display()),
            // api 2: the grants file is the router's [[app]] section, which
            // maps each use (roles, uses = ["use:register:min:max:iv"]) and
            // carries Tower's settings (config = ["key=value"]); without it
            // every use is unmapped, as on a router nothing has given one
            None if m.api >= 2 => {
                ", no grants: every use is unmapped (reads are missing, writes refused), settings are their defaults".to_string()
            }
            None => ", no grants: every write is refused".to_string(),
        }
    );
    // The first row is in the runtime's cache before the App starts, so the
    // host's seed hands it over at the App's first tick, as on a router.
    let mut next = 0usize;
    if let Some(r) = rows.first() {
        if r.at_ms.unwrap_or(0) == 0 {
            publish_row(r);
            next = 1;
        }
    }

    // No grants given is a router whose runtime.conf grants this App
    // nothing - not one with no runtime.conf, which the host reads as a
    // conf it cannot read.
    let none = base.join("no-grants.conf");
    let grants_path = match net.grants.or(grants) {
        Some(g) => g.to_path_buf(),
        None => {
            fs::write(&none, "# tower-app run: no grants were given (run/grants.conf or --grants)\n")
                .map_err(|e| could_not(e.to_string()))?;
            none
        }
    };
    let mut cmd = Command::new(apps_bin);
    cmd.arg("--base").arg(base).args(["--server", &listen]).arg("--grants").arg(&grants_path);
    let mut child = cmd
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| could_not(format!("cannot start {}: {}", apps_bin.display(), e)))?;
    let err = child.stderr.take().unwrap();
    let mut apps = Proc(child);
    let htx = tx.clone();
    std::thread::spawn(move || {
        for l in BufReader::new(err).lines().map_while(Result::ok) {
            let _ = htx.send(Ev::Host(l));
        }
        let _ = htx.send(Ev::HostGone);
    });

    // WHEN THE RUN'S CLOCK STARTS: the App's first tick, as best today's
    // host lets us see it (MR !575 review #2). "started (pid ...)" is the
    // fork, before the module loads and app_init runs, so a run timed from
    // it can end before the App ever ticked. In order of preference:
    //   1. "<App> ticked: ..." - the line the host logs at the first
    //      heartbeat after app_init (a runtime change that ships with the
    //      next runtime cut; today's host does not print it);
    //   2. the App's first sign of life on the bus or in the log after the
    //      fork: a publish, a log line or a write record. It can come from
    //      app_init rather than a tick, which starts the clock a little
    //      early - never later than the first tick that says anything;
    //   3. the fork, once tick_ms + 3 s have passed with no sign: the
    //      host's watchdog ends an App that has not ticked by tick_ms + its
    //      2 s budget after loading, so an App silent that long is ticking
    //      without saying so, or has been ended (and the host says so).
    // The 20 s bound is on the wait for the FORK only; once the host has
    // started the App, the wait for a sign is tick_ms + 3 s, whatever
    // tick_ms is - up to a minute (MR !575 re-review #1: a quiet App with a
    // 30 s tick was failed as "not started").
    //
    // ROWS are paced on the App's tick grid from the same moment - except
    // that while the wait for a sign lasts they are held, and when (3)
    // ends it the rows still to play go out on the fork's grid from the
    // next slot on, one per --hold ticks, never all at once to catch up
    // (re-review #2: held rows came out bunched, and the App missed one).
    // --ticks is still counted from the fork then. A replay's remaining
    // rows play at their own times from the moment (3) fired.
    let mut started: Option<Instant> = None;
    let mut row_anchor: Option<Instant> = None;
    let mut shift: u64 = 0; // grid slots the held rows were moved on by
    let mut fork_at: Option<Instant> = None;
    let mut ticked_line = false;
    let mut refusal: Option<String> = None;
    let mut ends = 0;
    let mut history: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let (mut sent, mut refused_n) = (0, 0);
    let timed = rows.iter().any(|r| r.at_ms.is_some());
    let last_ms = |rows: &[Row]| rows.iter().filter_map(|r| r.at_ms).max().unwrap_or(0);
    let ms = Duration::from_millis;
    // When the run ends: --ticks from the run's start; otherwise when the
    // rows are played, on the rows' own clock.
    let end_at = |s: Instant, ra: Instant, shift: u64| match o.ticks {
        Some(t) => s + ms(t * tick),
        None if timed => ra + ms(last_ms(rows) + 2 * tick),
        None if rows.is_empty() => s + ms(10 * tick),
        None => ra + ms(((rows.len() as u64 + shift) * hold + 1) * tick),
    };
    let start_by = t0 + Duration::from_secs(20);

    loop {
        let now = Instant::now();
        // When the next thing is due: a row, or the end.
        let due = match started {
            None => match fork_at {
                Some(f) => f + ms(tick + 3000),
                None => start_by,
            },
            Some(s) => {
                let ra = row_anchor.unwrap_or(s);
                let row_at = rows.get(next).map(|r| match r.at_ms {
                    Some(t) => ra + ms(t),
                    // Half a tick before the tick it is for: the host's
                    // tick clock starts as the App does, so a row lands
                    // between two ticks rather than on one.
                    None => ra + ms(((next as u64 + shift) * hold * tick).saturating_sub(tick / 2)),
                });
                let end = end_at(s, ra, shift);
                row_at.map(|r| r.min(end)).unwrap_or(end)
            }
        };
        match rx.recv_timeout(due.saturating_duration_since(now)) {
            Ok(Ev::Msg { subject, reply, data }) => {
                // (2) a publish or a write record is the App's sign of life
                if started.is_none() && fork_at.is_some() && (subject.starts_with("tag.") || subject.starts_with("rt.apps.")) {
                    started = Some(Instant::now());
                    row_anchor = started;
                }
                if subject.starts_with("tag.") {
                    let tag = &subject[4..];
                    let v = shown_record(&data);
                    say("publish", &format!("{} = {}", tag, v));
                    let h = history.entry(tag.to_string()).or_default();
                    if h.last() != Some(&v) {
                        h.push(v);
                    }
                } else if subject.starts_with("rt.apps.") {
                    let (line, kind) = shown_write(&data);
                    match kind {
                        "sent" => sent += 1,
                        "refused" => refused_n += 1,
                        _ => {}
                    }
                    say("write", &line);
                } else if subject.starts_with("rt.modbus.") && (subject.ends_with(".write") || subject.ends_with(".read")) {
                    let (answer, shown, poll) = stand_in(&subject, &data, o.writes, &field);
                    say("modbus", &shown);
                    if let Some(r) = reply {
                        let _ = bus.publish(&r, None, answer.as_bytes());
                    }
                    if let Some((tag, v)) = poll {
                        let rec = format!("{{\"v\":{},\"q\":\"good\",\"src\":\"tower-app\"}}", v);
                        let _ = bus.publish(&format!("tag.{}", tag), None, rec.as_bytes());
                        say("tags", &format!("{} = {} (the write, as the next poll)", tag, v));
                    }
                }
            }
            Ok(Ev::Host(l)) => {
                if let Some(i) = l.find(&format!("[app {}] ", m.name)) {
                    let level = if l.contains("E! ") {
                        "error"
                    } else if l.contains("W! ") {
                        "warn"
                    } else if l.contains("D! ") {
                        "debug"
                    } else {
                        "info"
                    };
                    say("log", &format!("{}: {}", level, &l[i + m.name.len() + 7..]));
                    // (2) a log line is a sign of life too
                    if started.is_none() && fork_at.is_some() {
                        started = Some(Instant::now());
                        row_anchor = started;
                    }
                } else if let Some(i) = l.find("[apps] ") {
                    let text = &l[i + 7..];
                    say("host", text);
                    // (1) the host's own word for the first tick: it wins even
                    // over a sign of life that came first from app_init
                    if text.starts_with(&format!("{} ticked: ", m.name)) && !ticked_line {
                        ticked_line = true;
                        started = Some(Instant::now());
                        // the rows move with it only if none has gone out
                        // since the seed: a row is never played twice
                        if next <= 1 {
                            row_anchor = started;
                            shift = 0;
                        }
                    } else if text.starts_with(&format!("{} ", m.name)) && text.contains(" started (pid ") && fork_at.is_none() {
                        fork_at = Some(Instant::now());
                    } else if text.starts_with(&format!("{} refused: ", m.name)) {
                        refusal = Some(text.to_string());
                    } else if text.starts_with(&format!("{} ended: ", m.name)) || text.starts_with(&format!("{} parked", m.name)) {
                        ends += 1;
                    }
                }
            }
            Ok(Ev::BusGone) => return Err(could_not("edge-runtime went away during the run")),
            // The host ended before the run did: whatever the App did after
            // is unknown, so the run is not a pass (MR !575 review #1).
            Ok(Ev::HostGone) => {
                let until = Instant::now() + Duration::from_secs(2);
                let status = loop {
                    match apps.0.try_wait() {
                        Ok(Some(st)) => break format!("{}", st),
                        Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
                        _ => break "still running, with its output closed".to_string(),
                    }
                };
                summary(m, &history, sent, refused_n, rows.len(), next);
                return Err(could_not(format!(
                    "the App host (edge-runtime-apps) ended during the run ({}); its last lines are above, and nothing after them was seen",
                    status
                )));
            }
            Err(RecvTimeoutError::Timeout) => {
                let now = Instant::now();
                match started {
                    None if refusal.is_some() => break,
                    // (3) no sign since the fork for tick_ms + 3 s
                    None if fork_at.is_some_and(|f| now >= f + ms(tick + 3000)) => {
                        let f = fork_at.unwrap();
                        say("host", "(tower-app) the App has said nothing since it was started: timing the run from its start");
                        started = Some(f);
                        if timed {
                            row_anchor = Some(now);
                        } else {
                            // the first slot of the fork's grid still ahead
                            let step = hold * tick;
                            let mut k = next as u64;
                            while f + ms((k * step).saturating_sub(tick / 2)) <= now {
                                k += 1;
                            }
                            row_anchor = Some(f);
                            shift = k - next as u64;
                        }
                    }
                    None if fork_at.is_some() => {}
                    None => return Err(could_not(
                        "the App host did not start the App within 20 s (its lines are above)",
                    )),
                    Some(s) => {
                        if now >= end_at(s, row_anchor.unwrap_or(s), shift) {
                            break;
                        }
                        if let Some(r) = rows.get(next) {
                            publish_row(r);
                            next += 1;
                        }
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if refusal.is_some() && started.is_none() {
            // Give the host a moment to say anything else, then stop.
            let until = Instant::now() + Duration::from_millis(300);
            while let Ok(Ev::Host(l)) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                if let Some(i) = l.find("[apps] ") {
                    say("host", &l[i + 7..]);
                }
            }
            break;
        }
    }
    summary(m, &history, sent, refused_n, rows.len(), next);
    // The host saves the counts as it stops (SIGTERM, Proc's drop).
    drop(apps);
    let counts = fs::read_to_string(base.join("app-store").join(format!("{}.net", m.name))).unwrap_or_default();
    let lines = net_lines(&counts);
    if !lines.is_empty() || m.nnet > 0 {
        println!("--- {}'s network (this run):", m.name);
        if lines.is_empty() {
            println!("  no counts were recorded");
        }
        for l in lines {
            println!("  {}", l);
        }
    }
    if let Some(r) = refusal {
        return Err(refused(format!("the App host refused the App: {}", r)));
    }
    if ends > 0 {
        // Spelled out, never "time(s)": Tower's App builder quotes this line
        // to the partner as the test run's failure (ui-rules S1-15).
        let times = if ends == 1 { "once".to_string() } else { format!("{} times", ends) };
        return Err(refused(format!("the App ended {} during the run (the host's lines say why)", times)));
    }
    Ok(())
}

/// The Modbus module's stand-in: rt.modbus.<key>.read or .write with a
/// body naming a register, against `field`. Its answer in the module's
/// shape (serve.c: "ok", a read's "value", a write's "readback",
/// "detail"), the line to print, and a taken write's tag and value to
/// publish.
fn stand_in(
    subject: &str,
    data: &[u8],
    writes: Writes,
    field: &std::cell::RefCell<BTreeMap<String, serde_json::Value>>,
) -> (String, String, Option<(String, String)>) {
    let rest = &subject["rt.modbus.".len()..];
    let (key, verb) = rest.rsplit_once('.').unwrap_or((rest, ""));
    let body: serde_json::Value = serde_json::from_slice(data).unwrap_or(serde_json::Value::Null);
    let name = body.get("name").and_then(|n| n.as_str()).unwrap_or("");
    let tag = format!("{}.{}", key, name);
    let said = |s: &str| serde_json::to_string(s).unwrap();
    let held = field.borrow().get(&tag).cloned();
    if verb == "read" {
        return match held {
            Some(v) if !name.is_empty() => (
                format!("{{\"ok\":true,\"name\":{},\"value\":{}}}", said(name), v),
                format!("read {} = {} (tower-app's stand-in module)", tag, v),
                None,
            ),
            _ => (
                format!("{{\"ok\":false,\"detail\":{}}}", said(&format!("tower-app run: no row has published {}", tag))),
                format!("read {}: no row has published it, so the stand-in answers that it failed", tag),
                None,
            ),
        };
    }
    let value = body.get("value").cloned().unwrap_or(serde_json::Value::Null);
    let id = body.get("id").and_then(|n| n.as_str()).unwrap_or("");
    match writes {
        Writes::Refuse => (
            format!("{{\"ok\":false,\"name\":{},\"detail\":\"tower-app run --writes refuse: the stand-in refused it\"}}", said(name)),
            format!("id {}  {} = {} refused by tower-app's stand-in module (--writes refuse)", id, tag, value),
            None,
        ),
        Writes::Ignore => {
            let back = held.unwrap_or(serde_json::Value::Null);
            (
                format!("{{\"ok\":true,\"name\":{},\"detail\":\"\",\"readback\":{}}}", said(name), back),
                format!("id {}  {} = {} answered by tower-app's stand-in module, which did not move: read back {} (--writes ignore)", id, tag, value, back),
                None,
            )
        }
        Writes::Take => {
            field.borrow_mut().insert(tag.clone(), value.clone());
            (
                format!("{{\"ok\":true,\"name\":{},\"detail\":\"\",\"readback\":{}}}", said(name), value),
                format!("id {}  {} = {} taken by tower-app's stand-in module: read back {}", id, tag, value, value),
                Some((tag, value.to_string())),
            )
        }
    }
}

fn summary(m: &manifest::Summary, h: &BTreeMap<String, Vec<String>>, sent: usize, refused_n: usize, rows: usize, played: usize) {
    println!("--- {} published (each value in order, repeats folded):", m.name);
    if h.is_empty() {
        println!("  nothing");
    }
    let w = h.keys().map(|k| k.len()).max().unwrap_or(0);
    for (k, v) in h {
        println!("  {:<w$}  {}", k, v.join(", "), w = w);
    }
    if !m.pub_keys.is_empty() {
        println!("--- {} sends to the platform (app.toml's [[publish]]):", m.name);
        let own = format!("app.{}.", m.name);
        for key in &m.pub_keys {
            let tag = format!("{}{}", own, key);
            let went = h.get(&tag).map(|v| !v.is_empty()).unwrap_or(false);
            println!("  {}  as {}  {}", tag, platform_key(&m.name, key), if went { "- its values are above" } else { "- nothing sent" });
        }
    }
    println!("--- writes: {} sent, {} refused; rows played: {} of {}", sent, refused_n, played, rows);
}

/// The key a router sends a [[publish]] value as on the platform:
/// app_<name>.<key>, the name's characters other than letters, digits and
/// _ as _ (board O; Tower composes the same key).
pub fn platform_key(name: &str, key: &str) -> String {
    let n: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    format!("app_{}.{}", n, key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_platform_key_is_app_and_the_name_kept_to_word_characters() {
        assert_eq!(platform_key("tank-alarm", "tank_level_pct"), "app_tank_alarm.tank_level_pct");
        assert_eq!(platform_key("a@b+c", "k"), "app_a_b_c.k");
    }

    fn one(s: &str) -> Field {
        let mut f = split_csv(s).unwrap();
        assert_eq!(f.len(), 1, "{:?}", f);
        f.remove(0)
    }

    #[test]
    fn cells() {
        let rec = |s: &str| cell(&one(s)).map(|c| c.0);
        assert_eq!(rec(""), None);
        assert_eq!(rec("42").unwrap(), "{\"v\":42,\"q\":\"good\",\"src\":\"tower-app\"}");
        assert_eq!(rec("4.5@stale").unwrap(), "{\"v\":4.5,\"q\":\"stale\",\"src\":\"tower-app\"}");
        assert_eq!(rec("null@bad").unwrap(), "{\"v\":null,\"q\":\"bad\",\"src\":\"tower-app\"}");
        assert_eq!(rec("n/a").unwrap(), "{\"v\":\"n/a\",\"q\":\"good\",\"src\":\"tower-app\"}");
        assert_eq!(rec("\"x@y\"").unwrap(), "{\"v\":\"x@y\",\"q\":\"good\",\"src\":\"tower-app\"}");
        assert_eq!(rec("inf").unwrap(), "{\"v\":\"inf\",\"q\":\"good\",\"src\":\"tower-app\"}");
        // quoted is text, with its quality after the closing quote
        assert_eq!(rec("\"42\"@stale").unwrap(), "{\"v\":\"42\",\"q\":\"stale\",\"src\":\"tower-app\"}");
        assert_eq!(rec("\"\"").unwrap(), "{\"v\":\"\",\"q\":\"good\",\"src\":\"tower-app\"}");
    }

    /// Numbers Rust reads and JSON does not go out as JSON (review #3).
    #[test]
    fn numbers_go_out_as_json() {
        for (typed, sent) in [("+1", "1.0"), ("01", "1.0"), (".5", "0.5"), ("1.", "1.0"), ("-0.25", "-0.25"), ("1e3", "1e3")] {
            let r = cell(&one(typed)).unwrap().0;
            let v: serde_json::Value = serde_json::from_str(&r).unwrap_or_else(|e| panic!("{} -> {} is not JSON: {}", typed, r, e));
            assert!(v["v"].is_number(), "{} -> {}", typed, r);
            assert!(r.contains(&format!("\"v\":{},", sent)), "{} -> {}", typed, r);
        }
    }

    /// Quoted fields keep their commas and lose their quotes (review #4).
    /// The Modbus module's stand-in answers in serve.c's shape: a read with
    /// the field's value, a taken write with its read-back (which the field
    /// then holds), an ignored one with what the field held, a refused one
    /// with ok false.
    #[test]
    fn the_stand_in_reads_and_writes_its_field() {
        let field: std::cell::RefCell<BTreeMap<String, serde_json::Value>> = Default::default();
        field.borrow_mut().insert("vfd1.freq".into(), serde_json::json!(40));
        let read = |f: &std::cell::RefCell<BTreeMap<String, serde_json::Value>>, name: &str| {
            let (a, _, _) = stand_in("rt.modbus.vfd1.read", format!("{{\"name\":\"{}\"}}", name).as_bytes(), Writes::Take, f);
            serde_json::from_str::<serde_json::Value>(&a).unwrap()
        };
        assert_eq!(read(&field, "freq")["value"], 40);
        assert_eq!(read(&field, "nope")["ok"], false);
        let w = br#"{"name":"freq","id":"7","from":"app:x","value":45}"#;
        let (a, _, poll) = stand_in("rt.modbus.vfd1.write", w, Writes::Ignore, &field);
        assert_eq!(serde_json::from_str::<serde_json::Value>(&a).unwrap()["readback"], 40);
        assert!(poll.is_none());
        let (a, _, _) = stand_in("rt.modbus.vfd1.write", w, Writes::Refuse, &field);
        assert_eq!(serde_json::from_str::<serde_json::Value>(&a).unwrap()["ok"], false);
        let (a, _, poll) = stand_in("rt.modbus.vfd1.write", w, Writes::Take, &field);
        assert_eq!(serde_json::from_str::<serde_json::Value>(&a).unwrap()["readback"], 45);
        assert_eq!(poll, Some(("vfd1.freq".to_string(), "45".to_string())));
        assert_eq!(read(&field, "freq")["value"], 45);
    }

    #[test]
    fn csv_quoting() {
        let f = split_csv(" \"pump,offline\" , 3 ,\"say \"\"hi\"\"\"@bad,").unwrap();
        assert_eq!(f.len(), 4);
        assert_eq!((f[0].text.as_str(), f[0].quoted), ("pump,offline", true));
        assert_eq!((f[1].text.as_str(), f[1].quoted), ("3", false));
        assert_eq!((f[2].text.as_str(), f[2].quality.as_deref()), ("say \"hi\"", Some("bad")));
        assert_eq!((f[3].text.as_str(), f[3].quoted), ("", false));
        assert!(split_csv("\"open").is_err());
        assert!(split_csv("\"x\" y").is_err());
    }

    fn tags(name: &str, body: &str) -> Result<Vec<Row>, Fail> {
        let p = std::env::temp_dir().join(format!("tower-app-unit-{}-{}.csv", std::process::id(), name));
        fs::write(&p, body).unwrap();
        let r = read_tags(&p);
        let _ = fs::remove_file(&p);
        r
    }

    /// A column the bus would refuse is refused, naming it (review #1).
    #[test]
    fn a_tag_name_the_bus_refuses_is_refused() {
        for (header, col, name) in [
            ("\"tank 1\",a.x", 1, "\"tank 1\""),
            ("a.x,tank..level", 2, "\"tank..level\""),
            ("t_ms,pump1.>", 2, "\"pump1.>\""),
            ("a.x,.lead", 2, "\".lead\""),
        ] {
            match tags("badname", &format!("{}\n1,2\n", header)) {
                Err(Fail(1, why)) => {
                    assert!(why.contains(&format!("column {} ({})", col, name)), "{}: {}", header, why)
                }
                Err(Fail(c, why)) => panic!("{}: exit {}: {}", header, c, why),
                Ok(_) => panic!("{} was taken", header),
            }
        }
        assert!(tags("goodname", "\"tank1.level\",pump_1.freq\n1,2\n").is_ok());
    }

    #[test]
    fn a_quoted_header_and_a_quoted_comma_read_whole() {
        let rows = tags("quoted", "\"tank1.level\",\"pump1.state\"\n50,\"pump,offline\"\n").unwrap();
        assert_eq!(rows[0].cells[0].0, "tank1.level");
        assert_eq!(rows[0].cells[1].0, "pump1.state");
        assert!(rows[0].cells[1].1.contains("\"v\":\"pump,offline\""), "{}", rows[0].cells[1].1);
    }

    /// A replay's t_ms that goes down is refused, naming its line (#5).
    #[test]
    fn a_replay_that_goes_back_in_time_is_refused() {
        match tags("backwards", "# a replay\nt_ms,a.x\n0,1\n700,2\n350,3\n") {
            Err(Fail(1, why)) => assert!(why.contains("line 5: t_ms 350 is before line 4's 700"), "{}", why),
            Err(Fail(c, why)) => panic!("exit {}: {}", c, why),
            Ok(_) => panic!("a falling t_ms was taken"),
        }
        assert!(tags("same-time", "t_ms,a.x\n0,1\n700,2\n700,3\n").is_ok());
    }

    /// The network a run gives: the grants' word is found in the App's own
    /// section only, replaced or added after its name, and a section is
    /// made where the grants have none - the host's parser wants a name
    /// and a version in it (apps_grants.c app_close).
    #[test]
    fn the_runs_network_goes_into_the_apps_own_section() {
        let g = "[[app]]\nname = \"other\"\nversion = \"1.0.0\"\nnetwork = \"off\"\n\n[[app]]\nname = \"poster\"\nversion = \"0.1.0\"\nroles = []\n";
        assert_eq!(grants_network(g, "other").as_deref(), Some("off"));
        assert_eq!(grants_network(g, "poster"), None);
        let w = with_network(g, "poster", "0.1.0", "dev");
        assert_eq!(grants_network(&w, "poster").as_deref(), Some("dev"));
        assert_eq!(grants_network(&w, "other").as_deref(), Some("off"));
        assert!(w.contains("name = \"poster\"\nnetwork = \"dev\"\nversion"), "{}", w);
        let again = with_network(&w, "poster", "0.1.0", "on");
        assert_eq!(again.matches("network = ").count(), 2, "{}", again);
        assert_eq!(grants_network(&again, "poster").as_deref(), Some("on"));
        // network before name: still the App's own word, and replaced
        // (the review of !895)
        let first = "[[app]]\nnetwork = \"off\"\nname = \"pinger\"\nversion = \"1.0.0\"\n";
        assert_eq!(grants_network(first, "pinger").as_deref(), Some("off"));
        assert_eq!(grants_network(first, "other"), None);
        let swapped = with_network(first, "pinger", "1.0.0", "on");
        assert_eq!(swapped.matches("network = ").count(), 1, "{}", swapped);
        assert_eq!(grants_network(&swapped, "pinger").as_deref(), Some("on"));
        // a comment on the header or the name line: still the App's own
        // section, as the runtime reads it (the review of !895, round 4);
        // a '#' inside a quoted value is the value's
        for g in [
            "[[app]] # the tank sample\nname = \"level-post\"\nversion = \"0.1.0\"\nnetwork = \"off\"\n",
            "[[app]]\nname = \"level-post\" # mine\nversion = \"0.1.0\"\nnetwork = \"off\" # for now\n",
        ] {
            assert_eq!(grants_network(g, "level-post").as_deref(), Some("off"), "{}", g);
            let w = with_network(g, "level-post", "0.1.0", "on");
            assert_eq!(w.matches("[[app]]").count(), 1, "{}", w);
            assert_eq!(w.matches("network = ").count(), 1, "{}", w);
            assert_eq!(grants_network(&w, "level-post").as_deref(), Some("on"), "{}", w);
        }
        let hash = "[[app]]\nname = \"a#b\"\nversion = \"1.0.0\"\nnetwork = \"dev\"\n";
        assert_eq!(grants_network(hash, "a#b").as_deref(), Some("dev"));
        assert_eq!(grants_network(hash, "a"), None);
        let fresh = with_network("", "poster", "0.1.0", "on");
        assert!(fresh.contains("[[app]]\nname = \"poster\"\nversion = \"0.1.0\"\nnetwork = \"on\"\n"), "{}", fresh);
    }

    /// net_save's lines are kept by entry name ("*" for none), each reads
    /// as one sentence an author can act on, and a line in the positional
    /// shape a runtime before the review of !893 wrote is skipped.
    #[test]
    fn the_network_counts_read_by_entry() {
        let saved = "m 202612\ne api 1200 3400 2 1 0 0 0 0 0 1766000000 1766000100 10\ne * 0 0 0 0 3 0 0 0 0 0 1766000200 1\ns 0 9 9 9 9 0 0 0 0 0 0 0 0\n";
        let lines = net_lines(saved);
        assert_eq!(lines.len(), 2, "{:?}", lines);
        assert_eq!(lines[0], "api: sent 1200 bytes, received 3400, 2 connections opened, 1 failed, 0 refused; last error: the far end closed");
        assert!(lines[1].starts_with("no entry (") && lines[1].contains("3 refused; last error: not listed"), "{}", lines[1]);
    }
}
