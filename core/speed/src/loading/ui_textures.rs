//! Heterogeneous background pre-reading of in-game UI textures (`0x16c2980`).
//!
//! When starting a new game (`0x803270` -> `0x81ab20`) or loading a save, the
//! main thread spends ~1.5–2.3 s running pure-CPU world initialization while
//! disk I/O sits idle, and immediately afterwards `0x81af10` (in-game UI build)
//! plus the first rendered frame spend ~400 ms inside
//! `CTextureHandler::LoadTexture` (`0x16c2980`), of which ~200 ms is serial
//! synchronous file resolution and disk I/O (`0x16c24d0`, `PHYSFS_exists`,
//! `0x1718300` / `CreateFileW`, `ReadFile`, `CloseHandle`).
//!
//! At entry to `0x81ab20(idler)`, the graphic database (`[idler + 0x11c0]`)
//! already holds every registered `CSpriteType` (including DLC and mod
//! overrides). We scan its unloaded non-menu `CSpriteType` entries once (<0.5
//! ms on the main thread), hand their `gfx/interface/` paths to two lightweight
//! background I/O threads while `0x81ab20` runs its CPU-bound world setup, and
//! read the raw file bytes through PhysFS (respecting mod search-path order and
//! `opens.rs` concurrent read safety).
//!
//! When `0x16c2980` subsequently loads a preloaded texture, it skips
//! `0x16c24d0`, `PHYSFS_exists`, `0x1718300`, `PHYSFS_fileLength`,
//! `PHYSFS_read`, and `PHYSFS_close`, handing the cached bytes directly to the
//! game's own decoder (`0x16cc6e0`), D3D9 upload, transparency mask builder,
//! and cleanup code. Consumed entries are freed immediately, and any unconsumed
//! entries expire automatically after 15 seconds.
use crate::loading_times::SAVE_READ as SAVE_READ_5CF740;
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::hooks::Call;
use eu4_harmony_core_native::objects::application::{globals::APP as APP_GLOBAL, MAIN_MENU_ARGS};
use eu4_harmony_core_native::objects::gui::{functions::SPRITE_TYPE_UNLOAD, sprite_type};
use eu4_harmony_core_native::points::{Function, Point};
use eu4_harmony_core_native::speed_up::SpeedUp;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::{c_char, CString};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

const WORLD_INIT_81AB20: usize = 0x81ab20;
const APP_GRAPHICS: usize = MAIN_MENU_ARGS.0;

const LOAD_TEXTURE_CHECK: usize = 0x16c29f6;
const LOAD_TEXTURE_MISS_DONE: usize = 0x16c2a05;
const LOAD_TEXTURE_HIT_TARGET: usize = 0x16c2c48;
const LOAD_TEXTURE_READ: usize = 0x16c2cd5;
const LOAD_TEXTURE_READ_DONE: usize = 0x16c2ced;

const RESOLVE_TEXTURE_PATH: usize = 0x16c24d0;
const STRING_ASSIGN: usize = 0x95110;
const PHYSFS_EXISTS: usize = 0x19f6ea0;
const PHYSFS_FILE_LENGTH: usize = 0x19f6ec0;
const PHYSFS_OPEN_READ: usize = 0x19f7f60;
const PHYSFS_READ: usize = 0x19f8150;
const PHYSFS_CLOSE: usize = 0x19f66c0;

const IDLER_GRAPHIC_DB: usize = 0x11c0;
const GRAPHIC_DB_BUCKET_COUNT: usize = 0xec;
const GRAPHIC_DB_BUCKETS: usize = 0xf0;
const GRAPHIC_OBJ_GROUP: usize = 0x40;
const GRAPHIC_MAIN_MENU_GROUP: i32 = 1;

