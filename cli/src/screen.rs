//! screen.toml: what an App says about its own screens in Tower - which
//! switch starts it, the values at the top, what its state number means in
//! words, and which tags fit a profile. It sits beside app.toml, is
//! optional, goes to Tower in the bundle and never reaches a router.
//!
//! WHY HERE AND NOT IN THE ROUTER'S PARSER. app.toml is read by the
//! router's own C parser (manifest.rs), because a router reads that file.
//! No router reads this one: Tower does, in Python, and this is that
//! reader's twin. Both run every case of tests/apps/screen_cases.txt and
//! say the same sentences, so `tower-app check` refuses what Tower would.
//!
//! The reading rules - lines, comments, strings, lists - are app.toml's.
//!
//! BOUNDARY: `facts` reads app.toml's tables a second time, for the names
//! and choices this file is held to. It runs only on a manifest the router's
//! parser has taken, and judges nothing in it.
use std::collections::HashSet;

const SCREEN_MAX: usize = 16384;
const LINE_MAX: usize = 4095;
/// One quoted value's longest text, app.toml's own.
const QUOTED_MAX: usize = 1024;
const BUTTON_MAX: usize = 32;
const QUESTION_MAX: usize = 120;
const SAY_MAX: usize = 160;
const HINT_MAX: usize = 200;
const STEM_MAX: usize = 200;
const CHOICE_VALUE_MAX: usize = 255;
const REG_MAX: usize = 95;
const MAX_USES: usize = 32;
const MAX_CONFIG: usize = 32;
const VALUE_MAX: u32 = 999_999;
/// The slowest a value a sentence rests on may be sent: Tower shows a
/// sentence as current only while its number is.
const EVERY_MAX_MS: u64 = 300_000;
const TONES: [&str; 4] = ["info", "good", "warning", "problem"];

/// What `check` prints about a file it took.
#[derive(Debug, Default, PartialEq)]
pub struct Counts {
    pub start: bool,
    pub advanced: usize,
    pub limits: usize,
    pub shown: usize,
    pub says: usize,
    pub profiles: usize,
}

// --- app.toml's reading rules ------------------------------------------

/// Logical lines: a list may span several, '#' comments are gone, a
/// backslash escape is kept whole.
fn lines(text: &str) -> Vec<String> {
    let c: Vec<char> = text.chars().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < c.len() {
        let (mut line, mut depth, mut instr) = (String::new(), 0, false);
        while i < c.len() {
            let mut ch = c[i];
            i += 1;
            if instr {
                if ch == '"' {
                    instr = false;
                } else if ch == '\\' && i < c.len() {
                    line.push(ch);
                    ch = c[i];
                    i += 1;
                }
            } else if ch == '"' {
                instr = true;
            } else if ch == '[' {
                depth += 1;
            } else if ch == ']' {
                if depth > 0 {
                    depth -= 1;
                }
            } else if ch == '#' {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
                continue;
            } else if ch == '\n' && depth == 0 {
                break;
            }
            line.push(ch);
        }
        out.push(line);
    }
    out
}

fn trimmed(s: &str) -> &str {
    s.trim_matches(|c| c == ' ' || c == '\t' || c == '\r' || c == '\n')
}

/// A quoted string at `at`: its text and the index after it.
fn string_at(raw: &[char], at: usize) -> Option<(String, usize)> {
    if raw.get(at) != Some(&'"') {
        return None;
    }
    let (mut out, mut n, mut p) = (String::new(), 0, at + 1);
    while p < raw.len() && raw[p] != '"' {
        let mut c = raw[p];
        if c == '\\' {
            p += 1;
            c = match raw.get(p) {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('"') => '"',
                Some('\\') => '\\',
                _ => return None,
            };
        }
        if n + 1 > QUOTED_MAX {
            return None;
        }
        out.push(c);
        n += 1;
        p += 1;
    }
    if p >= raw.len() {
        return None;
    }
    Some((out, p + 1))
}

