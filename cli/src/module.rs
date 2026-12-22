//! What the router's App host refuses in an app.wasm, checked on the
//! author's machine first.
//!
//! A COPY, AND WHICH ONE. The host's checks are mod_apps.c's precheck and
//! load_app, and they need WAMR, so they cannot be linked here the way the
//! manifest parser is. This file carries each of them, with the host's
//! sentence:
//!
//!   - every import a function of module "tower", one of the eleven
//!     tower.h names, with the signature the host links it with (load_app,
//!     the NativeSymbol table `natives`) - no memory, table or global
//!     import;
//!   - a module that imports read_now or write_req exports app_on_reply
//!     as (i32, i32, f64) -> () (load_app);
//!   - every call_indirect's table index one zero byte: the engine is
//!     built without reference types (agent-c/build.sh REF_TYPES=0) and
//!     refuses the five-byte index a link without --compress-relocations
//!     leaves ("zero byte expected"), at load, where nothing else said so;
//!   - no start section, and no export named __post_instantiate or
//!     __wasm_call_ctors, which WAMR would run inside instantiation
//!     (precheck);
//!   - the first memory's initial pages at most app.toml's memory_pages
//!     (precheck);
//!   - app_init and app_tick exported as () -> (), app_on_tag, when
//!     exported, as (i32, i32, f64, i32) -> (), and app_on_config, when
//!     exported, as () -> () (load_app, export_of; edge-runtime 1.2.0
//!     calls it, an older one never looks it up), and app_on_net, when
//!     exported, as (i32, i32, i32) -> () (api 3; a host before
//!     1.2.0 never looks it up);
//!   - the module not empty and at most APP_WASM_MAX, 4 MiB (read_wasm).
//!
//! BOUNDARY. A module this passes can still be refused by the host for what
//! only WAMR knows (a feature its build leaves out, a memory that grows past
//! the cap at instantiation) or trap at run time. When mod_apps.c gains a
//! check, this list is the place to add it; nothing fails when it does not.
//! Well-formedness is wasmparser's validator, not this parser: the walk
//! below runs only on a module that validated.

/// The host API: name, params, results, in wasm value types. mod_apps.c's
/// natives[] signatures: i = i32, I = i64, F = f64.
const HOST_API: &[(&str, &[u8], &[u8])] = &[
    ("tag_get", &[I32, I32, I32], &[I32]),
    ("tag_subscribe", &[I32, I32, I32, I32], &[I32]),
    ("tag_publish", &[I32, I32, F64, I32], &[I32]),
    ("log", &[I32, I32, I32], &[]),
    ("now_ms", &[], &[I64]),
    ("config_get", &[I32, I32, I32, I32], &[I32]),
    ("write", &[I32, I32, I32, I32, F64], &[I32]),
    // THE ASKS (agent-c/src/runtime/apps.h): edge-runtime 1.1 on.
    ("read_now", &[I32, I32], &[I32]),
    ("write_req", &[I32, I32, F64], &[I32]),
    ("store_get", &[I32, I32, I32], &[I32]),
    ("store_set", &[I32, I32, F64], &[I32]),
    // THE NETWORK (apps.h; api 3): edge-runtime 1.2.0 on.
    ("net_connect", &[I32, I32, I32, I32, I32], &[I32]),
    ("net_send", &[I32, I32, I32], &[I32]),
    ("net_recv", &[I32, I32, I32], &[I32]),
    ("net_close", &[I32], &[I32]),
    // PUBLISH (apps.h; api 3): edge-runtime 1.2.0 on.
    ("publish", &[I32, I32, F64], &[I32]),
];

/// The imports only edge-runtime ASKS_RUNTIME and newer links: a module
/// that has one runs nowhere older, and Tower installs it only where it
/// runs (apps/catalog/wasm_engine.py uses_asks, the same list).
pub const ASKS: &[&str] = &["read_now", "write_req", "store_get", "store_set"];
pub const ASKS_RUNTIME: &str = "1.1";