const SPRITE_PRIMARY_TEX: usize = 0x70;
const SPRITE_MASK_TEX: usize = 0x1e8;
const SPRITE_ENTRIES_BEGIN: usize = 0x150;
const SPRITE_ENTRIES_END: usize = 0x158;
const SPRITE_ENTRY_STRIDE: usize = 0x98;
const SPRITE_ENTRY_TEX1: usize = 0x10;
const SPRITE_ENTRY_TEX2: usize = 0x30;
const SPRITE_ENTRY_TEX1_PTR: usize = 0x80;
const SPRITE_ENTRY_TEX2_PTR: usize = 0x88;

const MAX_TEXTURE_FILE_BYTES: usize = 0x1000000; // 16 MiB (matches 0x16c2cb7)
const MAX_CACHE_TOTAL_BYTES: usize = 96 * 1024 * 1024;
const CACHE_TTL: Duration = Duration::from_secs(15);
const PRELOAD_WORKERS: usize = 2;

type WorldInitFn = unsafe extern "C" fn(usize);
type StringAssignFn = unsafe extern "C" fn(usize, *const u8, usize);
type PhysfsExistsFn = unsafe extern "C" fn(*const c_char) -> i32;
type PhysfsOpenReadFn = unsafe extern "C" fn(*const c_char) -> usize;
type PhysfsFileLengthFn = unsafe extern "C" fn(usize) -> i64;
type PhysfsReadFn = unsafe extern "C" fn(usize, *mut u8, u32, u32) -> i64;
type PhysfsCloseFn = unsafe extern "C" fn(usize) -> i32;

static ORIG_WORLD_INIT: Function<WorldInitFn> = Function::new();
static STRING_ASSIGN_FN: Function<StringAssignFn> = Function::new();
static PHYSFS_EXISTS_FN: Function<PhysfsExistsFn> = Function::new();
static PHYSFS_OPEN_READ_FN: Function<PhysfsOpenReadFn> = Function::new();
static PHYSFS_FILE_LENGTH_FN: Function<PhysfsFileLengthFn> = Function::new();
static PHYSFS_READ_FN: Function<PhysfsReadFn> = Function::new();
static PHYSFS_CLOSE_FN: Function<PhysfsCloseFn> = Function::new();

struct PreloadedTexture {
    resolved_path: String,
    bytes: Vec<u8>,
}

struct PreloadState {
    entries: HashMap<String, PreloadedTexture>,
    total_bytes: usize,
    created_at: Option<Instant>,
    cancel: Option<Arc<AtomicBool>>,
}

impl PreloadState {
    fn new() -> Self {
        Self { entries: HashMap::new(), total_bytes: 0, created_at: None, cancel: None }
    }
}

static PRELOAD: LazyLock<Mutex<PreloadState>> = LazyLock::new(|| Mutex::new(PreloadState::new()));
static PRELOAD_NON_EMPTY: AtomicBool = AtomicBool::new(false);

/// Gates preload worker threads against `PHYSFS_deinit` so no background
/// thread calls `PHYSFS_*` during or after shutdown teardown.
struct WorkerGate {
    shutting_down: AtomicBool,
    active: Mutex<usize>,
    idle: Condvar,
}

struct WorkerLease<'a> {
    gate: &'a WorkerGate,
}

impl Drop for WorkerLease<'_> {
    fn drop(&mut self) {
        let mut active = self.gate.active.lock().unwrap_or_else(|e| e.into_inner());
        *active = active.saturating_sub(1);
        if *active == 0 {
            self.gate.idle.notify_all();
        }
    }
}

impl WorkerGate {
    const fn new() -> Self {
        Self { shutting_down: AtomicBool::new(false), active: Mutex::new(0), idle: Condvar::new() }
    }

    fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::Acquire)
    }

    fn try_enter(&self) -> Option<WorkerLease<'_>> {
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        if self.shutting_down.load(Ordering::Acquire) {
            return None;
        }
        *active += 1;
        Some(WorkerLease { gate: self })
    }

    fn begin_shutdown(&self) {
        let _active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        self.shutting_down.store(true, Ordering::Release);
    }

    fn shutdown_and_wait(&self, limit: Duration) -> bool {
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        self.shutting_down.store(true, Ordering::Release);
        if *active == 0 {
            return true;
        }
        let deadline = Instant::now() + limit;
        while *active > 0 {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return false;
            }
            let (guard, wait) = self.idle.wait_timeout(active, remaining).unwrap_or_else(|e| e.into_inner());
            active = guard;
            if wait.timed_out() && *active > 0 {
                return false;
            }
        }
        true
    }
}

