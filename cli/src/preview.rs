//! `tower-app preview`: the App's screens in Tower, as plain text.
//!
//! WHY TEXT. An author wants to read their own words where a person will meet
//! them, before the App is on a Tower: which values stand at the top, what
//! Start asks, how each [[say]] reads beside the others. The text needs no
//! browser and no Tower, and a CI log or a review can hold it.
//!
//! BOUNDARY: a sketch, not Tower's page. Tower's words are written again here
//! (apps/catalog/wasm_device.py and app_drawer.py own them), and nothing
//! compares the two: a word changed there is changed here by hand. No router
//! is asked, so a reading is "-", a setting is its default, and a value in a
//! sentence is its label in <>. What a reader's role hides, and what a router
//! that is offline or not approved shows, is not drawn. Both files have
//! passed the rules `check` holds them to before anything is printed.
use crate::screen::{app_tables, every_ms, list, names_in, quoted, scan, Table};

/// Tower's own number of uses at the top when no [show] says which.
const SHOWN: usize = 4;
/// Where a setting's or a value's second column stands.
const LABEL_WIDTH: usize = 26;

/// One table of app.toml.
struct Row(Vec<(String, String)>);

impl Row {
    fn raw(&self, key: &str) -> &str {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str()).unwrap_or("")
    }
    fn text(&self, key: &str) -> String {
        plain(&quoted(self.raw(key)).unwrap_or_default())
    }
}

/// One line, and no control character that would move a terminal's cursor.
fn plain(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// app_settings._duration_words: the largest unit it is whole in.
fn duration(ms: u64) -> String {
    for (unit, size) in [("h", 3_600_000), ("min", 60_000), ("s", 1000)] {
        if ms > 0 && ms % size == 0 {
            return format!("{} {}", ms / size, unit);
        }
    }
    format!("{} ms", ms)
}

/// app_writes._num: a whole number without a point.
fn number(raw: &str) -> String {
    raw.parse::<f64>().map(|n| n.to_string()).unwrap_or_else(|_| raw.to_string())
}

fn with_unit(text: String, unit: &str) -> String {
    format!("{} {}", text, unit).trim().to_string()
}

fn yes(raw: &str) -> &'static str {
    if raw == "true" {
        "On"
    } else {
        "Off"
    }
}

/// A choice's label, or the value itself where it has none.
fn choice_word(s: &Row, value: &str) -> String {
    let at = list(s.raw("choices"), usize::MAX).unwrap_or_default().iter().position(|c| c == value);
    let labels = list(s.raw("labels"), usize::MAX).unwrap_or_default();
    plain(at.and_then(|i| labels.get(i)).map_or(value, |l| l.as_str()))
}

/// app_settings.shown: the default as a person reads it.
fn default_of(s: &Row) -> String {
    match s.text("type").as_str() {
        "number" => with_unit(number(s.raw("default")), &s.text("unit")),
        "switch" => yes(s.raw("default")).to_string(),
        "duration" => duration(every_ms(&s.text("default"))),
        "choice" => choice_word(s, &quoted(s.raw("default")).unwrap_or_default()),
        _ => s.text("default"),
    }
}

/// app_settings.range_line, and a choice's other words.
fn range_of(s: &Row) -> String {
    let end = |key: &str, f: &dyn Fn(&str) -> String| if s.raw(key).is_empty() { "any".to_string() } else { f(key) };
    let bounded = !s.raw("min").is_empty() || !s.raw("max").is_empty();
    match s.text("type").as_str() {
        "number" if bounded => {
            let n = |key: &str| number(s.raw(key));
            with_unit(format!("{} to {}", end("min", &n), end("max", &n)), &s.text("unit"))
        }
        "duration" if bounded => {
            let n = |key: &str| duration(every_ms(&s.text(key)));
            format!("{} to {}", end("min", &n), end("max", &n))
        }
        "choice" => {
            let words = list(s.raw("labels"), usize::MAX).or_else(|| list(s.raw("choices"), usize::MAX)).unwrap_or_default();
            format!("one of: {}", plain(&words.join(" / ")))
        }
        _ => String::new(),
    }
}

struct Page {
    out: String,
}

impl Page {
    fn line(&mut self, text: &str) {
        self.out.push_str(text.trim_end());
        self.out.push('\n');
    }
    fn head(&mut self, text: &str) {
        self.line("");
        self.line(text);
    }
    /// A label, and what stands beside it, in two columns.
    fn row(&mut self, label: &str, value: &str) {
        let gap = LABEL_WIDTH.saturating_sub(label.chars().count()).max(2);
        self.line(&format!("    {}{}{}", label, " ".repeat(gap), value));
    }
}

