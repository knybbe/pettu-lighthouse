//! Tiny platform bridge: console logging, persistent storage, URL query
//! parameters and share/clipboard. On the web these call functions registered
//! by the `pettu` miniquad JS plugin in web/index.html; natively they use
//! stdout, a file and environment variables.

#[cfg(target_arch = "wasm32")]
mod imp {
    use std::sync::Mutex;

    static PENDING_ACTIONS: Mutex<Vec<(i32, i32)>> = Mutex::new(Vec::new());

    /// Receive an accessibility button activation from JS (exported from wasm).
    #[no_mangle]
    pub extern "C" fn pettu_action(code: i32, arg: i32) {
        if let Ok(mut q) = PENDING_ACTIONS.lock() {
            q.push((code, arg));
        }
    }

    /// Hidden accessibility button focus (code, arg); code 0 = nothing focused.
    static FOCUS: Mutex<(i32, i32)> = Mutex::new((0, 0));

    /// JS reports focus/blur on the hidden accessibility buttons (exported from wasm).
    #[no_mangle]
    pub extern "C" fn pettu_focus(code: i32, arg: i32) {
        if let Ok(mut f) = FOCUS.lock() {
            *f = (code, arg);
        }
    }

    pub fn focused() -> Option<(i32, i32)> {
        FOCUS.lock().ok().map(|f| *f).filter(|f| f.0 != 0)
    }

    pub fn coarse_pointer() -> bool {
        unsafe { pettu_coarse_pointer() != 0 }
    }

    pub fn light_mode() -> bool {
        unsafe { pettu_light_mode() != 0 }
    }

    pub fn take_actions() -> Vec<(i32, i32)> {
        PENDING_ACTIONS
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default()
    }

    #[link(wasm_import_module = "env")]
    extern "C" {
        fn pettu_log(ptr: *const u8, len: u32);
        fn pettu_store_set(kptr: *const u8, klen: u32, vptr: *const u8, vlen: u32);
        fn pettu_store_get(kptr: *const u8, klen: u32, buf: *mut u8, buf_len: u32) -> i32;
        fn pettu_query_int(kptr: *const u8, klen: u32) -> i32;
        fn pettu_query_str(kptr: *const u8, klen: u32, buf: *mut u8, buf_len: u32) -> i32;
        fn pettu_share(ptr: *const u8, len: u32);
        fn pettu_ready();
        fn pettu_sync(ptr: *const u8, len: u32);
        fn pettu_coarse_pointer() -> i32;
        fn pettu_light_mode() -> i32;
    }

    /// Lets the JS plugin loader verify the plugin is used by this crate.
    #[no_mangle]
    pub extern "C" fn pettu_crate_version() -> u32 {
        1
    }

    pub fn log(s: &str) {
        unsafe { pettu_log(s.as_ptr(), s.len() as u32) }
    }

    pub fn store_set(key: &str, val: &str) {
        unsafe { pettu_store_set(key.as_ptr(), key.len() as u32, val.as_ptr(), val.len() as u32) }
    }

    pub fn store_get(key: &str) -> Option<String> {
        let mut buf = vec![0u8; 256];
        let n = unsafe { pettu_store_get(key.as_ptr(), key.len() as u32, buf.as_mut_ptr(), buf.len() as u32) };
        if n < 0 {
            return None;
        }
        buf.truncate(n as usize);
        String::from_utf8(buf).ok()
    }

    pub fn query_int(key: &str) -> Option<i32> {
        let v = unsafe { pettu_query_int(key.as_ptr(), key.len() as u32) };
        (v >= 0).then_some(v)
    }

    pub fn query_str(key: &str) -> Option<String> {
        let mut buf = vec![0u8; 128];
        let n = unsafe { pettu_query_str(key.as_ptr(), key.len() as u32, buf.as_mut_ptr(), buf.len() as u32) };
        if n < 0 {
            return None;
        }
        buf.truncate(n as usize);
        String::from_utf8(buf).ok()
    }

    pub fn share(text: &str) {
        unsafe { pettu_share(text.as_ptr(), text.len() as u32) }
    }

    pub fn ready() {
        unsafe { pettu_ready() }
    }

    pub fn sync(json: &str) {
        unsafe { pettu_sync(json.as_ptr(), json.len() as u32) }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use std::path::PathBuf;

    fn store_path(key: &str) -> PathBuf {
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .unwrap_or_else(std::env::temp_dir);
        base.join("pettu-lighthouse").join(format!("{key}.txt"))
    }

    pub fn log(s: &str) {
        println!("{s}");
    }

    pub fn store_set(key: &str, val: &str) {
        let p = store_path(key);
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, val);
    }

    pub fn store_get(key: &str) -> Option<String> {
        std::fs::read_to_string(store_path(key)).ok()
    }

    /// `PETTU_DEBUG=1`, `PETTU_LEVEL=3` etc.
    pub fn query_int(key: &str) -> Option<i32> {
        std::env::var(format!("PETTU_{}", key.to_uppercase()))
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &i32| *v >= 0)
    }

    pub fn query_str(key: &str) -> Option<String> {
        std::env::var(format!("PETTU_{}", key.to_uppercase())).ok()
    }

    pub fn share(text: &str) {
        println!("{text}");
    }

    pub fn ready() {}

    pub fn sync(_json: &str) {}

    pub fn take_actions() -> Vec<(i32, i32)> {
        Vec::new()
    }

    pub fn focused() -> Option<(i32, i32)> {
        None
    }

    pub fn coarse_pointer() -> bool {
        false
    }

    pub fn light_mode() -> bool {
        query_str("theme").is_some_and(|s| s.trim().eq_ignore_ascii_case("light"))
    }
}

pub use imp::{
    coarse_pointer, focused, light_mode, log, query_int, query_str, ready, share, store_get, store_set, sync,
    take_actions,
};