static WORKERS: WorkerGate = WorkerGate::new();

/// Cancels any in-flight UI texture preload and prevents new workers from
/// starting while the game is shutting down.
pub fn begin_shutdown() {
    WORKERS.begin_shutdown();
    clear_preload();
}

/// Cancels active UI texture preload workers and waits up to `limit` for them
/// to exit before `PHYSFS_deinit`. Returns `true` when no worker remains active.
pub fn shutdown(limit: Duration) -> bool {
    clear_preload();
    WORKERS.shutdown_and_wait(limit)
}

thread_local! {
    static PENDING_BYTES: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
}

/// Pre-reads in-game UI texture files on background I/O threads while world
/// setup runs on the main thread.
pub const SPEED_UP: SpeedUp = SpeedUp::new("ui-texture-preload", "loading", points, false);

fn points() -> Vec<Point> {
    vec![
        Point::replace(
            WORLD_INIT_81AB20,
            "48 8b c4 48 89 58 08 48 89 68 18 56 57 41 55 41 56 41 57",
            "in-game world initialization entry",
            world_init_with_preload as WorldInitFn,
            &ORIG_WORLD_INIT,
        ),
        Point::observe(
            SAVE_READ_5CF740,
            "48 89 4c 24 08 53 56 57 41 54 41 55 41 56 41 57",
            "save read entry for early UI texture preload",
            1,
            Some(on_save_read_start),
            None,
        ),
        Point::jump(
            LOAD_TEXTURE_CHECK,
            "48 8d 4c 24 40 e8 d0 fa ff ff 48 89 74 24 78",
            "CTextureHandler::LoadTexture preload cache lookup",
            preload_check_stub as *const () as usize,
            &PRELOAD_CHECK_RESUME,
        ),
        Point::keep(LOAD_TEXTURE_MISS_DONE, "48 8d 4c 24 40 48 83 7c 24 58 10 72 0e 48 8b", "LoadTexture cache miss continuation"),
        Point::keep(LOAD_TEXTURE_HIT_TARGET, "32 db 88 5c 24 30 ff 15 04 e6 90 00 84 c0 74 0d b3 01", "LoadTexture preloaded buffer lock entry"),
        Point::jump(
            LOAD_TEXTURE_READ,
            "45 8b ce 41 b8 01 00 00 00 49 8b d5 48 8b 4d c0 48 8b 09 e8 63 54 33 00",
            "CTextureHandler::LoadTexture preloaded bytes copy",
            preload_read_stub as *const () as usize,
            &PRELOAD_READ_RESUME,
        ),
        Point::keep(LOAD_TEXTURE_READ_DONE, "48 89 75 88 48 c7 45 90 01 00 00 00 89 75 98 c6", "LoadTexture after buffer fill"),
        Point::keep(RESOLVE_TEXTURE_PATH, "48 89 5c 24 08 48 89 7c 24 10 4c 89 74 24 18 55", "resolve texture path (.dds/.tga)"),
        Point::keep(SPRITE_TYPE_UNLOAD, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "CSpriteType::Unload vtable identity"),
        Point::keep(STRING_ASSIGN, "48 89 5c 24 10 48 89 6c 24 18 56 57 41 57 48 83", "std::string assign").recorded(STRING_ASSIGN_FN.slot()),
        Point::keep(PHYSFS_EXISTS, "48 83 ec 28 e8 c7 3e 00 00 33 c9 48 85 c0 0f 95", "PHYSFS_exists").recorded(PHYSFS_EXISTS_FN.slot()),
        Point::keep(PHYSFS_FILE_LENGTH, "48 8b 01 48 8b c8 48 ff 60 30 cc cc cc cc cc cc", "PHYSFS_fileLength").recorded(PHYSFS_FILE_LENGTH_FN.slot()),
        Point::keep(PHYSFS_OPEN_READ, "40 55 48 83 ec 30 48 8d 6c 24 20 48 89 5d 20 48", "PHYSFS_openRead").recorded(PHYSFS_OPEN_READ_FN.slot()),
        Point::keep(PHYSFS_READ, "40 53 48 83 ec 20 41 8b d8 45 8b c1 4c 0f af c3", "PHYSFS_read").recorded(PHYSFS_READ_FN.slot()),
        Point::keep(PHYSFS_CLOSE, "48 89 5c 24 08 57 48 83 ec 20 48 8b f9 48 8b 0d", "PHYSFS_close").recorded(PHYSFS_CLOSE_FN.slot()),
        Point::keep(0x14dc2a0usize, "39 69 40 75 13 80 79 44 00 74 0d 48", "graphic database object group and loaded offsets")
            .uses(&[GRAPHIC_OBJ_GROUP, sprite_type::LOADED]),
        Point::keep(0x156e115usize, "49 8d 56 70 e8 92 54 15 00 41", "CSpriteType primary texturefile string offset").uses(&[SPRITE_PRIMARY_TEX]),
        Point::keep(0x156d440usize, "48 8d 96 e8 01 00 00 c6 44 24", "CSpriteType mask texturefile string offset").uses(&[SPRITE_MASK_TEX]),
    ]
}

