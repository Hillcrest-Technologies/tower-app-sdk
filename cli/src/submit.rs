//! `tower-app submit`: pack the App, then send the bundle to Tower (K6a).
//!
//! What it sends is exactly what `pack` writes - the source, its lock
//! file, app.toml, app.wasm and SHA256SUMS - to POST /api/v1/apps/submissions
//! (apps/partners/api.py), with a key the partner made on My Apps. Tower
//! checks the sums, builds the source itself and a reviewer decides; this
//! command prints where the version has got to and the page to follow it on.
//!
//! WHY CURL AND NOT AN HTTP CRATE. The command line has no HTTPS client,
//! and the one it would need (a TLS stack and its roots) is the largest
//! dependency it would carry, for one request. curl ships with Windows 10
//! and later, macOS and every Linux the SDK supports, and does TLS with the
//! system's own trust (K6a's plan, the coordinator's OK of 2026-12-06). The
//! key reaches curl on its STDIN as a config line, never on its command
//! line, so it is not in a process list or a shell history.
//!
//! `--no-source` (K6d) packs app.toml and app.wasm alone (project::
//! pack_without_source) and says so in the request's `no_source` field:
//! Tower runs the manifest checks, builds nothing, and a reviewer can allow
//! the version for the partner's own customers only.
//!
//! BOUNDARY: curl's own trust decides the certificate; a corporate proxy is
//! curl's settings (HTTPS_PROXY), not this command's. Without curl, submit
//! says so (exit 2) and points at the page's upload - except with
//! --no-source, which that page does not take (it reads a bundle's source),
//! so there it says to install curl (review of !721).
use crate::{could_not, project, refused, Fail};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

pub const KEY_VAR: &str = "TOWER_APP_KEY";
pub const URL_VAR: &str = "TOWER_APP_URL";
const PATH: &str = "/api/v1/apps/submissions";

/// The submissions endpoint under the Tower the partner named. HTTPS only,
/// but for a Tower on this machine (a developer's), because the key rides
/// in the request.
pub fn endpoint(tower: &str) -> Result<String, Fail> {
    let t = tower.trim().trim_end_matches('/');
    let local = ["http://localhost", "http://127.0.0.1", "http://[::1]"]
        .iter()
        .any(|p| t == *p || t.starts_with(&format!("{}:", p)) || t.starts_with(&format!("{}/", p)));
    if !(t.starts_with("https://") || local) {
        return Err(could_not(format!(
            "{} is not an https:// address: the key travels in the request, so submit sends only over HTTPS",
            tower
        )));
    }
    if t.chars().any(|c| c.is_whitespace() || c == '"' || c == '\\') {
        return Err(could_not(format!("{} is not an address", tower)));
    }
    Ok(format!("{}{}", t, PATH))
}

/// curl's config, read from its stdin: the key as a header. A key is
/// Tower's (tak_ and hex), so anything else is refused before it is sent.
pub fn curl_config(key: &str) -> Result<String, Fail> {
    let k = key.trim();
    if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(could_not(format!(
            "{} does not hold a key from Tower: make one on My Apps and set it",
            KEY_VAR
        )));
    }
    Ok(format!("header = \"Authorization: Bearer {}\"\n", k))
}

/// Tower's answer, as the sentence to print or the failure to exit with.
/// `body` is Tower's JSON (apps/partners/api.py says its shape).
pub fn answer(status: u16, body: &str) -> Result<String, Fail> {
    let v: serde_json::Value = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    match status {
        201 => Ok(format!(
            "sent {} {}: {}.{} Follow it on My Apps: {}",
            s("app"),
            s("version"),
            s("state_label"),
            if is_dev(&s("version")) {
                " A dev build: no review, only your customers' test routers once its checks pass."
            } else {
                ""
            },
            s("page")
        )),
        400 => Err(refused(format!("Tower refused the bundle: {}", s("detail")))),
        401 => Err(could_not(format!(
            "Tower does not know the key in {}: it was revoked or mistyped - make one on My Apps",
            KEY_VAR
        ))),
        429 => Err(could_not("Tower has had 30 sends from this key in the last hour: try again later")),
        0 => Err(could_not("Tower gave no answer")),
        n => Err(could_not(format!("Tower answered HTTP {}{}", n, {
            let d = s("detail");
            if d.is_empty() { String::new() } else { format!(": {}", d) }
        }))),
    }
}

/// Tower's dev build spelling (apps/partners/dev_builds.py, DEV): digits
/// and dots, then -dev.N. Tower decides what such a version is; this only
/// says so in the line submit prints (2026-12-19).
pub fn is_dev(version: &str) -> bool {
    let Some((base, n)) = version.split_once("-dev.") else { return false };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    digits(n) && base.split('.').all(digits)
}

pub fn submit(dir: &Path, tower: Option<String>, no_source: bool) -> Result<(), Fail> {
    let tower = match tower.or_else(|| std::env::var(URL_VAR).ok()).filter(|t| !t.trim().is_empty()) {
        Some(t) => t,
        None => {
            return Err(could_not(format!(
                "which Tower? Pass --tower https://... or set {}",
                URL_VAR
            )))
        }
    };
    let url = endpoint(&tower)?;
    let config = curl_config(&std::env::var(KEY_VAR).unwrap_or_default())?;
    let bundle = if no_source { project::pack_without_source(dir)? } else { project::pack_to(dir)? };
    send(&bundle, &url, &config, no_source)
}