pub fn quoted(raw: &str) -> Option<String> {
    let c: Vec<char> = raw.chars().collect();
    let (v, end) = string_at(&c, 0)?;
    if c[end..].iter().any(|c| *c != ' ' && *c != '\t') {
        return None;
    }
    Some(v)
}

/// lo to hi bytes, no control character.
fn text_ok(s: &str, lo: usize, hi: usize) -> bool {
    (lo..=hi).contains(&s.len()) && !s.chars().any(|c| (c as u32) < 0x20 || c as u32 == 0x7f)
}

/// ["a", "b"]: 1 to `most` quoted strings of 1 to 200 bytes.
pub fn list(raw: &str, most: usize) -> Option<Vec<String>> {
    let c: Vec<char> = raw.chars().collect();
    if c.first() != Some(&'[') {
        return None;
    }
    let skip = |mut p: usize| {
        while p < c.len() && " \t\n\r".contains(c[p]) {
            p += 1;
        }
        p
    };
    let (mut out, mut p) = (Vec::new(), 1);
    loop {
        p = skip(p);
        if c.get(p) == Some(&']') && !out.is_empty() {
            return if skip(p + 1) == c.len() { Some(out) } else { None };
        }
        if out.len() >= most {
            return None;
        }
        let (v, end) = string_at(&c, p)?;
        if !text_ok(&v, 1, 200) {
            return None;
        }
        out.push(v);
        p = skip(end);
        match c.get(p) {
            Some(',') => p += 1,
            Some(']') => {}
            _ => return None,
        }
    }
}

fn whole(raw: &str) -> Option<u32> {
    if raw.is_empty() || raw.len() > 9 || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    raw.parse().ok().filter(|v| *v <= VALUE_MAX)
}

/// A tag's register, by the router's word rule: printable ASCII but for
/// what would end it elsewhere, dots allowed.
fn register_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= REG_MAX && s.chars().all(|c| (c as u32) > 32 && (c as u32) < 0x7f && !"\"':=,*>[]{}#\\".contains(c))
}

// --- app.toml's names --------------------------------------------------

struct Setting {
    key: String,
    kind: String,
    router: bool,
    on: bool,
    unit: String,
    choices: Vec<String>,
}

struct Use {
    name: String,
    equipment: String,
    unit: String,
    write: bool,
}

/// What app.toml declares, as far as screen.toml names it.
#[derive(Default)]
pub struct Facts {
    settings: Vec<Setting>,
    uses: Vec<Use>,
    /// (key, every in ms; 0 when it is sent on change alone)
    publish: Vec<(String, u64)>,
    equipment: Vec<String>,
}

pub fn every_ms(v: &str) -> u64 {
    let digits = v.chars().take_while(|c| c.is_ascii_digit()).count();
    let n: u64 = v[..digits].parse().unwrap_or(0);
    n * match &v[digits..] {
        "ms" => 1,
        "s" => 1000,
        "m" => 60_000,
        "h" => 3_600_000,
        _ => 0,
    }
}

/// app.toml's tables in order: each one's name and its raw key = value lines.
/// The keys above the first table are not in it.
pub fn app_tables(toml: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut tables: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for raw in lines(toml) {
        let line = trimmed(&raw);
        if line.starts_with('[') {
            let name = line.trim_matches(|c| matches!(c, '[' | ']' | ' ' | '\t' | '\r' | '\n'));
            tables.push((name.to_string(), Vec::new()));
        } else if let (Some((k, v)), Some(t)) = (line.split_once('='), tables.last_mut()) {
            t.1.push((trimmed(k).to_string(), trimmed(v).to_string()));
        }
    }
    tables
}