fn collapse_slashes(raw: &str, lowercase: bool) -> String {
    let mut s = String::with_capacity(raw.len());
    let mut prev_slash = false;
    for ch in raw.chars() {
        let ch = if ch == '\\' {
            '/'
        } else if lowercase {
            ch.to_ascii_lowercase()
        } else {
            ch
        };
        if ch == '/' {
            if !prev_slash && !s.is_empty() {
                s.push('/');
            }
            prev_slash = true;
        } else {
            s.push(ch);
            prev_slash = false;
        }
    }
    s
}

fn normalize_key(raw: &str) -> String {
    collapse_slashes(raw, true)
}

fn stem_without_file_extension(slash_norm: &str) -> Option<&str> {
    let file_start = slash_norm.rfind('/').map_or(0, |i| i + 1);
    slash_norm[file_start..].rfind('.').map(|dot| &slash_norm[..file_start + dot])
}

/// Resolves a texture path following `0x16c24d0` (slash normalization, `.dds`
/// preferred, then `.tga`, then the original path) using `PHYSFS_exists`.
unsafe fn resolve_via_physfs(raw: &str) -> Option<String> {
    let slash_norm = collapse_slashes(raw, false);
    if slash_norm.is_empty() {
        return None;
    }
    if let Some(stem) = stem_without_file_extension(&slash_norm) {
        for ext in [".dds", ".tga"] {
            let cand = format!("{stem}{ext}");
            if let Ok(cstr) = CString::new(cand.as_str()) {
                if unsafe { PHYSFS_EXISTS_FN.get()(cstr.as_ptr()) } != 0 {
                    return Some(cand);
                }
            }
        }
    }
    if let Ok(cstr) = CString::new(slash_norm.as_str()) {
        if unsafe { PHYSFS_EXISTS_FN.get()(cstr.as_ptr()) } != 0 {
            return Some(slash_norm);
        }
    }
    None
}

unsafe fn read_physfs_file(resolved: &str) -> Option<Vec<u8>> {
    let cstr = CString::new(resolved).ok()?;
    let handle = unsafe { PHYSFS_OPEN_READ_FN.get()(cstr.as_ptr()) };
    if handle == 0 {
        return None;
    }
    let len = unsafe { PHYSFS_FILE_LENGTH_FN.get()(handle) };
    let out = if len > 0 && (len as usize) < MAX_TEXTURE_FILE_BYTES {
        let mut buf = vec![0u8; len as usize];
        let got = unsafe { PHYSFS_READ_FN.get()(handle, buf.as_mut_ptr(), 1, len as u32) };
        if got == len {
            Some(buf)
        } else {
            None
        }
    } else {
        None
    };
    unsafe { PHYSFS_CLOSE_FN.get()(handle) };
    out
}