/// The screens of an App whose app.toml the router's parser took (`api` 2 or
/// 3) and whose screen.toml, "" for none, `screen::check` took.
pub fn draw(name: &str, version: &str, app_toml: &str, screen_toml: &str) -> Result<String, String> {
    let tables: Vec<(String, Row)> = app_tables(app_toml).into_iter().map(|(n, k)| (n, Row(k))).collect();
    let all = |n: &'static str| tables.iter().filter(move |(t, _)| t == n).map(|(_, r)| r);
    let uses: Vec<&Row> = all("uses").collect();
    let settings: Vec<&Row> = all("config").collect();
    let label = |rows: &[&Row], id: &str, key: &str| rows.iter().find(|r| r.text(id) == key).map(|r| r.text("label"));
    let screen = scan(screen_toml)?;
    let one = |n: &str| screen.iter().find(|t| t.section.name == n);
    let many = |n: &'static str| screen.iter().filter(move |t| t.section.name == n);

    let mut p = Page { out: String::new() };
    p.line(&format!("{} {} in Tower, once a router runs it. A sketch in text: no router is", name, version));
    p.line("asked, so a reading is \"-\" and each setting has your default.");

    // --- the App's page on a router
    p.head("THE APP'S PAGE");
    p.line(&format!("  [Running]  {} on <router>", version));
    // Tower draws screen.toml only for an App that uses something
    // (app_drawer.tab): a sentence printed here for one that does not would be
    // read here and never met there.
    if uses.is_empty() && !screen.is_empty() {
        p.head("  Tower draws [start], [status] and [show] only for an App with a [[uses]],");
        p.line("  so none of this App's screen.toml is on its page.");
    }
    if let Some(status) = one("status").filter(|_| !uses.is_empty()) {
        p.head(&format!("  One of these, by the number you publish as \"{}\":", status.text("key")));
        let publish: Vec<&Row> = all("publish").collect();
        let filled = |text: &str| -> Result<String, String> {
            // One pass, so a value with braces in it is never read as a name.
            let (mut out, mut rest) = (String::new(), text);
            for key in names_in(text, "screen.toml")? {
                let word = settings
                    .iter()
                    .find(|s| s.text("key") == key)
                    .map(|s| default_of(s))
                    .or_else(|| label(&uses, "name", &key).map(|l| format!("<{}>", l)))
                    .or_else(|| label(&publish, "key", &key).map(|l| format!("<{}>", if l.is_empty() { key.clone() } else { l })))
                    .unwrap_or_else(|| format!("<{}>", key));
                let (before, after) = rest.split_once(&format!("{{{}}}", key)).unwrap_or((rest, ""));
                out.push_str(before);
                out.push_str(&word);
                rest = after;
            }
            Ok(out + rest)
        };
        for say in many("say") {
            let tone = match say.text("tone") {
                t @ ("warning" | "problem") => format!("[{}] ", t),
                _ => String::new(),
            };
            p.line(&format!("    {:>6}  {}{}", say.whole("value"), tone, filled(say.text("text"))?));
            if !say.text("hint").is_empty() {
                p.line(&format!("            {}", filled(say.text("hint"))?));
            }
            if say.flag("done") {
                p.line("            Finished: the start button is back.");
            }
        }
        p.line("     other  Running. Last status <age>.");
        p.line("            Also when the number, or a value in the sentence, is old.");
    }

    let shown: Vec<String> = match one("show") {
        Some(t) => t.list("uses").to_vec(),
        None => uses.iter().take(SHOWN).map(|u| u.text("name")).collect(),
    };
    if !shown.is_empty() {
        p.head("  At the top, each with its age:");
        for key in &shown {
            if let Some(u) = uses.iter().find(|u| u.text("name") == *key) {
                p.row(&u.text("label"), &with_unit("-".into(), &u.text("unit")));
            }
        }
    }

    // Start and Stop stand for the switch only where the App uses equipment.
    let start = one("start").filter(|_| !uses.is_empty());
    let by_equipment = one("profile_setting").map(|t| t.text("setting").to_string()).unwrap_or_default();
    let drawn: Vec<&&Row> =
        settings.iter().filter(|s| start.map_or(true, |t| t.text("setting") != s.text("key"))).collect();
    if !drawn.is_empty() || start.is_some() {
        p.head("  Settings");
    }
    // The fold's settings after the others, under its own line.
    let folded = one("settings").map(|t| t.list("advanced")).unwrap_or(&[]);
    let in_fold = |s: &Row| folded.contains(&s.text("key"));
    let (fold, open): (Vec<&Row>, Vec<&Row>) = drawn.iter().map(|s| **s).partition(|s| in_fold(s));
    for (i, s) in open.iter().chain(fold.iter()).enumerate() {
        if i == open.len() {
            p.line(&format!("    Advanced settings ({}), closed until a person opens it:", fold.len()));
        }
        let mut notes = vec![range_of(s)];
        if let Some(t) = many("limit").find(|t| t.text("setting") == s.text("key")) {
            let end = |key: &str| label(&uses, "name", t.text(key)).map_or("any".to_string(), |l| format!("<{}>", l));
            notes.push(format!("on the router {} to {}", end("min"), end("max")));
        }
        if s.text("scope") != "router" {
            notes.push("set for the fleet, not on one router".into());
        } else if s.text("key") == by_equipment {
            notes.push("from the router's equipment, once approved".into());
        }
        notes.retain(|n| !n.is_empty());
        let value = default_of(s);
        let value = if value.is_empty() { "(empty)".to_string() } else { value };
        let notes = if notes.is_empty() { String::new() } else { format!("   ({})", notes.join("; ")) };
        p.row(&s.text("label"), &format!("{}{}", value, notes));
    }
    let writes: Vec<String> = uses.iter().filter(|u| u.text("access") == "write").map(|u| u.text("label")).collect();
    let save = drawn.iter().any(|s| s.text("scope") == "router");
    match start {
        Some(t) => {
            let dots = if writes.is_empty() { "" } else { "..." };
            let without = if drawn.is_empty() { "" } else { "  [Save without starting]" };
            let saves = if drawn.is_empty() { "" } else { "  [Save]" };
            p.line(&format!("    [{}{}]{}", t.text("start"), dots, without));
            p.line(&format!("    and once it is started: [{}{}]{}", t.text("stop"), dots, saves));
        }
        None if save => p.line("    [Save]"),
        None => {}
    }

    // --- the questions
    if let Some(t) = start.filter(|_| !writes.is_empty()) {
        let ask = |t: &Table, key: &str| format!("{}?", t.text(key));
        let question = if t.has("question") { t.text("question").to_string() } else { ask(t, "start") };
        for (press, question, lists) in
            [("start", question, t.list("lists")), ("stop", ask(t, "stop"), &[] as &[String])]
        {
            p.head(&format!("AFTER [{}...]", t.text(press)));
            p.line(&format!("  {}", question));
            p.row("Router", "<router>");
            p.row("Writes to", &writes.join(", "));
            for key in lists {
                if let Some(s) = settings.iter().find(|s| s.text("key") == *key) {
                    p.row(&s.text("label"), &default_of(s));
                }
            }
            p.line(&format!("    [{}]  [Cancel]", t.text(press)));
        }
    }

    // --- Set up
    let equipment: Vec<&Row> = all("equipment").collect();
    if !uses.is_empty() {
        p.head("SET UP, before the App is approved");
        p.line("  The administrator picks a tag for each. Yours are filled in where the");
        p.line("  router's equipment has that profile and that tag.");
        for e in &equipment {
            let key = e.text("key");
            let mine: Vec<&&Row> = uses.iter().filter(|u| u.text("equipment") == key).collect();
            let profiles: Vec<&Table> = many("profile").filter(|t| t.text("equipment") == key).collect();
            let mut block = |title: String, profile: Option<&Table>| {
                p.head(&title);
                if let Some(choice) = profile.filter(|t| t.has("choice")) {
                    if let Some(s) = settings.iter().find(|s| s.text("key") == by_equipment) {
                        p.row(&s.text("label"), &choice_word(s, choice.text("choice")));
                    }
                }
                for u in &mine {
                    let name = u.text("name");
                    let tag = profile.and_then(|t| {
                        t.list("tags").iter().filter_map(|i| i.split_once('=')).find(|(n, _)| *n == name).map(|(_, r)| r.to_string())
                    });
                    let spare = profile.map_or(false, |t| t.list("not_needed").contains(&name));
                    let value = match tag {
                        Some(tag) => tag,
                        None if spare => "(not needed)".to_string(),
                        None => "(to pick)".to_string(),
                    };
                    let write = if u.text("access") == "write" { "   (writes)" } else { "" };
                    p.row(&u.text("label"), &format!("{}{}", value, write));
                }
            };
            if profiles.is_empty() {
                block(format!("  {}", e.text("label")), None);
            }
            for t in profiles {
                block(format!("  {}, profile {}", e.text("label"), t.text("stem")), Some(t));
            }
        }
    }
    Ok(p.out)
}