/// The imports only edge-runtime NET_RUNTIME and newer links (the network
/// plan's step 2): Tower installs a module that has one only there
/// (apps/catalog/wasm_engine.py uses_network, the same list, and
/// requirements.APP_NETWORK_RUNTIME, which names the pre-release build that
/// first took a "tls" entry; 1.2.0 is the first RELEASED runtime with it, so
/// that is the version partners are told - !904 re-cut those pre-release
/// builds as 1.2.0, and docs/apps/test_runtime_names.py keeps their names
/// out of the SDK).
pub const NET: &[&str] = &["net_connect", "net_send", "net_recv", "net_close"];
pub const NET_RUNTIME: &str = "1.2.0";

/// The import only edge-runtime PUB_RUNTIME and newer links (board O,
/// 2026-12-21): Tower installs a module that has it only there
/// (apps/catalog/wasm_engine.py uses_publish, the same list, and
/// requirements.APP_PUBLISH_RUNTIME, the same version).
pub const PUB: &[&str] = &["publish"];
pub const PUB_RUNTIME: &str = "1.2.0";

/// Whether a module imports publish.
pub fn uses_pub(wasm: &[u8]) -> bool {
    imports_any(wasm, PUB)
}

/// Why check and build refuse a module that imports publish when app.toml
/// lists no [[publish]]: Tower refuses it too (apps/catalog/wasm_publish.py
/// one_app), since its install gate reads the tables, not the import.
pub const PUB_UNLISTED: &str = "app.wasm imports publish and app.toml lists no [[publish]]: every call would be refused - list the values it sends, or drop the call";

/// What check and build say of a module that imports publish.
pub fn pub_note() -> String {
    format!(
        "note: this module imports publish: it runs on edge-runtime {} or newer, and Tower installs it only on routers that have it",
        PUB_RUNTIME
    )
}

/// Whether a module imports any of ASKS.
pub fn uses_asks(wasm: &[u8]) -> bool {
    imports_any(wasm, ASKS)
}

/// Whether a module imports any of NET.
pub fn uses_net(wasm: &[u8]) -> bool {
    imports_any(wasm, NET)
}

/// What check and build say of a module that imports NET.
pub fn net_note() -> String {
    format!(
        "note: this module imports the network calls (net_connect, net_send, net_recv, net_close): it runs on edge-runtime {} or newer, and Tower installs it only on routers that have it",
        NET_RUNTIME
    )
}

fn imports_any(wasm: &[u8], names: &[&str]) -> bool {
    let imports = || -> Result<bool, String> {
        let mut r = Reader { b: wasm, p: 8 };
        while r.p < wasm.len() {
            let id = r.byte()?;
            let len = r.leb()? as usize;
            let body = r.bytes(len)?;
            if id != 2 {
                continue;
            }
            let mut s = Reader { b: body, p: 0 };
            for _ in 0..s.leb()? {
                let module = s.name()?;
                let name = s.name()?;
                if s.byte()? != 0 {
                    return Ok(false); // a non-function import: refused anyway
                }
                s.leb()?;
                if module == "tower" && names.contains(&name.as_str()) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    };
    imports().unwrap_or(false)
}

/// What check and build say of such a module.
pub fn asks_note() -> String {
    format!(
        "note: this module imports read_now, write_req, store_get or store_set: it runs on edge-runtime {} or newer, and Tower installs it only on routers that have it",
        ASKS_RUNTIME
    )
}

const I32: u8 = 0x7f;
const I64: u8 = 0x7e;
const F64: u8 = 0x7c;

/// What a module that passed looks like, for the command's one line.
#[derive(Debug)]
pub struct Shape {
    pub start_pages: u64,
    pub imports: Vec<String>,
    pub on_tag: bool,
    pub on_reply: bool,
}

#[derive(Clone)]
struct FuncType {
    params: Vec<u8>,
    results: Vec<u8>,
}

struct Reader<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Result<u8, String> {
        let c = *self.b.get(self.p).ok_or("app.wasm ends inside a section")?;
        self.p += 1;
        Ok(c)
    }
    fn leb(&mut self) -> Result<u64, String> {
        let (mut v, mut shift) = (0u64, 0u32);
        loop {
            let c = self.byte()?;
            if shift < 64 {
                v |= ((c & 0x7f) as u64) << shift;
            }
            if c & 0x80 == 0 {
                return Ok(v);
            }
            shift += 7;
        }
    }
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.p + n > self.b.len() {
            return Err("app.wasm ends inside a section".into());
        }
        let s = &self.b[self.p..self.p + n];
        self.p += n;
        Ok(s)
    }
    fn name(&mut self) -> Result<String, String> {
        let n = self.leb()? as usize;
        Ok(String::from_utf8_lossy(self.bytes(n)?).into_owned())
    }
    fn vec_valtypes(&mut self) -> Result<Vec<u8>, String> {
        let n = self.leb()? as usize;
        let mut v = Vec::with_capacity(n);
        for _ in 0..n {
            v.push(self.byte()?);
        }
        Ok(v)
    }
}