unsafe fn push_if_interface(str_ptr: usize, top_level_only: bool, seen: &mut HashSet<String>, dst: &mut Vec<(String, String)>) {
    let raw_bytes = unsafe { game_string::text(str_ptr as *const u8) };
    if raw_bytes.is_empty() {
        return;
    }
    if let Ok(raw_str) = std::str::from_utf8(raw_bytes) {
        let key = normalize_key(raw_str);
        if let Some(rest) = key.strip_prefix("gfx/interface/") {
            if top_level_only && rest.contains('/') {
                return;
            }
            if seen.insert(key.clone()) {
                dst.push((key, raw_str.to_owned()));
            }
        }
    }
}

unsafe fn collect_unloaded_ui_textures(idler: usize) -> Vec<(String, String)> {
    let db = unsafe { *((idler + IDLER_GRAPHIC_DB) as *const usize) };
    unsafe { collect_unloaded_ui_textures_from_db(db) }
}

unsafe fn collect_unloaded_ui_textures_from_db(db: usize) -> Vec<(String, String)> {
    let mut eager = Vec::new();
    let mut lazy = Vec::new();
    if db == 0 {
        return eager;
    }
    let bucket_count = unsafe { *((db + GRAPHIC_DB_BUCKET_COUNT) as *const u32) } as usize;
    let buckets = unsafe { *((db + GRAPHIC_DB_BUCKETS) as *const *const usize) };
    if buckets.is_null() || bucket_count == 0 {
        return eager;
    }

    let m = eu4_harmony_core_native::hooked_memory();
    let sprite_unload_addr = m.at(SPRITE_TYPE_UNLOAD);
    let mut seen = HashSet::new();

    for b in 0..bucket_count {
        let mut node = unsafe { *buckets.add(b) };
        while node != 0 {
            let obj = unsafe { *(node as *const usize) };
            node = unsafe { *((node + 8) as *const usize) };
            if obj == 0 {
                continue;
            }
            let vtable = unsafe { *(obj as *const usize) };
            if vtable == 0 || unsafe { *((vtable + 0x48) as *const usize) } != sprite_unload_addr {
                continue;
            }
            if unsafe { *((obj + GRAPHIC_OBJ_GROUP) as *const i32) } == GRAPHIC_MAIN_MENU_GROUP {
                continue;
            }
            let loaded = unsafe { *((obj + sprite_type::LOADED) as *const u8) } != 0;
            let is_lazy = unsafe { *((obj + sprite_type::LAZY) as *const u8) } != 0;
            // Group-0 lazy sprites already have `LOADED == 1` after startup while
            // their texture ID stays `-1` until first UI draw; preload their
            // top-level `gfx/interface/` files while skipping deep rarely-shown
            // asset folders (`missions/`, `ideas_EU4/`, `great_projects/`, ...).
            if loaded && !is_lazy {
                continue;
            }
            let top_level_only = loaded && is_lazy;
            let dst = if is_lazy { &mut lazy } else { &mut eager };

            // Primary texturefile (`+0x70`), loaded when `TEXTURE == -1`.
            if unsafe { *((obj + sprite_type::TEXTURE) as *const i32) } < 0 {
                unsafe { push_if_interface(obj + SPRITE_PRIMARY_TEX, top_level_only, &mut seen, dst) };
            }
            // Optional masking texture (`+0x1e8`).
            if !loaded {
                unsafe { push_if_interface(obj + SPRITE_MASK_TEX, false, &mut seen, dst) };
            }

            // Optional animation/overlay layer textures (`+0x150..+0x158`).
            let begin = unsafe { *((obj + SPRITE_ENTRIES_BEGIN) as *const usize) };
            let end = unsafe { *((obj + SPRITE_ENTRIES_END) as *const usize) };
            if begin != 0 && end > begin && (end - begin).is_multiple_of(SPRITE_ENTRY_STRIDE) {
                let mut cur = begin;
                while cur < end {
                    for (str_off, ptr_off) in [(SPRITE_ENTRY_TEX1, SPRITE_ENTRY_TEX1_PTR), (SPRITE_ENTRY_TEX2, SPRITE_ENTRY_TEX2_PTR)] {
                        if unsafe { *((cur + ptr_off) as *const usize) } == 0 {
                            unsafe { push_if_interface(cur + str_off, top_level_only, &mut seen, dst) };
                        }
                    }
                    cur += SPRITE_ENTRY_STRIDE;
                }
            }
        }
    }
    eager.extend(lazy);
    eager
}