/// `toml` is an app.toml the router's parser took.
pub fn facts(toml: &str) -> Facts {
    let tables = app_tables(toml);
    let mut f = Facts::default();
    for (name, keys) in &tables {
        let raw = |k: &str| keys.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str()).unwrap_or("");
        let text = |k: &str| quoted(raw(k)).unwrap_or_default();
        match name.as_str() {
            "equipment" => f.equipment.push(text("key")),
            "uses" => f.uses.push(Use {
                name: text("name"),
                equipment: text("equipment"),
                unit: text("unit"),
                write: text("access") == "write",
            }),
            "config" => f.settings.push(Setting {
                key: text("key"),
                kind: text("type"),
                router: text("scope") == "router",
                on: raw("default") == "true",
                unit: text("unit"),
                choices: list(raw("choices"), 16).unwrap_or_default(),
            }),
            "publish" => f.publish.push((text("key"), every_ms(&text("every")))),
            _ => {}
        }
    }
    f
}

// --- the file ----------------------------------------------------------

#[derive(Clone, Copy)]
enum Kind {
    Text(usize, usize),
    List(usize),
    Whole,
    Tone,
    Flag,
}

#[derive(Debug, Clone)]
enum Val {
    Text(String),
    List(Vec<String>),
    Whole(u32),
    Flag(bool),
}