fn sig(params: &[u8], results: &[u8]) -> String {
    let t = |v: &u8| match *v {
        I32 => "i32",
        I64 => "i64",
        0x7d => "f32",
        F64 => "f64",
        _ => "?",
    };
    let p: Vec<&str> = params.iter().map(t).collect();
    let r: Vec<&str> = results.iter().map(t).collect();
    format!("({}) -> ({})", p.join(", "), r.join(", "))
}

/// The host's refusals of `wasm` under an app.toml allowing `memory_pages`:
/// Ok with its shape, or Err with every sentence the host would say first.
/// mod_apps.c APP_WASM_MAX: the largest app.wasm the host reads.
pub const WASM_MAX: usize = 4 * 1024 * 1024;

/// Why an app.wasm was not read.
#[derive(Debug)]
pub enum ReadErr {
    Missing,
    NotRegular,
    TooBig(u64),
    Io(std::io::Error),
}

impl ReadErr {
    /// As a command's failure: too big is the host's refusal, the rest are
    /// a read that did not happen.
    pub fn fail(&self, p: &std::path::Path) -> crate::Fail {
        match self {
            ReadErr::Missing => crate::could_not(format!("there is no {}", p.display())),
            ReadErr::NotRegular => {
                crate::could_not(format!("cannot read {}: not a regular file (the router reads only one)", p.display()))
            }
            ReadErr::TooBig(n) => crate::refused(format!(
                "the router would refuse {}:\n  app.wasm is empty or more than {} bytes ({} here)",
                p.display(),
                WASM_MAX,
                n
            )),
            ReadErr::Io(e) => crate::could_not(format!("cannot read {}: {}", p.display(), e)),
        }
    }
}

/// app.wasm read as the host reads it (mod_apps.c read_wasm): a regular
/// file, at most WASM_MAX, its type and size known BEFORE any byte is read -
/// so a FIFO by that name is refused rather than waited on, and a huge file
/// is refused rather than loaded (!573 follow-up 4).
pub fn read(p: &std::path::Path) -> Result<Vec<u8>, ReadErr> {
    let md = match std::fs::metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(ReadErr::Missing),
        Err(e) => return Err(ReadErr::Io(e)),
    };
    if !md.is_file() {
        return Err(ReadErr::NotRegular);
    }
    if md.len() > WASM_MAX as u64 {
        return Err(ReadErr::TooBig(md.len()));
    }
    std::fs::read(p).map_err(ReadErr::Io)
}

/// What the validator accepts: wasmparser's defaults, with exception
/// handling's LEGACY encoding (try, catch, rethrow, delegate) on as well.
/// The exnref encoding (try_table, throw_ref) is on too, because wasmparser
/// 0.262 will not read a tag section without it, and is refused after
/// validation instead (exnref_op).
///
/// WHY. The App host's engine is WAMR 2.4.5's classic interpreter built
/// with WASM_ENABLE_EXCE_HANDLING and TAGS (agent-c/build.sh WAMR_DEFINES,
/// chosen on 2026-12-12 so Python Apps run): it loads the legacy
/// instructions - what clang's setjmp/longjmp lowering emits, and so what
/// MicroPython's exceptions are - and refuses try_table and throw_ref.
/// wasmparser 0.262's defaults are the other way round (exceptions on,
/// legacy_exceptions off), which refused every Python App and passed a
/// module the host cannot load.
///
/// BOUNDARY. Only exception handling is set to the host's; every other
/// proposal is wasmparser's default, and a module using one the engine
/// leaves out (GC, threads, memory64, tail calls) passes here and is
/// refused at load - module.rs's head says so for the rest of the list.
/// An App with exceptions needs edge-runtime 1.1 on the router
/// (beta.1 ran it on a 16 KiB stack, two Python calls deep - !755);
/// Tower holds that, not this check.
pub fn features() -> wasmparser::WasmFeatures {
    use wasmparser::WasmFeatures as F;
    F::default().union(F::LEGACY_EXCEPTIONS)
}