fn start_background_preload(paths: Vec<(String, String)>) {
    if paths.is_empty() {
        return;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut st = PRELOAD.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(old) = st.cancel.take() {
            old.store(true, Ordering::Release);
        }
        st.entries.clear();
        st.total_bytes = 0;
        st.created_at = Some(Instant::now());
        st.cancel = Some(cancel.clone());
        PRELOAD_NON_EMPTY.store(false, Ordering::Release);
    }

    let paths = Arc::new(paths);
    let next = Arc::new(AtomicUsize::new(0));
    let worker_count = PRELOAD_WORKERS.min(paths.len());

    for i in 0..worker_count {
        let Some(lease) = WORKERS.try_enter() else {
            return;
        };
        let paths = paths.clone();
        let next = next.clone();
        let cancel = cancel.clone();
        let _ = std::thread::Builder::new().name(format!("eu4-harmony ui-tex {i}")).spawn(move || {
            let _lease = lease;
            eu4_harmony_core_base::guarded("ui texture preload worker", || loop {
                if cancel.load(Ordering::Acquire) || WORKERS.is_shutting_down() {
                    return;
                }
                let idx = next.fetch_add(1, Ordering::Relaxed);
                if idx >= paths.len() {
                    return;
                }
                let (key, raw) = &paths[idx];
                let Some(resolved) = (unsafe { resolve_via_physfs(raw) }) else {
                    continue;
                };
                if cancel.load(Ordering::Acquire) || WORKERS.is_shutting_down() {
                    return;
                }
                let Some(bytes) = (unsafe { read_physfs_file(&resolved) }) else {
                    continue;
                };
                let size = bytes.len();
                let mut st = PRELOAD.lock().unwrap_or_else(|e| e.into_inner());
                if cancel.load(Ordering::Acquire) || WORKERS.is_shutting_down() {
                    return;
                }
                if st.total_bytes.saturating_add(size) > MAX_CACHE_TOTAL_BYTES {
                    cancel.store(true, Ordering::Release);
                    return;
                }
                st.total_bytes += size;
                st.entries.insert(key.clone(), PreloadedTexture { resolved_path: resolved, bytes });
                PRELOAD_NON_EMPTY.store(true, Ordering::Release);
            });
        });
    }
}

/// Cancels any active preload workers and releases buffered texture bytes on
/// world reset so returning to the main menu or switching saves never retains
/// stale preload memory.
pub(crate) fn clear_preload() {
    let mut st = PRELOAD.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(old) = st.cancel.take() {
        old.store(true, Ordering::Release);
    }
    st.entries.clear();
    st.entries.shrink_to_fit();
    st.total_bytes = 0;
    st.created_at = None;
    PRELOAD_NON_EMPTY.store(false, Ordering::Release);
    let _ = PENDING_BYTES.try_with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut() {
            *slot = None;
        }
    });
}

fn reuse_recent_preload(refresh_ttl: bool) -> bool {
    let mut st = PRELOAD.lock().unwrap_or_else(|e| e.into_inner());
    let recent = st.created_at.is_some_and(|t| t.elapsed() < Duration::from_secs(10));
    if recent && refresh_ttl {
        st.created_at = Some(Instant::now());
    }
    recent
}