type Key = (&'static str, bool, Kind);

/// A section: its name, how many it may have (0: one [table]), its keys in
/// the order a missing one is named in.
pub struct Section {
    pub name: &'static str,
    most: usize,
    keys: &'static [Key],
}

static SECTIONS: [Section; 8] = [
    Section {
        name: "start",
        most: 0,
        keys: &[
            ("setting", true, Kind::Text(1, 63)),
            ("start", true, Kind::Text(1, BUTTON_MAX)),
            ("stop", true, Kind::Text(1, BUTTON_MAX)),
            ("question", false, Kind::Text(1, QUESTION_MAX)),
            ("lists", false, Kind::List(8)),
        ],
    },
    Section { name: "settings", most: 0, keys: &[("advanced", true, Kind::List(MAX_CONFIG))] },
    Section {
        name: "limit",
        most: MAX_CONFIG,
        keys: &[
            ("setting", true, Kind::Text(1, 63)),
            ("min", false, Kind::Text(1, 63)),
            ("max", false, Kind::Text(1, 63)),
        ],
    },
    Section { name: "show", most: 0, keys: &[("uses", true, Kind::List(4))] },
    Section { name: "status", most: 0, keys: &[("key", true, Kind::Text(1, 63))] },
    Section {
        name: "say",
        most: 32,
        keys: &[
            ("value", true, Kind::Whole),
            ("text", true, Kind::Text(1, SAY_MAX)),
            ("tone", false, Kind::Tone),
            ("hint", false, Kind::Text(0, HINT_MAX)),
            ("done", false, Kind::Flag),
        ],
    },
    Section {
        name: "profile_setting",
        most: 0,
        keys: &[("setting", true, Kind::Text(1, 63)), ("equipment", true, Kind::Text(1, 63))],
    },
    Section {
        name: "profile",
        most: 64,
        keys: &[
            ("stem", true, Kind::Text(1, STEM_MAX)),
            ("equipment", true, Kind::Text(1, 63)),
            ("choice", false, Kind::Text(1, CHOICE_VALUE_MAX)),
            ("tags", false, Kind::List(MAX_USES)),
            ("not_needed", false, Kind::List(MAX_USES)),
        ],
    },
];

impl Section {
    fn head(&self) -> String {
        if self.most > 0 {
            format!("[[{}]]", self.name)
        } else {
            format!("[{}]", self.name)
        }
    }
}

pub struct Table {
    pub section: &'static Section,
    got: Vec<(&'static str, Val)>,
}

impl Table {
    pub fn has(&self, key: &str) -> bool {
        self.got.iter().any(|(k, _)| *k == key)
    }
    pub fn text(&self, key: &str) -> &str {
        match self.got.iter().find(|(k, _)| *k == key) {
            Some((_, Val::Text(s))) => s,
            _ => "",
        }
    }
    pub fn list(&self, key: &str) -> &[String] {
        match self.got.iter().find(|(k, _)| *k == key) {
            Some((_, Val::List(v))) => v,
            _ => &[],
        }
    }
    pub fn whole(&self, key: &str) -> u32 {
        match self.got.iter().find(|(k, _)| *k == key) {
            Some((_, Val::Whole(v))) => *v,
            _ => 0,
        }
    }
    pub fn flag(&self, key: &str) -> bool {
        self.got.iter().any(|(k, v)| *k == key && matches!(v, Val::Flag(true)))
    }
    fn close(&self) -> Result<(), String> {
        for (key, needed, _) in self.section.keys {
            if *needed && !self.has(key) {
                return Err(format!("screen.toml's {} has no {}", self.section.head(), key));
            }
        }
        Ok(())
    }
}

fn head_of(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn value(section: &Section, key: &str, kind: Kind, raw: &str) -> Result<Val, String> {
    let at = format!("screen.toml's {} {}", section.head(), key);
    match kind {
        Kind::Text(lo, hi) => quoted(raw)
            .filter(|v| text_ok(v, lo, hi))
            .map(Val::Text)
            .ok_or(format!("{} must be a quoted string of {} to {} bytes", at, lo, hi)),
        Kind::List(most) => list(raw, most).map(Val::List).ok_or(format!("{} must be a list of 1 to {} quoted strings", at, most)),
        Kind::Whole => whole(raw).map(Val::Whole).ok_or(format!("{} must be a whole number from 0 to {}", at, VALUE_MAX)),
        Kind::Tone => quoted(raw)
            .filter(|v| TONES.contains(&v.as_str()))
            .map(Val::Text)
            .ok_or(format!("{} must be one of {}", at, TONES.join(", "))),
        Kind::Flag => match raw {
            "true" => Ok(Val::Flag(true)),
            "false" => Ok(Val::Flag(false)),
            _ => Err(format!("{} must be true or false", at)),
        },
    }
}

pub fn scan(text: &str) -> Result<Vec<Table>, String> {
    let mut tables: Vec<Table> = Vec::new();
    for raw_line in lines(text) {
        if raw_line.len() > LINE_MAX {
            return Err(format!("screen.toml has a line longer than {} bytes", LINE_MAX));
        }
        let line = trimmed(&raw_line);
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            if let Some(t) = tables.last() {
                t.close()?;
            }
            let section = SECTIONS
                .iter()
                .find(|s| s.head() == line)
                .ok_or_else(|| format!("screen.toml has an unknown section {}", head_of(line, 40)))?;
            let have = tables.iter().filter(|t| t.section.name == section.name).count();
            if section.most == 0 && have > 0 {
                return Err(format!("screen.toml gives [{}] twice", section.name));
            }
            if section.most > 0 && have >= section.most {
                return Err(format!("screen.toml lists more than {} [[{}]]", section.most, section.name));
            }
            tables.push(Table { section, got: Vec::new() });
            continue;
        }
        let (key, raw) =
            line.split_once('=').ok_or_else(|| format!("screen.toml has a line that is not key = value: {}", head_of(line, 40)))?;
        let (key, raw) = (trimmed(key), trimmed(raw));
        let table =
            tables.last_mut().ok_or_else(|| format!("screen.toml has {} before its first section", head_of(key, 40)))?;
        let head = table.section.head();
        let (name, _, kind) = table
            .section
            .keys
            .iter()
            .find(|(k, _, _)| *k == key)
            .ok_or_else(|| format!("screen.toml's {} has an unknown key {}", head, head_of(key, 40)))?;
        if table.has(key) {
            return Err(format!("screen.toml's {} gives {} twice", head, key));
        }
        let v = value(table.section, key, *kind, raw)?;
        table.got.push((name, v));
    }
    if let Some(t) = tables.last() {
        t.close()?;
    }
    Ok(tables)
}

// --- held to app.toml --------------------------------------------------

/// The {names} a sentence holds, in order.
pub fn names_in(text: &str, at: &str) -> Result<Vec<String>, String> {
    let (mut out, mut rest) = (Vec::new(), text);
    while rest.contains(['{', '}']) {
        let name = match (rest.find('{'), rest.find('}')) {
            (Some(a), Some(b)) if a < b && !rest[a + 1..b].contains('{') => &rest[a + 1..b],
            _ => return Err(format!("{} has a {{ or }} that is not around one name", at)),
        };
        out.push(name.to_string());
        rest = &rest[rest.find('}').unwrap() + 1..];
    }
    Ok(out)
}

fn twice(items: &[String], at: &str) -> Result<(), String> {
    let mut seen = HashSet::new();
    match items.iter().find(|i| !seen.insert(i.as_str())) {
        Some(i) => Err(format!("{} names {} twice", at, i)),
        None => Ok(()),
    }
}

impl Facts {
    fn setting(&self, key: &str) -> Option<&Setting> {
        self.settings.iter().find(|s| s.key == key)
    }
    fn used(&self, name: &str) -> Option<&Use> {
        self.uses.iter().find(|u| u.name == name)
    }
    fn every(&self, key: &str) -> Option<u64> {
        self.publish.iter().find(|p| p.0 == key).map(|p| p.1)
    }

    fn sent(&self, at: &str, key: &str) -> Result<(), String> {
        match self.every(key) {
            Some(ms) if ms > 0 && ms <= EVERY_MAX_MS => Ok(()),
            _ => Err(format!("{} rests on [[publish]] {}, which must have an every of 5m or less", at, key)),
        }
    }

    fn start(&self, t: &Table) -> Result<(), String> {
        let at = "screen.toml's [start]";
        let name = t.text("setting");
        let s = self.setting(name).ok_or_else(|| format!("{} setting names {}, which no [[config]] declares", at, name))?;
        if s.kind != "switch" || !s.router {
            return Err(format!("{} setting {} must be a [[config]] of type switch and scope \"router\"", at, name));
        }
        if s.on {
            return Err(format!("{} setting {} must have default false: an App starts when a person starts it", at, name));
        }
        for key in ["start", "stop", "question"] {
            if t.text(key).contains(['{', '}']) {
                return Err(format!("{} {} has a {{ or }}: only [[say]] takes names", at, key));
            }
        }
        twice(t.list("lists"), &format!("{} lists", at))?;
        for key in t.list("lists") {
            if self.setting(key).is_none() {
                return Err(format!("{} lists names {}, which no [[config]] declares", at, key));
            }
            if key == name {
                return Err(format!("{} lists names {}, the switch itself", at, key));
            }
        }
        Ok(())
    }

    fn advanced(&self, t: &Table, start: Option<&Table>) -> Result<(), String> {
        let at = "screen.toml's [settings] advanced";
        twice(t.list("advanced"), at)?;
        for key in t.list("advanced") {
            if self.setting(key).is_none() {
                return Err(format!("{} names {}, which no [[config]] declares", at, key));
            }
            if start.is_some_and(|s| s.text("setting") == key) {
                return Err(format!("{} names {}, the start switch", at, key));
            }
        }
        Ok(())
    }

    /// One [[limit]]: its uses are on one equipment and in the setting's own
    /// unit, or Tower would refuse the wrong values.
    fn limit(&self, t: &Table) -> Result<(), String> {
        let name = t.text("setting");
        let at = format!("screen.toml's [[limit]] {}", name);
        let s = self.setting(name).ok_or_else(|| format!("{} names a setting no [[config]] declares", at))?;
        if s.kind != "number" || !s.router {
            return Err(format!("{} must be on a [[config]] of type number and scope \"router\"", at));
        }
        let mut ends: Vec<&Use> = Vec::new();
        for end in ["min", "max"].into_iter().filter(|e| t.has(e)) {
            let key = t.text(end);
            let u = self.used(key).ok_or_else(|| format!("{} {} names {}, which no [[uses]] declares", at, end, key))?;
            if !u.unit.is_empty() && !s.unit.is_empty() && u.unit != s.unit {
                return Err(format!("{} {} names {}, which is in {} and the setting in {}", at, end, key, u.unit, s.unit));
            }
            ends.push(u);
        }
        match ends[..] {
            [] => Err(format!("{} says nothing: give it a min or a max", at)),
            [low, high] if low.name == high.name => Err(format!("{} has {} as both min and max", at, low.name)),
            [low, high] if low.equipment != high.equipment => Err(format!("{} has its min and max on two equipment", at)),
            _ => Ok(()),
        }
    }

    fn say(&self, t: &Table, started: bool) -> Result<(), String> {
        if t.flag("done") && !started {
            return Err(format!("screen.toml's [[say]] {} is done, and there is no [start] to be done with", t.whole("value")));
        }
        for part in ["text", "hint"] {
            let at = format!("screen.toml's [[say]] {} {}", t.whole("value"), part);
            for name in names_in(t.text(part), &at)? {
                let published = self.every(&name).is_some();
                let found = [self.setting(&name).is_some(), self.used(&name).is_some(), published].iter().filter(|x| **x).count();
                if found == 0 {
                    return Err(format!("{} names {{{}}}, which is no setting, use or [[publish]] key", at, name));
                }
                if found > 1 {
                    return Err(format!("{} names {{{}}}, which is more than one of a setting, a use and a [[publish]] key", at, name));
                }
                if published {
                    self.sent(&at, &name)?;
                }
            }
        }
        Ok(())
    }

    fn profile_setting(&self, t: &Table) -> Result<(), String> {
        let at = "screen.toml's [profile_setting]";
        let name = t.text("setting");
        let s = self.setting(name).ok_or_else(|| format!("{} setting names {}, which no [[config]] declares", at, name))?;
        if (s.kind != "choice" && s.kind != "text") || !s.router {
            return Err(format!("{} setting {} must be a [[config]] of type choice or text and scope \"router\"", at, name));
        }
        self.on_equipment(at, t.text("equipment"))
    }

    fn on_equipment(&self, at: &str, key: &str) -> Result<(), String> {
        if self.equipment.iter().any(|e| e == key) {
            return Ok(());
        }
        Err(format!("{} is on equipment {}, which no [[equipment]] declares", at, key))
    }

    fn use_on(&self, at: &str, name: &str, equipment: &str) -> Result<&Use, String> {
        let u = self.used(name).ok_or_else(|| format!("{} names {}, which no [[uses]] declares", at, name))?;
        if u.equipment != equipment {
            return Err(format!("{} names {}, which is not on equipment {}", at, name, equipment));
        }
        Ok(u)
    }

    fn profile(&self, t: &Table, setting: Option<&Table>) -> Result<(), String> {
        let at = format!("screen.toml's [[profile]] {}", t.text("stem"));
        let key = t.text("equipment");
        self.on_equipment(&at, key)?;
        if !t.has("choice") && !t.has("tags") && !t.has("not_needed") {
            return Err(format!("{} says nothing: give it a choice, tags or not_needed", at));
        }
        if t.has("choice") {
            let choice = t.text("choice");
            let s = setting
                .filter(|p| p.text("equipment") == key)
                .and_then(|p| self.setting(p.text("setting")))
                .ok_or_else(|| format!("{} has a choice, and no [profile_setting] is on equipment {}", at, key))?;
            if s.kind == "choice" && !s.choices.iter().any(|c| c == choice) {
                return Err(format!("{} choice {} is not one of setting {}'s choices", at, choice, s.key));
            }
        }
        let mut tagged: HashSet<&str> = HashSet::new();
        for item in t.list("tags") {
            let (name, _) = item
                .split_once('=')
                .filter(|(_, r)| register_ok(r))
                .ok_or_else(|| format!("{} tags must each be \"<use>=<tag>\", and one is {}", at, item))?;
            self.use_on(&format!("{} tags", at), name, key)?;
            if !tagged.insert(name) {
                return Err(format!("{} tags names {} twice", at, name));
            }
        }
        let spare_at = format!("{} not_needed", at);
        twice(t.list("not_needed"), &spare_at)?;
        for name in t.list("not_needed") {
            if self.use_on(&spare_at, name, key)?.write {
                return Err(format!("{} names {}, a write: only a read may be left empty", spare_at, name));
            }
            if tagged.contains(name.as_str()) {
                return Err(format!("{} gives {} a tag and says it is not needed", at, name));
            }
        }
        Ok(())
    }
}

/// screen.toml's text held to `app_toml`, which the router's parser has
/// taken and which says `api`: what it declares, or Tower's sentence
/// refusing it. The order is Tower's: [start], [settings], each [[limit]],
/// [show], [status], each [[say]], [profile_setting], then each [[profile]].
pub fn check(text: &str, app_toml: &str, api: i32) -> Result<Counts, String> {
    if text.len() > SCREEN_MAX {
        return Err(format!("screen.toml is more than {} bytes", SCREEN_MAX));
    }
    if text.contains('\0') {
        return Err("screen.toml is not text".into());
    }
    let tables = scan(text)?;
    if api < 2 {
        return Err("screen.toml needs app.toml to say api 2 or 3".into());
    }
    let f = facts(app_toml);
    let one = |name: &str| tables.iter().find(|t| t.section.name == name);
    let many = |name: &'static str| tables.iter().filter(move |t| t.section.name == name);
    if let Some(t) = one("start") {
        f.start(t)?;
    }
    if let Some(t) = one("settings") {
        f.advanced(t, one("start"))?;
    }
    let mut limited = HashSet::new();
    for t in many("limit") {
        f.limit(t)?;
        if !limited.insert(t.text("setting")) {
            return Err(format!("screen.toml lists [[limit]] {} twice", t.text("setting")));
        }
    }
    let shown = one("show").map(|t| t.list("uses")).unwrap_or(&[]);
    twice(shown, "screen.toml's [show] uses")?;
    for name in shown {
        if f.used(name).is_none() {
            return Err(format!("screen.toml's [show] uses names {}, which no [[uses]] declares", name));
        }
    }
    let says = many("say").count();
    if let Some(t) = one("status") {
        let key = t.text("key");
        if f.every(key).is_none() {
            return Err(format!("screen.toml's [status] key names {}, which no [[publish]] declares", key));
        }
        f.sent("screen.toml's [status]", key)?;
        if says == 0 {
            return Err("screen.toml has a [status] and no [[say]]".into());
        }
    } else if says > 0 {
        return Err("screen.toml has a [[say]] and no [status]".into());
    }
    let mut values = HashSet::new();
    for t in many("say") {
        f.say(t, one("start").is_some())?;
        if !values.insert(t.whole("value")) {
            return Err(format!("screen.toml lists [[say]] {} twice", t.whole("value")));
        }
    }
    let setting = one("profile_setting");
    if let Some(t) = setting {
        f.profile_setting(t)?;
    }
    let mut seen = HashSet::new();
    for t in many("profile") {
        f.profile(t, setting)?;
        if !seen.insert((t.text("stem"), t.text("equipment"))) {
            return Err(format!("screen.toml lists [[profile]] {} on equipment {} twice", t.text("stem"), t.text("equipment")));
        }
    }
    Ok(Counts {
        start: one("start").is_some(),
        advanced: one("settings").map_or(0, |t| t.list("advanced").len()),
        limits: limited.len(),
        shown: shown.len(),
        says,
        profiles: many("profile").count(),
    })
}

#[cfg(test)]
mod tests {
    use super::facts;

    /// A table header may span lines, and Tower's reader takes one that
    /// does (app_manifest.py's header): the same app.toml must hold the
    /// same uses here, or `check` refuses a screen.toml Tower takes.
    #[test]
    fn a_header_over_lines_is_the_same_table() {
        for head in ["[[uses]]", "[[\nuses\n]]", "[[\r\n uses \r\n]]"] {
            let f = facts(&format!("{}\nname = \"level\"\n", head));
            assert_eq!(f.uses.len(), 1, "{:?}", head);
            assert_eq!(f.uses[0].name, "level");
        }
    }
}
