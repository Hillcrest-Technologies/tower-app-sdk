//! app.toml, read by the router's own parser (cli/csrc/manifest_shim.c over
//! agent-c/src/runtime/apps_manifest.c - build.rs compiles both). There is
//! no Rust reading of the manifest anywhere in tower-app: every field the
//! command line uses comes back through Summary.
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};
use std::path::Path;

const NAME_MAX: usize = 59; // apps.h APP_NAME_MAX
const VERSION_MAX: usize = 32; // apps.h APP_VERSION_MAX
const MAX_PUB: usize = 32; // apps.h APP_MAX_PUB
const PUB_KEY_MAX: usize = 32; // apps.h APP_PUB_KEY_MAX

/// manifest_shim.c's tower_app_summary_t, field for field.
#[repr(C)]
struct RawSummary {
    name: [c_char; NAME_MAX + 1],
    version: [c_char; VERSION_MAX + 1],
    api: c_int,
    memory_pages: c_int,
    tick_ms: c_int,
    nreads: c_int,
    nconfig: c_int,
    nwrites: c_int,
    nequipment: c_int,
    nuses: c_int,
    nnet: c_int,
    npub: c_int,
    pub_keys: [[c_char; PUB_KEY_MAX + 1]; MAX_PUB],
}

extern "C" {
    fn tower_app_manifest_load(path: *const c_char, why: *mut c_char, whysz: usize, out: *mut RawSummary) -> c_int;
    fn tower_app_name_valid(s: *const c_char) -> c_int;
    fn tower_app_api_version() -> c_int;
    fn tower_app_tag_name_valid(s: *const c_char) -> c_int;
}

#[derive(Debug, Clone)]
pub struct Summary {
    pub name: String,
    pub version: String,
    pub api: i32,
    pub memory_pages: i32,
    pub tick_ms: i32,
    pub nreads: i32,
    pub nconfig: i32,
    pub nwrites: i32,
    /// api 2's [[equipment]] and [[uses]]; [[config]] is `nconfig`.
    pub nequipment: i32,
    pub nuses: i32,
    /// api 3's [[network]] tables: where the App may connect.
    pub nnet: i32,
    /// api 3: [[publish]] tables (board O), and their keys in order.
    pub npub: i32,
    pub pub_keys: Vec<String>,
}

fn text(b: &[c_char]) -> String {
    unsafe { CStr::from_ptr(b.as_ptr()) }.to_string_lossy().into_owned()
}

/// app.toml at `path`: its summary, or the router's sentence refusing it.
pub fn load(path: &Path) -> Result<Summary, String> {
    let p = CString::new(path.as_os_str().to_string_lossy().as_bytes())
        .map_err(|_| format!("{} is not a path the parser can open", path.display()))?;
    let mut why = vec![0 as c_char; 512];
    let mut raw: RawSummary = unsafe { std::mem::zeroed() };
    let r = unsafe { tower_app_manifest_load(p.as_ptr(), why.as_mut_ptr(), why.len(), &mut raw) };
    if r != 0 {
        return Err(text(&why));
    }
    Ok(Summary {
        name: text(&raw.name),
        version: text(&raw.version),
        api: raw.api,
        memory_pages: raw.memory_pages,
        tick_ms: raw.tick_ms,
        nreads: raw.nreads,
        nconfig: raw.nconfig,
        nwrites: raw.nwrites,
        nequipment: raw.nequipment,
        nuses: raw.nuses,
        nnet: raw.nnet,
        npub: raw.npub,
        pub_keys: raw.pub_keys.iter().take(raw.npub.clamp(0, MAX_PUB as i32) as usize).map(|k| text(k)).collect(),
    })
}

/// Whether `s` is an App name, by the router's rule.
pub fn name_valid(s: &str) -> bool {
    match CString::new(s) {
        Ok(c) => unsafe { tower_app_name_valid(c.as_ptr()) != 0 },
        Err(_) => false,
    }
}

/// Whether `s` is a tag name the bus takes, by the runtime's own subject
/// rule (manifest_shim.c, subject.c).
pub fn tag_name_valid(s: &str) -> bool {
    match CString::new(s) {
        Ok(c) => unsafe { tower_app_tag_name_valid(c.as_ptr()) != 0 },
        Err(_) => false,
    }
}

pub fn api_version() -> i32 {
    unsafe { tower_app_api_version() }
}