fn on_save_read_start(call: &mut Call) {
    if reuse_recent_preload(false) {
        return;
    }
    let m = call.memory();
    let Ok(app) = m.ptr(m.at(APP_GLOBAL)) else { return };
    if app == 0 {
        return;
    }
    let Ok(db) = m.ptr(app + APP_GRAPHICS) else { return };
    if db != 0 {
        let paths = unsafe { collect_unloaded_ui_textures_from_db(db) };
        start_background_preload(paths);
    }
}

#[called_by_game]
unsafe extern "C" fn world_init_with_preload(idler: usize) {
    eu4_harmony_core_base::guarded("ui texture preload start", || {
        if idler != 0 && !reuse_recent_preload(true) {
            let paths = unsafe { collect_unloaded_ui_textures(idler) };
            start_background_preload(paths);
        }
    });
    unsafe { ORIG_WORLD_INIT.get()(idler) };
}

#[called_by_game]
unsafe extern "C" fn try_preload_hit(path_str_ptr: usize, ret_slot: usize, file_slot: usize, tmp_str: usize) -> usize {
    if !PRELOAD_NON_EMPTY.load(Ordering::Acquire) {
        return 0;
    }
    let mut hit_len = 0usize;
    eu4_harmony_core_base::guarded("ui texture preload hit", || {
        let raw_bytes = unsafe { game_string::text(path_str_ptr as *const u8) };
        let Ok(raw_str) = std::str::from_utf8(raw_bytes) else {
            return;
        };
        let key = normalize_key(raw_str);

        let entry = {
            let mut st = PRELOAD.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(created) = st.created_at {
                if created.elapsed() > CACHE_TTL {
                    if let Some(c) = st.cancel.take() {
                        c.store(true, Ordering::Release);
                    }
                    st.entries.clear();
                    st.total_bytes = 0;
                    st.created_at = None;
                    PRELOAD_NON_EMPTY.store(false, Ordering::Release);
                    return;
                }
            }
            let taken = st.entries.remove(&key);
            if let Some(ref t) = taken {
                st.total_bytes = st.total_bytes.saturating_sub(t.bytes.len());
                if st.entries.is_empty() {
                    PRELOAD_NON_EMPTY.store(false, Ordering::Release);
                }
            }
            taken
        };

        let Some(pre) = entry else {
            return;
        };
        let pre_len = pre.bytes.len();
        if pre_len == 0 || pre_len >= MAX_TEXTURE_FILE_BYTES {
            return;
        }

        let stored = PENDING_BYTES
            .try_with(|cell| {
                if let Ok(mut slot) = cell.try_borrow_mut() {
                    *slot = Some(pre.bytes);
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
        if stored {
            // Write resolved path into `local_208` (`[rsp + 0x40]`) so `0x16cc6e0`
            // sees the exact `.dds`/`.tga` extension.
            unsafe {
                STRING_ASSIGN_FN.get()(path_str_ptr, pre.resolved_path.as_ptr(), pre.resolved_path.len());
                // Clear return value slot (`[rsp + 0x78]`) and file handle (`[rbp - 0x40]`)
                // so `0x16c2dc6` skips `PHYSFS_close`.
                *(ret_slot as *mut usize) = 0;
                *(file_slot as *mut usize) = 0;
                // Initialize `local_180` (`[rbp - 0x38]`) as an empty SSO `std::string`
                // so `0x16c2df7` skips `operator delete`.
                *(tmp_str as *mut usize) = 0;
                *((tmp_str + 0x10) as *mut usize) = 0;
                *((tmp_str + 0x18) as *mut usize) = 0xf;
            }
            hit_len = pre_len;
        }
    });
    hit_len
}

#[called_by_game]
unsafe extern "C" fn consume_preloaded_bytes(dst: usize, len: u32) {
    eu4_harmony_core_base::guarded("ui texture preload copy", || {
        let _ = PENDING_BYTES.try_with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut() {
                if let Some(bytes) = slot.take() {
                    let n = (len as usize).min(bytes.len());
                    if dst != 0 && n > 0 {
                        unsafe {
                            std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst as *mut u8, n);
                        }
                    }
                }
            }
        });
    });
}