/// Whether a module uses exception handling: a tag section, which clang
/// writes for setjmp/longjmp and so every Python App has - the same test
/// Tower makes when it publishes a version (apps/catalog/wasm_engine.py)
/// and when it writes the package's Depends.
pub fn uses_exceptions(wasm: &[u8]) -> bool {
    wasmparser::Parser::new(0)
        .parse_all(wasm)
        .any(|p| matches!(p, Ok(wasmparser::Payload::TagSection(_))))
}

/// What check and build say of such a module: a router whose runtime is
/// older cannot load it, and Tower installs it only where it runs.
pub const EXCEPTIONS_NOTE: &str = "note: this module uses WebAssembly exception handling (every Python App does): it runs on edge-runtime 1.1 or newer, and Tower installs it only on routers that have it";

/// The first exnref instruction in a module that validated, or None: what
/// WAMR 2.4.5 refuses at load, said here first. Only the two instructions
/// are looked for; a module that declares an exnref local and never throws
/// or catches with it passes here and is refused at load.
fn exnref_op(wasm: &[u8]) -> Option<&'static str> {
    for payload in wasmparser::Parser::new(0).parse_all(wasm) {
        if let Ok(wasmparser::Payload::CodeSectionEntry(body)) = payload {
            let Ok(mut ops) = body.get_operators_reader() else { continue };
            while !ops.eof() {
                match ops.read() {
                    Ok(wasmparser::Operator::TryTable { .. }) => return Some("try_table"),
                    Ok(wasmparser::Operator::ThrowRef) => return Some("throw_ref"),
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
        }
    }
    None
}

pub fn check(wasm: &[u8], memory_pages: u64) -> Result<Shape, Vec<String>> {
    if wasm.is_empty() || wasm.len() > WASM_MAX {
        return Err(vec![format!("app.wasm is empty or more than {} bytes", WASM_MAX)]);
    }
    if let Err(e) = wasmparser::Validator::new_with_features(features()).validate_all(wasm) {
        return Err(vec![format!("app.wasm is not a WebAssembly module the engine can load: {}", e.message())]);
    }
    if let Some(at) = padded_table_index(wasm) {
        return Err(vec![format!(
            "app.wasm is not a WebAssembly module the engine can load: its call_indirect at byte {} names its table in more than one byte, which the router's engine (no reference types) refuses; link with -Wl,--compress-relocations, as tower-app build does",
            at
        )]);
    }
    if let Some(op) = exnref_op(wasm) {
        return Err(vec![format!(
            "app.wasm is not a WebAssembly module the engine can load: it uses {}, the newer exception handling the router's engine does not run; build with the legacy encoding (clang's default, -mllvm -wasm-use-legacy-eh)",
            op
        )]);
    }
    walk(wasm, memory_pages).map_err(|e| vec![e]).and_then(|(shape, refusals)| {
        if refusals.is_empty() {
            Ok(shape)
        } else {
            Err(refusals)
        }
    })
}

fn walk(wasm: &[u8], memory_pages: u64) -> Result<(Shape, Vec<String>), String> {
    let mut r = Reader { b: wasm, p: 8 }; // past \0asm and the version
    let mut types: Vec<Option<FuncType>> = Vec::new();
    let mut funcs: Vec<u32> = Vec::new(); // type index per function, imports first
    let mut exports: Vec<(String, u8, u32)> = Vec::new();
    let mut refusals = Vec::new();
    let mut shape = Shape { start_pages: 0, imports: Vec::new(), on_tag: false, on_reply: false };

    while r.p < wasm.len() {
        let id = r.byte()?;
        let len = r.leb()? as usize;
        let body = r.bytes(len)?;
        let mut s = Reader { b: body, p: 0 };
        match id {
            1 => {
                for _ in 0..s.leb()? {
                    if s.byte()? != 0x60 {
                        // A GC-proposal type: no host function has one, and
                        // the rest of the section cannot be walked by this
                        // reader. Any import naming it fails the signature.
                        types.push(None);
                        break;
                    }
                    let params = s.vec_valtypes()?;
                    let results = s.vec_valtypes()?;
                    types.push(Some(FuncType { params, results }));
                }
            }
            2 => {
                for _ in 0..s.leb()? {
                    let module = s.name()?;
                    let name = s.name()?;
                    let kind = s.byte()?;
                    if kind != 0 || module != "tower" {
                        refusals.push(format!(
                            "app.wasm imports {}.{}, which is not this host's API (module tower, api {})",
                            module,
                            name,
                            crate::manifest::api_version()
                        ));
                        // A non-function import's description cannot be
                        // skipped without its kind's grammar; the first
                        // refusal is the one the host says.
                        if kind != 0 {
                            return Ok((shape, refusals));
                        }
                    }
                    let ti = s.leb()? as u32;
                    funcs.push(ti);
                    if module == "tower" {
                        let want = HOST_API.iter().find(|(n, _, _)| *n == name);
                        let got = types.get(ti as usize).cloned().flatten();
                        match (want, got) {
                            (None, _) => refusals.push(format!(
                                "app.wasm imports tower.{}, which is not this host's API (module tower, api {})",
                                name,
                                crate::manifest::api_version()
                            )),
                            (Some((_, p, res)), Some(ft)) if ft.params == *p && ft.results == *res => {}
                            (Some((_, p, res)), got) => refusals.push(format!(
                                "app.wasm imports tower.{} as {}, and the host links it as {}",
                                name,
                                got.map(|f| sig(&f.params, &f.results)).unwrap_or_else(|| "a type that is not a function".into()),
                                sig(p, res)
                            )),
                        }
                        shape.imports.push(name);
                    }
                }
            }
            3 => {
                for _ in 0..s.leb()? {
                    funcs.push(s.leb()? as u32);
                }
            }
            5 => {
                if s.leb()? > 0 {
                    let _flags = s.leb()?;
                    let min = s.leb()?;
                    shape.start_pages = min;
                    if min > memory_pages {
                        refusals.push(format!(
                            "app.wasm starts with {} pages of memory (64 KiB each), and app.toml allows {}",
                            min, memory_pages
                        ));
                    }
                }
            }
            7 => {
                for _ in 0..s.leb()? {
                    let name = s.name()?;
                    let kind = s.byte()?;
                    let idx = s.leb()? as u32;
                    if kind == 0 && (name == "__post_instantiate" || name == "__wasm_call_ctors") {
                        refusals.push(format!(
                            "app.wasm exports {}, which the engine would run before the host checks the module; an App starts in app_init",
                            name
                        ));
                    }
                    exports.push((name, kind, idx));
                }
            }
            8 => refusals.push(
                "app.wasm has a start function, which would run before the host checks the module; an App starts in app_init"
                    .into(),
            ),
            _ => {}
        }
    }

    let type_of = |name: &str| -> Option<Option<FuncType>> {
        exports
            .iter()
            .find(|(n, k, _)| n == name && *k == 0)
            .map(|(_, _, idx)| funcs.get(*idx as usize).and_then(|t| types.get(*t as usize).cloned().flatten()))
    };
    for (name, params) in [
        ("app_init", &[][..]),
        ("app_tick", &[][..]),
        ("app_on_tag", &[I32, I32, F64, I32][..]),
        ("app_on_reply", &[I32, I32, F64][..]),
        ("app_on_config", &[][..]),
        ("app_on_net", &[I32, I32, I32][..]),
    ] {
        let optional = name != "app_init" && name != "app_tick";
        match type_of(name) {
            None if !optional => refusals.push(format!("app.wasm does not export {}", name)),
            None => {}
            Some(Some(ft)) if ft.params == params && ft.results.is_empty() => {
                if name == "app_on_tag" {
                    shape.on_tag = true;
                }
                if name == "app_on_reply" {
                    shape.on_reply = true;
                }
            }
            Some(_) => refusals.push(format!(
                "app.wasm exports {} with a signature this host does not call (it calls {})",
                name,
                sig(params, &[])
            )),
        }
    }
    if !shape.on_reply {
        if let Some(ask) = shape.imports.iter().find(|n| *n == "read_now" || *n == "write_req") {
            refusals.push(format!(
                "app.wasm imports tower.{} and exports no app_on_reply(i32, i32, f64) to hear its answers",
                ask
            ));
        }
    }
    Ok((shape, refusals))
}

/// The first call_indirect whose table index is not the one zero byte
/// the router's engine reads: None when there is none. The engine has no
/// reference types, so it reads that index as a reserved byte that must
/// be 0x00, and wasm-ld writes it as a five-byte number unless the link
/// compresses relocations. Read off the raw bytes, since a parser hands
/// back the index's value - 0 either way.
fn padded_table_index(wasm: &[u8]) -> Option<usize> {
    for payload in wasmparser::Parser::new(0).parse_all(wasm) {
        if let Ok(wasmparser::Payload::CodeSectionEntry(body)) = payload {
            let Ok(mut ops) = body.get_operators_reader() else { continue };
            while !ops.eof() {
                let Ok((op, at)) = ops.read_with_offset() else { break };
                let at = at as usize;
                if let wasmparser::Operator::CallIndirect { .. } = op {
                    // 0x11, the type index (a LEB), then the table's.
                    let mut p = at + 1;
                    while wasm.get(p).is_some_and(|b| b & 0x80 != 0) {
                        p += 1;
                    }
                    if wasm.get(p + 1) != Some(&0) {
                        return Some(at);
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A module from parts: the smallest wasm the tests below can bend.
    fn module(sections: &[(u8, Vec<u8>)]) -> Vec<u8> {
        let mut m = b"\0asm\x01\0\0\0".to_vec();
        for (id, body) in sections {
            m.push(*id);
            m.push(body.len() as u8);
            m.extend(body);
        }
        m
    }
    fn name(s: &str) -> Vec<u8> {
        let mut v = vec![s.len() as u8];
        v.extend(s.as_bytes());
        v
    }

    /// types: 0 = () -> (), 1 = (i32,i32,i32) -> (); imports as given;
    /// two functions of type 0 exported as app_init and app_tick; memory
    /// of `pages`.
    fn app(imports: &[(&str, &str)], pages: u8, extra: &[(u8, Vec<u8>)]) -> Vec<u8> {
        let types = vec![2, 0x60, 0, 0, 0x60, 3, I32, I32, I32, 0];
        let mut imp = vec![imports.len() as u8];
        for (m, n) in imports {
            imp.extend(name(m));
            imp.extend(name(n));
            imp.extend([0, 1]);
        }
        let funcs = vec![2, 0, 0];
        let mem = vec![1, 0, pages];
        let mut exp = vec![2];
        exp.extend(name("app_init"));
        exp.extend([0, imports.len() as u8]);
        exp.extend(name("app_tick"));
        exp.extend([0, imports.len() as u8 + 1]);
        let code = vec![2, 2, 0, 0x0b, 2, 0, 0x0b];
        let mut s = vec![(1, types)];
        if !imports.is_empty() {
            s.push((2, imp));
        }
        s.push((3, funcs));
        s.push((5, mem));
        s.push((7, exp));
        for e in extra {
            s.push(e.clone());
        }
        s.push((10, code));
        // sections must be in order: a start section (8) goes before code
        s.sort_by_key(|(id, _)| if *id == 8 { 7 } else { *id });
        module(&s)
    }

    /// An App whose app_tick is `body` (no locals), with a tag section
    /// declaring one tag of type (i32) -> () - the shape clang's
    /// setjmp/longjmp lowering gives a module (__c_longjmp).
    fn app_with_tick(body: &[u8]) -> Vec<u8> {
        let types = vec![2, 0x60, 0, 0, 0x60, 1, I32, 0];
        let funcs = vec![2, 0, 0];
        let mem = vec![1, 0, 2];
        let tags = vec![1, 0, 1];
        let mut exp = vec![2];
        exp.extend(name("app_init"));
        exp.extend([0, 0]);
        exp.extend(name("app_tick"));
        exp.extend([0, 1]);
        let mut tick = vec![0];
        tick.extend(body);
        let mut code = vec![2, 2, 0, 0x0b, tick.len() as u8];
        code.extend(tick);
        // the tag section (13) sits between memory (5) and export (7)
        module(&[(1, types), (3, funcs), (5, mem), (13, tags), (7, exp), (10, code)])
    }

    #[test]
    fn legacy_exception_handling_passes_and_exnref_is_refused() {
        // try (i32.const 0; throw 0) catch 0 (drop) end - what a Python
        // App's MicroPython is made of
        let legacy = app_with_tick(&[0x06, 0x40, 0x41, 0x00, 0x08, 0x00, 0x07, 0x00, 0x1a, 0x0b, 0x0b]);
        check(&legacy, 2).expect("the legacy encoding passes");
        // try_table with no catches: the exnref proposal, which the host's
        // WAMR does not load
        let exnref = app_with_tick(&[0x1f, 0x40, 0x00, 0x0b, 0x0b]);
        let e = check(&exnref, 2).unwrap_err();
        assert!(e[0].contains("it uses try_table"), "{:?}", e);
    }

    /// An App whose app_tick calls through table 0 with `index` as the
    /// call_indirect's table index bytes.
    fn app_calling_indirect(index: &[u8]) -> Vec<u8> {
        let types = vec![1, 0x60, 0, 0];
        let funcs = vec![2, 0, 0];
        let table = vec![1, 0x70, 0x00, 1];
        let mem = vec![1, 0, 2];
        let mut exp = vec![2];
        exp.extend(name("app_init"));
        exp.extend([0, 0]);
        exp.extend(name("app_tick"));
        exp.extend([0, 1]);
        let mut tick = vec![0, 0x41, 0x00, 0x11, 0x00];
        tick.extend(index);
        tick.push(0x0b);
        let mut code = vec![2, 2, 0, 0x0b, tick.len() as u8];
        code.extend(tick);
        module(&[(1, types), (3, funcs), (4, table), (5, mem), (7, exp), (10, code)])
    }

    #[test]
    fn a_padded_call_indirect_table_index_is_refused() {
        // what wasm-ld leaves without --compress-relocations: the engine
        // reads "zero byte expected" and refuses the module at load
        let padded = app_calling_indirect(&[0x80, 0x80, 0x80, 0x80, 0x00]);
        let e = check(&padded, 2).unwrap_err();
        assert!(e[0].contains("--compress-relocations"), "{:?}", e);
        check(&app_calling_indirect(&[0x00]), 2).expect("one zero byte passes");
    }

    #[test]
    fn an_app_that_asks_must_export_app_on_reply() {
        let asks = app(&[("tower", "read_now")], 2, &[]);
        let e = check(&asks, 2).unwrap_err();
        assert!(e.iter().any(|r| r.contains("exports no app_on_reply")), "{:?}", e);
        assert!(uses_asks(&asks));
        assert!(!uses_asks(&app(&[("tower", "tag_get")], 2, &[])));
    }

    #[test]
    fn app_on_config_is_optional_and_held_to_its_signature() {
        // tests/apps/src/configured.c exports app_on_config() -> ()
        let wasm = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/apps/wasm/configured.wasm"));
        if let Ok(wasm) = wasm {
            check(&wasm, 2).expect("configured passes");
        }
        // app_on_config exported as (i32, i32, i32) -> ()
        let types = vec![2, 0x60, 0, 0, 0x60, 3, I32, I32, I32, 0];
        let funcs = vec![3, 0, 0, 1];
        let mem = vec![1, 0, 2];
        let mut exp = vec![3];
        exp.extend(name("app_init"));
        exp.extend([0, 0]);
        exp.extend(name("app_tick"));
        exp.extend([0, 1]);
        exp.extend(name("app_on_config"));
        exp.extend([0, 2]);
        let code = vec![3, 2, 0, 0x0b, 2, 0, 0x0b, 2, 0, 0x0b];
        let wrong = module(&[(1, types), (3, funcs), (5, mem), (7, exp), (10, code)]);
        let e = check(&wrong, 2).unwrap_err();
        assert!(e.iter().any(|r| r.contains("exports app_on_config with a signature")), "{:?}", e);
    }

    /// publish is this host's API as (i32, i32, f64) -> (i32), marked by
    /// uses_pub alone (board O).
    #[test]
    fn publish_links_with_its_signature_and_is_marked() {
        let m = app(&[("tower", "publish")], 2, &[]);
        let e = check(&m, 2).unwrap_err();
        assert!(e.iter().any(|r| r.contains("tower.publish") && r.contains("(i32, i32, f64) -> (i32)")), "{:?}", e);
        assert!(uses_pub(&m));
        assert!(!uses_net(&m) && !uses_asks(&m));
        assert!(pub_note().contains(PUB_RUNTIME));
    }

    /// The network calls are this host's API with the signatures
    /// mod_apps.c's natives[] links, marked by uses_net; app_on_net is
    /// optional (an App may poll net_recv) and held to (i32, i32, i32).
    #[test]
    fn the_network_calls_link_and_app_on_net_is_held_to_its_signature() {
        let all = app(&[("tower", "net_connect"), ("tower", "net_send"), ("tower", "net_recv"), ("tower", "net_close")], 2, &[]);
        let e = check(&all, 2).unwrap_err();
        // app()'s one import type is () -> (): each refusal is the signature,
        // never "not this host's API".
        assert!(e.iter().all(|r| r.contains("and the host links it as")), "{:?}", e);
        assert!(e.iter().any(|r| r.contains("tower.net_connect") && r.contains("(i32, i32, i32, i32, i32) -> (i32)")), "{:?}", e);
        assert!(uses_net(&all));
        assert!(!uses_net(&app(&[("tower", "tag_get")], 2, &[])));
        assert!(!uses_asks(&all));
        assert!(net_note().contains(NET_RUNTIME));
        assert!(!uses_pub(&all));
        // app_on_net exported as () -> ()
        let types = vec![1, 0x60, 0, 0];
        let funcs = vec![3, 0, 0, 0];
        let mem = vec![1, 0, 2];
        let mut exp = vec![3];
        exp.extend(name("app_init"));
        exp.extend([0, 0]);
        exp.extend(name("app_tick"));
        exp.extend([0, 1]);
        exp.extend(name("app_on_net"));
        exp.extend([0, 2]);
        let code = vec![3, 2, 0, 0x0b, 2, 0, 0x0b, 2, 0, 0x0b];
        let wrong = module(&[(1, types), (3, funcs), (5, mem), (7, exp), (10, code)]);
        let e = check(&wrong, 2).unwrap_err();
        assert!(e.iter().any(|r| r.contains("exports app_on_net with a signature") && r.contains("(i32, i32, i32)")), "{:?}", e);
    }

    #[test]
    fn the_committed_exception_app_passes() {
        // tests/apps/src/jumper.c, built with -mllvm -wasm-enable-sjlj
        let wasm = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/apps/wasm/jumper.wasm"));
        if let Ok(wasm) = wasm {
            check(&wasm, 2).expect("jumper passes");
        }
    }

    #[test]
    fn a_plain_app_passes() {
        let s = check(&app(&[("tower", "log")], 2, &[]), 2).expect("passes");
        assert_eq!(s.start_pages, 2);
        assert_eq!(s.imports, vec!["log".to_string()]);
    }

    #[test]
    fn refuses_what_the_host_refuses() {
        let e = check(&app(&[("wasi_snapshot_preview1", "fd_write")], 2, &[]), 2).unwrap_err();
        assert!(e[0].contains("imports wasi_snapshot_preview1.fd_write"), "{:?}", e);
        let e = check(&app(&[("tower", "open")], 2, &[]), 2).unwrap_err();
        assert!(e[0].contains("tower.open, which is not this host's API"), "{:?}", e);
        // tag_get is (i32,i32,i32) -> i32; type 1 has no result
        let e = check(&app(&[("tower", "tag_get")], 2, &[]), 2).unwrap_err();
        assert!(e[0].contains("tower.tag_get as (i32, i32, i32) -> ()"), "{:?}", e);
        let e = check(&app(&[], 3, &[]), 2).unwrap_err();
        assert!(e[0].contains("starts with 3 pages"), "{:?}", e);
        let e = check(&app(&[], 2, &[(8, vec![0])]), 2).unwrap_err();
        assert!(e.iter().any(|m| m.contains("has a start function")), "{:?}", e);
        let big = vec![0u8; WASM_MAX + 1];
        let e = check(&big, 2).unwrap_err();
        assert!(e[0].contains("more than 4194304 bytes"), "{:?}", e);
        let e = check(b"\0asm\x01\0\0\0\x01", 2).unwrap_err();
        assert!(e[0].contains("not a WebAssembly module"), "{:?}", e);
    }
}