/// What submit says when there is no curl to send with. My Apps' Send a
/// version takes a bundle with its source only, so a bundle without source
/// is not pointed at it.
fn no_curl(bundle: &Path, no_source: bool) -> String {
    if no_source {
        "curl is not installed here, and a version without source can only be sent with it: install curl and run submit --no-source again".to_string()
    } else {
        format!("curl is not installed here: upload {} with Send a version on My Apps instead", bundle.display())
    }
}

fn send(bundle: &Path, url: &str, config: &str, no_source: bool) -> Result<(), Fail> {
    // Run in the bundle's directory and name the file bare: pack spells it
    // from [A-Za-z0-9._+-] alone, so no quoting rule of -F's can bite.
    let dist = bundle.parent().unwrap_or(Path::new("."));
    let name = bundle.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let mut child = match Command::new("curl")
        .current_dir(dist)
        .args(["--silent", "--show-error", "--config", "-", "--output", "-"])
        .args(["--write-out", "\n%{http_code}"])
        .args(["--form", &format!("bundle=@{};type=application/gzip", name)])
        .args(if no_source { &["--form", "no_source=1"][..] } else { &[][..] })
        .arg(url)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(_) => return Err(could_not(no_curl(bundle, no_source))),
    };
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(config.as_bytes())
            .map_err(|e| could_not(format!("could not hand curl the key: {}", e)))?;
    }
    let out = child.wait_with_output().map_err(|e| could_not(format!("curl did not finish: {}", e)))?;
    if !out.status.success() {
        return Err(could_not(format!(
            "could not reach Tower: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", &text));
    let status = code.trim().parse::<u16>().unwrap_or(0);
    println!("{}", answer(status, body)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_is_https_or_this_machine() {
        assert_eq!(endpoint("https://tower.example/").unwrap(), "https://tower.example/api/v1/apps/submissions");
        assert_eq!(endpoint("http://localhost:8000").unwrap(), "http://localhost:8000/api/v1/apps/submissions");
        assert_eq!(endpoint("http://127.0.0.1").unwrap(), "http://127.0.0.1/api/v1/apps/submissions");
        for bad in ["http://tower.example", "http://localhost.evil.example", "tower.example", "https://a b"] {
            assert_eq!(endpoint(bad).unwrap_err().0, 2, "{}", bad);
        }
    }

    #[test]
    fn the_key_goes_in_a_header_and_nothing_else_does() {
        assert_eq!(curl_config(" tak_0a1b \n").unwrap(), "header = \"Authorization: Bearer tak_0a1b\"\n");
        for bad in ["", "tak_1\"\nurl = \"https://elsewhere", "tak 1", "tak-1"] {
            assert_eq!(curl_config(bad).unwrap_err().0, 2, "{:?}", bad);
        }
    }

    #[test]
    fn towers_answers() {
        let ok = answer(
            201,
            r#"{"app":"tank-alarm","version":"1.2.0","state":"checks_running","state_label":"Checks running","page":"https://t/admin/my-apps/"}"#,
        )
        .unwrap();
        assert_eq!(ok, "sent tank-alarm 1.2.0: Checks running. Follow it on My Apps: https://t/admin/my-apps/");
        let no = answer(400, r#"{"detail":"The bundle has no SHA256SUMS."}"#).unwrap_err();
        assert_eq!((no.0, no.1.as_str()), (1, "Tower refused the bundle: The bundle has no SHA256SUMS."));
        assert_eq!(answer(401, r#"{"detail":"Unauthorized"}"#).unwrap_err().0, 2);
        assert_eq!(answer(502, "<html>").unwrap_err().1, "Tower answered HTTP 502");
        let dev = answer(
            201,
            r#"{"app":"tank-alarm","version":"1.2.0-dev.41","state":"checks_running","state_label":"Checks running","page":"https://t/admin/my-apps/"}"#,
        )
        .unwrap();
        assert!(dev.contains("A dev build: no review"), "{}", dev);
    }

    #[test]
    fn a_dev_version_is_digits_and_dots_then_dev_n() {
        for yes in ["1.2.0-dev.41", "2-dev.0", "10.0.1-dev.3"] {
            assert!(is_dev(yes), "{}", yes);
        }
        for no in ["1.2.0", "1.2.0~pre.41", "1.2.0-dev.", "1.2.0-dev.x", "v1.2.0-dev.1", "1..2-dev.1", "1.2.0-beta.1"] {
            assert!(!is_dev(no), "{}", no);
        }
    }

    #[test]
    fn no_curl_points_a_bundle_without_source_at_curl_not_the_page() {
        let b = Path::new("dist/kept-0.1.0.tar.gz");
        assert!(no_curl(b, false).contains("Send a version on My Apps"));
        let said = no_curl(b, true);
        assert!(!said.contains("My Apps"), "{}", said);
        assert!(said.contains("install curl"), "{}", said);
    }
}