resume!(
    PRELOAD_CHECK_RESUME:
    PRELOAD_MISS_DONE_AT = LOAD_TEXTURE_MISS_DONE,
    PRELOAD_HIT_TARGET_AT = LOAD_TEXTURE_HIT_TARGET,
    FN_RESOLVE_PATH_AT = RESOLVE_TEXTURE_PATH
);
resume!(
    PRELOAD_READ_RESUME:
    PRELOAD_READ_DONE_AT = LOAD_TEXTURE_READ_DONE,
    FN_PHYSFS_READ_AT = PHYSFS_READ
);

#[unsafe(naked)]
extern "C" fn preload_check_stub() {
    std::arch::naked_asm!(
        call_rust!(
            "lea rcx, [rbp + 0x48]",
            "lea rdx, [rbp + 0x80]",
            "mov rax, [rbp]",
            "lea r8, [rax - 0x40]",
            "lea r9, [rax - 0x38]",
            call try_preload_hit -> rax,
        ),
        "test rax, rax",
        "jne 2f",
        "lea rcx, [rsp + 0x40]",
        "call qword ptr [rip + {resolve}]",
        "mov [rsp + 0x78], rsi",
        "jmp qword ptr [rip + {miss}]",
        "2:",
        "mov r14, rax",
        "jmp qword ptr [rip + {hit}]",
        try_preload_hit = sym try_preload_hit,
        resolve = sym FN_RESOLVE_PATH_AT,
        miss = sym PRELOAD_MISS_DONE_AT,
        hit = sym PRELOAD_HIT_TARGET_AT,
    );
}

#[unsafe(naked)]
extern "C" fn preload_read_stub() {
    std::arch::naked_asm!(
        "cmp qword ptr [rbp - 0x40], 0",
        "je 2f",
        "mov r9d, r14d",
        "mov r8d, 1",
        "mov rdx, r13",
        "mov rcx, [rbp - 0x40]",
        "mov rcx, [rcx]",
        "call qword ptr [rip + {physfs_read}]",
        "jmp qword ptr [rip + {done}]",
        "2:",
        call_rust!(
            "mov rcx, r13",
            "mov edx, r14d",
            call consume_preloaded_bytes,
        ),
        "jmp qword ptr [rip + {done}]",
        physfs_read = sym FN_PHYSFS_READ_AT,
        consume_preloaded_bytes = sym consume_preloaded_bytes,
        done = sym PRELOAD_READ_DONE_AT,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapse_slashes_preserves_utf8_and_stem_ignores_directory_dots() {
        assert_eq!(collapse_slashes(r"gfx\\接口//图标_é.DDS", false), "gfx/接口/图标_é.DDS");
        assert_eq!(normalize_key(r"/gfx\\接口//图标_é.DDS"), "gfx/接口/图标_é.dds");
        assert_eq!(stem_without_file_extension("gfx/interface/v1.37/icon"), None);
        assert_eq!(stem_without_file_extension("gfx/interface/v1.37/icon.png"), Some("gfx/interface/v1.37/icon"));
    }

    #[test]
    fn worker_gate_blocks_new_workers_waits_for_active_and_times_out() {
        let gate = WorkerGate::new();
        let lease = gate.try_enter().expect("active before shutdown");
        std::thread::scope(|s| {
            let releaser = s.spawn(move || {
                std::thread::sleep(Duration::from_millis(15));
                drop(lease);
            });
            assert!(gate.shutdown_and_wait(Duration::from_secs(1)));
            releaser.join().unwrap();
        });
        assert!(gate.try_enter().is_none());

        let stuck = WorkerGate::new();
        let _held = stuck.try_enter().unwrap();
        assert!(!stuck.shutdown_and_wait(Duration::from_millis(10)));
    }
}
