//! The version spellings Tower takes, asked by `tower-app check`, `pack`
//! and `submit` before anything is built or sent.
//!
//! WHY (the dev build test on a lab router, 2026-12-25): app.toml takes any
//! version of 1 to 32 characters, and Tower's catalog takes far fewer - so
//! 0.1.0-dev.x, v0.1.0-dev.1 and 0.1.0-beta.1 checked, packed and were sent,
//! and Tower refused each when it arrived.
//!
//! The rule is Tower's packager's: digits and dots, with at most one
//! ~alpha, ~beta, ~pre or ~rc suffix (an optional dot, then digits), or a
//! partner's dev build, digits and dots then -dev.N. Both readers run every
//! case of tests/apps/version_cases.txt, so the two cannot drift.
//!
//! BOUNDARY: the spelling alone. Whether a dev number was sent before is
//! Tower's to say when the version arrives.

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// Digits and dots: 1, 1.2, 10.0.31.
fn dotted(s: &str) -> bool {
    s.split('.').all(digits)
}

/// A dev build: digits and dots, then -dev.N.
pub fn is_dev(version: &str) -> bool {
    match version.split_once("-dev.") {
        Some((base, n)) => dotted(base) && digits(n),
        None => false,
    }
}

/// Whether Tower can package `version`.
pub fn ok(version: &str) -> bool {
    if is_dev(version) {
        return true;
    }
    let (base, suffix) = match version.split_once('~') {
        Some((b, s)) => (b, Some(s)),
        None => (version, None),
    };
    if !dotted(base) {
        return false;
    }
    let Some(suffix) = suffix else { return true };
    for word in ["alpha", "beta", "pre", "rc"] {
        if let Some(rest) = suffix.strip_prefix(word) {
            let rest = rest.strip_prefix('.').unwrap_or(rest);
            return rest.bytes().all(|b| b.is_ascii_digit());
        }
    }
    false
}

/// The sentence refusing `version`, or None when Tower takes it.
pub fn problem(version: &str) -> Option<String> {
    if ok(version) {
        return None;
    }
    Some(format!(
        "app.toml: version {} is not one Tower can package: a version is digits and dots, such as 1.2.0, \
         with at most a ~alpha, ~beta, ~pre or ~rc suffix, such as 1.2.0~beta.1, or -dev.N for a dev build, \
         such as 1.2.0-dev.3",
        version
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dev_build_and_a_release() {
        assert!(ok("1.2.0-dev.41"));
        assert!(ok("1.2.0~beta.1"));
        assert!(ok("1.2.0"));
        assert!(!ok("1.2.0-beta.1"));
        assert!(problem("v1.2.0").unwrap().contains("v1.2.0"));
    }
}
