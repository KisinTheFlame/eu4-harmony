//! Every folder of PhysFS's search path answered from its listing, kept up to
//! date (docs/game/program/loading.md, L5).
//!
//! A lookup of a file checks the search path's entries in turn, and for a
//! folder PhysFS asks Windows about the path and about each folder on its
//! way, about 20 times a lookup at 29 µs each: 77% of a lookup's time
//! (docs/game/program/loading.md, "The databases with L4"). L2 answers only a path
//! missing from the game folder or the workshop's.
//!
//! Where PhysFS asks a folder and reads no more of the answer than whether
//! the path is there and whether it is a file, a folder or a link (the path's
//! check, and the lookup under `PHYSFS_exists` and `PHYSFS_getRealDir`), the
//! framework answers ASCII paths from the folder's listings: a file or a
//! folder, or PhysFS's "not found". A link, a non-ASCII path, a name Windows
//! would read otherwise than as written, and every other stat are left to the
//! game; non-ASCII entries in a listed folder are skipped, since Windows's
//! ordinal case folding maps none of them to ASCII.
//!
//! A listing is kept only while it holds. Each folder of the search path is
//! watched from before its first listing (`ReadDirectoryChangesW`) for names
//! made, removed or renamed below it, and the listings of the folders that
//! changed are let go of; when Windows cannot tell what changed, all the
//! folder's are. A file or folder the game makes or removes through PhysFS
//! lets go of its ancestor folders' listings before the call returns.
use super::folder::{lowered_relative, DirectoryCache, Kind};
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::hooks::Call;
use eu4_harmony_core_native::points::{Function, Point};
use eu4_harmony_core_native::speed_up::{self as speed, SpeedUp};
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, RwLock};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadDirectoryChangesW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_DIR_NAME,
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_INFORMATION, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Threading::CreateEventW;
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

/// The folder archive's table of functions; its stat (`root, path, &stat ->
/// found`), at `+0x68`.
const FOLDER_ARCHIVE: usize = 0x1c1d7a0;
const ARCHIVE_STAT: usize = 0x68;
const FOLDER_STAT: usize = 0x1a07080;
/// The path's check (`0x19fb700`) asks the entry (`r15`: its root at `+0`,
/// its archive at `+0x18`) about the path so far (`rsi`), into its stat at
/// `[rsp + 0x20]`, of which it reads the type (`+0x20`, 2 a link) and, when
/// not found, whether PhysFS's error is "not found".
const CHECK_ASKS: usize = 0x19fb7e5;
const CHECK_ASKED: usize = 0x19fb7f8;
/// The lookup (`0x19fad70`) asks the entry (`rbx`) about the path (`[rbp]`),
/// into its stat at `[rbp + 8]`, of which it reads nothing.
const FIND_ASKS: usize = 0x19fae6e;
const FIND_ASKED: usize = 0x19fae80;
const STAT_TYPE: usize = 0x20;
const TYPE_FILE: u32 = 0;
const TYPE_FOLDER: u32 = 1;
/// The game's writes through PhysFS: an open to write or append (`path,
/// appending`), a folder made and a file removed (`path`), each relative to
/// the write folder.
const OPEN_WRITE: usize = 0x19fa240;

/// Answered by the game's own stat as well, the answer is checked: whether
/// the path is there and, if it is, whether a file or a folder; the game's is
/// kept.
pub const SPEED_UP: SpeedUp = SpeedUp::new("listed-folders", "loading", points, true);

fn points() -> Vec<Point> {
    vec![
        Point::method(FOLDER_ARCHIVE, ARCHIVE_STAT, FOLDER_STAT, "the folder archive's stat"),
        Point::keep(FOLDER_STAT, "40 55 41 56 41 57 48 83 ec 40 48 8d 6c 24 30 48", "the folder archive's stat").recorded(GAME_STAT.slot()),
        Point::jump(
            CHECK_ASKS,
            "4d 8b 4f 18 4c 8d 44 24 20 49 8b 0f 48 8b d6 41 ff 51 68",
            "PhysFS's path check asks an entry",
            check_asks_stub as *const () as usize,
            &CHECK_RESUME,
        )
        .uses(&[ARCHIVE_STAT]),
        Point::keep(CHECK_ASKED, "8b e8 85 c0 74 1c 83 7c 24 40 02", "PhysFS's path check reads the type").uses(&[2]),
        Point::jump(
            FIND_ASKS,
            "48 8b 43 18 4c 8d 45 08 48 8b 55 00 48 8b 0b ff 50 68",
            "PhysFS's lookup asks an entry",
            find_asks_stub as *const () as usize,
            &FIND_RESUME,
        )
        .uses(&[ARCHIVE_STAT]),
        Point::keep(FIND_ASKED, "85 c0 75 06", "PhysFS's lookup reads whether found"),
        Point::observe(OPEN_WRITE, "40 55 41 56 41 57 48 83 ec 30 48 8d 6c 24 20 48", "PhysFS opens to write", 2, None, Some(written)),
        Point::observe(c"PHYSFS_mkdir", "40 55 41 54 41 55 41 56 41 57 48 83 ec 60 48 8d", "PhysFS makes a folder", 1, None, Some(written)),
        Point::observe(c"PHYSFS_delete", "40 55 48 83 ec 30 48 8d 6c 24 20 48 89 5d 20 48", "PhysFS removes a file", 1, None, Some(written)),
        Point::observe(
            eu4_harmony_core_native::objects::campaign::functions::MOVE_FILE,
            eu4_harmony_core_native::objects::campaign::functions::MOVE_FILE_BYTES,
            "listed-folders: file move",
            2,
            None,
            Some(moved),
        ),
        Point::keep(c"PHYSFS_getWriteDir", "40 53 48 83 ec 20 48 8b 0d db 1a 94 00 33 db e8", "PhysFS's write folder").recorded(WRITE_DIR.slot()),
    ]
}

type Stat = extern "C" fn(*const c_char, *const c_char, *mut u8) -> i32;
static GAME_STAT: Function<Stat> = Function::new();
type WriteDir = extern "C" fn() -> *const c_char;
static WRITE_DIR: Function<WriteDir> = Function::new();

resume!(CHECK_RESUME: CHECK_ASKED_AT = CHECK_ASKED);
resume!(FIND_RESUME: FIND_ASKED_AT = FIND_ASKED);

/// Not the listings' to answer: the game's stat answers.
const LEFT: i32 = -1;

/// Watched roots keyed by normalized path so remounts reuse existing watches
/// instead of spawning duplicate threads, plus a pointer fast-path storing the
/// path string alongside the result so address reuse cannot poison new roots.
#[derive(Default)]
struct RootTable {
    by_ptr: HashMap<usize, (String, Option<Arc<DirectoryCache>>)>,
    by_path: HashMap<String, Option<Arc<DirectoryCache>>>,
}

static ROOTS: RwLock<Option<RootTable>> = RwLock::new(None);
/// Serializes first-time watcher setup outside `ROOTS.write()` so a watcher
/// thread failing and calling `forget()` (`ROOTS.write()`) can never deadlock
/// against a caller waiting for a new watcher thread to arm.
static WATCH_INIT: Mutex<()> = Mutex::new(());
/// Cap on simultaneous permanent directory watcher threads; any additional
/// search-path folders fall back cleanly to the game's `stat`.
const MAX_WATCHED_ROOTS: usize = 64;
static WATCHED_ROOTS: AtomicUsize = AtomicUsize::new(0);

fn root(name: *const c_char) -> Option<Arc<DirectoryCache>> {
    let cstr = unsafe { CStr::from_ptr(name) };
    let path = match cstr.to_str() {
        Ok(s) => s,
        Err(_) => {
            log_once!("listed-folders: non-UTF-8 root {:?} left to the game's stat", cstr.to_string_lossy());
            return None;
        }
    };
    if let Some((cached_path, found)) = ROOTS.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|t| t.by_ptr.get(&(name as usize))) {
        if cached_path == path {
            return found.clone();
        }
    }
    let key = path.to_ascii_lowercase();
    let _init_guard = WATCH_INIT.lock().unwrap_or_else(|e| e.into_inner());
    {
        let mut table = ROOTS.write().unwrap_or_else(|e| e.into_inner());
        let table = table.get_or_insert_with(RootTable::default);
        if let Some((cached_path, found)) = table.by_ptr.get(&(name as usize)) {
            if cached_path == path {
                return found.clone();
            }
        }
        if let Some(existing) = table.by_path.get(&key).cloned() {
            table.by_ptr.insert(name as usize, (path.to_owned(), existing.clone()));
            return existing;
        }
    }
    // Start the watcher without holding `ROOTS.write()` so an existing watcher
    // thread entering `forget()` cannot AB-BA deadlock against the ready wait.
    // A shared `dead` flag closes the publication TOCTOU window where the new
    // watcher fails and calls `forget()` before `ROOTS.write()` inserts `made`.
    let dead = Arc::new(AtomicBool::new(false));
    let made = (path.ends_with('\\') && path.is_ascii()).then(|| Arc::new(DirectoryCache::new(path)));
    let made = made.filter(|root| watch(root.clone(), dead.clone()));
    let mut table = ROOTS.write().unwrap_or_else(|e| e.into_inner());
    let table = table.get_or_insert_with(RootTable::default);
    let made = made.filter(|_| !dead.load(Ordering::Acquire));
    if made.is_none() {
        log!("listed-folders: {path:?} left to the game's stat");
    }
    table.by_path.insert(key, made.clone());
    table.by_ptr.insert(name as usize, (path.to_owned(), made.clone()));
    made
}

/// The path in lower case into `out`, if the listings can answer for it:
/// ASCII, `/`-separated names Windows reads as they are written.
fn lowered<'a>(path: &[u8], out: &'a mut [u8; 512]) -> Option<&'a str> {
    lowered_relative(path, false, out)
}

/// Watches `root` for names made, removed or renamed below it, from before
/// this returns; false if Windows will not or the watcher limit is reached.
///
/// The watcher thread itself arms the first `ReadDirectoryChangesW` so pending
/// overlapped I/O belongs to that long-lived thread (never canceled when a
/// short-lived pool or loading thread exits) and never leaks a pending kernel
/// buffer if thread creation fails.
fn watch(root: Arc<DirectoryCache>, dead: Arc<AtomicBool>) -> bool {
    struct Watch {
        folder: HANDLE,
        overlapped: OVERLAPPED,
        pending: bool,
        /// 8 KiB buffer; overflow returns `bytes == 0` and safely invalidates
        /// all cached listings for this root.
        buffer: [u32; 2048],
    }
    impl Drop for Watch {
        fn drop(&mut self) {
            if self.pending && !self.folder.is_null() && self.folder != INVALID_HANDLE_VALUE {
                unsafe {
                    CancelIoEx(self.folder, &self.overlapped);
                    let mut bytes = 0;
                    let _ = GetOverlappedResult(self.folder, &self.overlapped, &mut bytes, 1);
                }
                self.pending = false;
            }
            if !self.folder.is_null() && self.folder != INVALID_HANDLE_VALUE {
                unsafe { CloseHandle(self.folder) };
            }
            if !self.overlapped.hEvent.is_null() {
                unsafe { CloseHandle(self.overlapped.hEvent) };
            }
        }
    }
    struct SlotGuard;
    impl Drop for SlotGuard {
        fn drop(&mut self) {
            WATCHED_ROOTS.fetch_sub(1, Ordering::Relaxed);
        }
    }
    let prev = WATCHED_ROOTS.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| (n < MAX_WATCHED_ROOTS).then_some(n + 1));
    if prev.is_err() {
        log_once!("listed-folders: reached watcher limit ({MAX_WATCHED_ROOTS}); remaining roots left to the game's stat");
        return false;
    }
    let slot = SlotGuard;

    let wide: Vec<u16> = root.path().encode_utf16().chain([0]).collect();
    let folder = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_LIST_DIRECTORY,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
            std::ptr::null_mut(),
        )
    };
    if folder == INVALID_HANDLE_VALUE {
        return false;
    }
    let mut watch = Box::new(Watch { folder, overlapped: unsafe { std::mem::zeroed() }, pending: false, buffer: [0; 2048] });
    // Manual-reset event (`bManualReset = 1`) as required by Win32 OVERLAPPED
    // / GetOverlappedResult.
    watch.overlapped.hEvent = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    if watch.overlapped.hEvent.is_null() {
        return false;
    }
    let watch = SendWatch(watch);
    let (ready_tx, ready_rx) = mpsc::sync_channel::<bool>(1);
    let spawned = std::thread::Builder::new().name("harmony-dir-watch".into()).spawn(move || {
        let _slot = slot;
        let mut w = watch.into_inner();
        let ask = |w: &mut Watch| {
            let ok = unsafe {
                ReadDirectoryChangesW(
                    w.folder,
                    w.buffer.as_mut_ptr() as *mut c_void,
                    std::mem::size_of_val(&w.buffer) as u32,
                    1,
                    FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME,
                    std::ptr::null_mut(),
                    &mut w.overlapped,
                    None,
                ) != 0
            };
            w.pending = ok;
            ok
        };
        let armed = ask(&mut w);
        let _ = ready_tx.send(armed);
        if !armed {
            dead.store(true, Ordering::Release);
            return;
        }
        loop {
            let mut bytes = 0;
            if unsafe { GetOverlappedResult(w.folder, &w.overlapped, &mut bytes, 1) } == 0 {
                root.invalidate_all();
                log!("listed-folders: watching {:?} failed; left to the game's stat from now", root.path());
                dead.store(true, Ordering::Release);
                forget(&root);
                return;
            }
            w.pending = false;
            if bytes == 0 {
                root.invalidate_all();
            } else if let Some(paths) = changes(&w.buffer, bytes as usize) {
                for path in paths {
                    match lowered_relative(path.as_bytes(), true, &mut [0; 512]) {
                        Some(lower) => root.invalidate_path(lower),
                        None => root.invalidate_all(),
                    }
                }
            } else {
                root.invalidate_all();
            }
            if !ask(&mut w) {
                root.invalidate_all();
                log!("listed-folders: re-arming watch on {:?} failed ({}); left to the game's stat from now", root.path(), std::io::Error::last_os_error());
                dead.store(true, Ordering::Release);
                forget(&root);
                return;
            }
        }
    });
    match spawned {
        Ok(_) => ready_rx.recv().unwrap_or(false),
        Err(e) => {
            log!("listed-folders: cannot spawn watcher thread: {e}; left to the game's stat");
            false
        }
    }
}

struct SendWatch<T>(Box<T>);
// The watch's handles and buffer are its thread's alone once it starts.
unsafe impl<T> Send for SendWatch<T> {}

impl<T> SendWatch<T> {
    /// Taken whole, so that a closure moves the watch and not its box alone.
    fn into_inner(self) -> Box<T> {
        self.0
    }
}

/// A root no longer watched: its paths go to the game's stat.
fn forget(root: &Arc<DirectoryCache>) {
    if let Some(table) = ROOTS.write().unwrap_or_else(|e| e.into_inner()).as_mut() {
        for (_, slot) in table.by_ptr.values_mut() {
            if slot.as_ref().is_some_and(|r| Arc::ptr_eq(r, root)) {
                *slot = None;
            }
        }
        for slot in table.by_path.values_mut() {
            if slot.as_ref().is_some_and(|r| Arc::ptr_eq(r, root)) {
                *slot = None;
            }
        }
    }
}

/// The paths a buffer of `FILE_NOTIFY_INFORMATION` names, from the folder;
/// `None` when a record is truncated or malformed so callers invalidate the
/// whole root instead of reading out of bounds.
///
/// Uses `offset_of!(FILE_NOTIFY_INFORMATION, FileName)` (12 bytes) rather than
/// `size_of::<FILE_NOTIFY_INFORMATION>()` (16 bytes) so a valid 1-character
/// trailing filename (`12 + 2 = 14` bytes) is accepted without false rejection.
fn changes(buffer: &[u32], bytes: usize) -> Option<Vec<String>> {
    if bytes > std::mem::size_of_val(buffer) {
        return None;
    }
    const HEADER: usize = std::mem::offset_of!(FILE_NOTIFY_INFORMATION, FileName);
    const _: () = assert!(HEADER == 12);
    let mut paths = Vec::new();
    let mut at = 0usize;
    while at < bytes {
        if !at.is_multiple_of(4) || at.checked_add(HEADER).is_none_or(|end| end > bytes) {
            return None;
        }
        let word = at / 4;
        let next = buffer[word] as usize;
        let name_bytes = buffer[word + 2] as usize;
        if !name_bytes.is_multiple_of(2) {
            return None;
        }
        let entry_end = at.checked_add(HEADER)?.checked_add(name_bytes)?;
        if entry_end > bytes {
            return None;
        }
        let name_ptr = unsafe { buffer.as_ptr().add(word + HEADER / 4).cast::<u16>() };
        let name = unsafe { std::slice::from_raw_parts(name_ptr, name_bytes / 2) };
        paths.push(String::from_utf16_lossy(name));
        if next == 0 {
            break;
        }
        if !next.is_multiple_of(4) || next < HEADER.checked_add(name_bytes)? {
            return None;
        }
        at = at.checked_add(next)?;
        if at >= bytes {
            return None;
        }
    }
    Some(paths)
}

fn invalidate_relative(path: *const c_char) {
    if WRITE_DIR.address() == 0 {
        return;
    }
    let dir = WRITE_DIR.get()();
    if path.is_null() || dir.is_null() {
        return;
    }
    let dir = unsafe { CStr::from_ptr(dir) }.to_string_lossy();
    let path = unsafe { CStr::from_ptr(path) }.to_string_lossy();
    let caches: Vec<Arc<DirectoryCache>> = {
        let guard = ROOTS.read().unwrap_or_else(|e| e.into_inner());
        let Some(table) = guard.as_ref() else { return };
        table.by_path.values().flatten().cloned().collect()
    };
    DirectoryCache::invalidate_written(caches.iter().map(Arc::as_ref), &dir, &path);
}

/// After the game made or removed something through PhysFS: the listings of
/// the path's ancestor folders are let go of.
fn written(call: &mut Call) {
    invalidate_relative(call.arg(0) as *const c_char);
}

/// Called after the game's file move (`0x1715bb0`) renames `from` to `to`
/// inside the write folder via `_wrename` (bypassing PhysFS's own write hooks),
/// closing the race window before `ReadDirectoryChangesW` fires.
fn moved(call: &mut Call) {
    if call.result_as::<u8>().unwrap_or(0) != 0 {
        invalidate_relative(call.arg(0) as *const c_char);
        invalidate_relative(call.arg(1) as *const c_char);
    }
}

/// Answers PhysFS's question to an entry of the search path, if it is a
/// folder and its listings can: 1 found, its type in `stat`; 0 not, with
/// PhysFS's "not found"; [`LEFT`] for the game's stat to answer.
#[called_by_game]
extern "C" fn ask(archive: usize, name: *const c_char, path: *const c_char, stat: *mut u8) -> i32 {
    let m = eu4_harmony_core_native::hooked_memory();
    if archive != m.base + FOLDER_ARCHIVE || name.is_null() || path.is_null() {
        return LEFT;
    }
    let Some(root) = root(name) else { return LEFT };
    let mut buffer = [0; 512];
    let Some(lower) = lowered(unsafe { CStr::from_ptr(path) }.to_bytes(), &mut buffer) else { return LEFT };
    let kind = match root.kind(lower) {
        Ok(Some(Kind::Other)) | Err(()) => return LEFT,
        Ok(kind) => kind,
    };
    if speed::checked(&SPEED_UP) {
        let game = GAME_STAT.get()(name, path, stat);
        let game_kind = (game != 0).then(|| unsafe { (stat.add(STAT_TYPE) as *const u32).read_unaligned() });
        let ours = kind.map(|k| if k == Kind::Folder { TYPE_FOLDER } else { TYPE_FILE });
        speed::compared(&SPEED_UP, game_kind == ours, || {
            format!("{}{} is {game_kind:?} to the game's stat, {ours:?} to the listings", root.path(), unsafe { CStr::from_ptr(path) }.to_string_lossy())
        });
        return game;
    }
    match kind {
        Some(kind) => {
            unsafe { (stat.add(STAT_TYPE) as *mut u32).write_unaligned(if kind == Kind::Folder { TYPE_FOLDER } else { TYPE_FILE }) };
            1
        }
        None => {
            eu4_harmony_core_native::physfs::set_not_found(&m);
            0
        }
    }
}

/// Replaces the path check's question: answered from the listings, or by the
/// entry's archive as before.
#[unsafe(naked)]
extern "C" fn check_asks_stub() {
    std::arch::naked_asm!(
        "mov r9, [r15 + 0x18]",
        "lea r8, [rsp + 0x20]",
        "mov rcx, [r15]",
        "mov rdx, rsi",
        call_rust!("mov r10, rcx", "mov rcx, r9", "mov r9, r8", "mov r8, rdx", "mov rdx, r10", call ask -> eax),
        "cmp eax, -1",
        "jne 2f",
        "call qword ptr [r9 + 0x68]",
        "2:",
        "jmp qword ptr [rip + {asked}]",
        ask = sym ask,
        asked = sym CHECK_ASKED_AT,
    );
}

/// Replaces the lookup's question the same way.
#[unsafe(naked)]
extern "C" fn find_asks_stub() {
    std::arch::naked_asm!(
        "mov rax, [rbx + 0x18]",
        "lea r8, [rbp + 8]",
        "mov rdx, [rbp]",
        "mov rcx, [rbx]",
        call_rust!("mov r10, rcx", "mov rcx, rax", "mov r9, r8", "mov r8, rdx", "mov rdx, r10", call ask -> eax),
        "cmp eax, -1",
        "jne 2f",
        "mov rax, [rbx + 0x18]",
        "call qword ptr [rax + 0x68]",
        "2:",
        "jmp qword ptr [rip + {asked}]",
        ask = sym ask,
        asked = sym FIND_ASKED_AT,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root_at(dir: &std::path::Path) -> DirectoryCache {
        DirectoryCache::new(&dir.to_string_lossy())
    }

    #[test]
    fn a_path_is_answered_from_the_listings_of_its_folders() {
        let dir = std::env::temp_dir().join(format!("eu4-harmony-listed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("gfx").join("Interface")).unwrap();
        std::fs::write(dir.join("gfx").join("Interface").join("Icon.dds"), b"x").unwrap();
        std::fs::write(dir.join("1.310\u{66f4}\u{65b0}\u{5185}\u{5bb9}.txt"), b"x").unwrap();
        std::fs::create_dir_all(dir.join("\u{7d20}\u{6750}")).unwrap();
        let root = root_at(&dir);
        let mut buffer = [0; 512];
        let mut ask = |path: &str| root.kind(lowered(path.as_bytes(), &mut buffer).unwrap());
        assert_eq!(ask("gfx/interface/icon.dds"), Ok(Some(Kind::File)));
        assert_eq!(ask("GFX/Interface/ICON.DDS"), Ok(Some(Kind::File)));
        assert_eq!(ask("gfx"), Ok(Some(Kind::Folder)));
        assert_eq!(ask("gfx/interface"), Ok(Some(Kind::Folder)));
        assert_eq!(ask("gfx/interface/other.dds"), Ok(None));
        assert_eq!(ask("gfx/missing/icon.dds"), Ok(None));
        assert_eq!(ask("missing/icon.dds"), Ok(None));
        // A file where a folder would be.
        assert_eq!(ask("gfx/interface/icon.dds/more"), Ok(None));
        // Non-ASCII paths stay with the game's stat.
        assert_eq!(lowered("1.310\u{66f4}\u{65b0}\u{5185}\u{5bb9}.txt".as_bytes(), &mut buffer), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_change_lets_go_of_its_folder_and_what_was_below_it() {
        let dir = std::env::temp_dir().join(format!("eu4-harmony-listed-change-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a").join("b")).unwrap();
        let root = root_at(&dir);
        assert_eq!(root.kind("a/b/c.txt"), Ok(None));
        std::fs::write(dir.join("a").join("b").join("c.txt"), b"x").unwrap();
        // Kept until told.
        assert_eq!(root.kind("a/b/c.txt"), Ok(None));
        root.invalidate_path("a/b/c.txt");
        assert_eq!(root.kind("a/b/c.txt"), Ok(Some(Kind::File)));
        std::fs::remove_dir_all(dir.join("a").join("b")).unwrap();
        root.invalidate_path("a/b");
        assert_eq!(root.kind("a/b/c.txt"), Ok(None));
        assert_eq!(root.kind("a/b"), Ok(None));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nested_mkdir_invalidates_cached_ancestor_listings() {
        let dir = std::env::temp_dir().join(format!("eu4-harmony-listed-mkdir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let root = root_at(&dir);
        // Populate the root listing before the nested directory exists, as
        // `PHYSFS_mkdir`'s own path check does on a fresh user folder.
        assert_eq!(root.kind("shadercache/dx9/vs_3_0/test.scache"), Ok(None));

        std::fs::create_dir_all(dir.join("shadercache").join("dx9").join("vs_3_0")).unwrap();
        let write_dir = dir.to_string_lossy();
        DirectoryCache::invalidate_written([&root], &write_dir, "shadercache/dx9/vs_3_0");
        assert_eq!(root.kind("shadercache"), Ok(Some(Kind::Folder)));
        assert_eq!(root.kind("shadercache/dx9"), Ok(Some(Kind::Folder)));
        assert_eq!(root.kind("shadercache/dx9/vs_3_0"), Ok(Some(Kind::Folder)));

        // Repeated separators normalize to the same ancestor chain.
        assert_eq!(root.kind("nested/sub/leaf"), Ok(None));
        std::fs::create_dir_all(dir.join("nested").join("sub").join("leaf")).unwrap();
        DirectoryCache::invalidate_written([&root], &write_dir, "nested//sub/leaf");
        assert_eq!(root.kind("nested"), Ok(Some(Kind::Folder)));
        assert_eq!(root.kind("nested/sub/leaf"), Ok(Some(Kind::Folder)));

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn names_windows_reads_otherwise_are_not_the_listings_to_answer() {
        let mut buffer = [0; 512];
        for path in ["gfx/../gfx/x", "gfx//x", "gfx/ICON~1.DDS", "gfx/x.", "gfx/x ", "c:/x", "gfx\\x", "gfx/\u{e9}"] {
            assert_eq!(lowered(path.as_bytes(), &mut buffer), None, "{path}");
        }
        assert_eq!(lowered(b"Gfx/Interface/X.dds", &mut buffer), Some("gfx/interface/x.dds"));
    }

    #[test]
    fn a_folder_watched_tells_of_a_file_made_in_it() {
        let dir = std::env::temp_dir().join(format!("eu4-harmony-listed-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("logs")).unwrap();
        let root = Arc::new(root_at(&dir));
        let dead = Arc::new(AtomicBool::new(false));
        assert!(watch(root.clone(), dead.clone()));
        assert!(!dead.load(Ordering::Acquire));
        assert_eq!(root.kind("logs/game.log"), Ok(None));
        std::fs::write(dir.join("logs").join("game.log"), b"x").unwrap();
        let start = std::time::Instant::now();
        while root.kind("logs/game.log") != Ok(Some(Kind::File)) {
            assert!(start.elapsed() < std::time::Duration::from_secs(5), "never told");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    #[test]
    fn changes_parses_single_char_and_multi_entries_and_rejects_malformed_records() {
        let write_entry = |buf: &mut [u32], at: usize, next: u32, name: &str| {
            let utf16: Vec<u16> = name.encode_utf16().collect();
            let raw = unsafe { std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), std::mem::size_of_val(buf)) };
            raw[at..at + 4].copy_from_slice(&next.to_le_bytes());
            raw[at + 4..at + 8].copy_from_slice(&1u32.to_le_bytes());
            raw[at + 8..at + 12].copy_from_slice(&((utf16.len() * 2) as u32).to_le_bytes());
            for (i, ch) in utf16.iter().enumerate() {
                raw[at + 12 + i * 2..at + 14 + i * 2].copy_from_slice(&ch.to_le_bytes());
            }
        };

        // Single-character trailing filename is 12 + 2 = 14 bytes (< 16-byte struct size).
        let mut single = [0u32; 8];
        write_entry(&mut single, 0, 0, "a");
        assert_eq!(changes(&single, 14), Some(vec!["a".to_string()]));

        // Multi-entry buffer.
        let mut buf = [0u32; 32];
        write_entry(&mut buf, 0, 24, "a.txt");
        write_entry(&mut buf, 24, 0, "b/c.txt");
        assert_eq!(changes(&buf, 24 + 12 + 14), Some(vec!["a.txt".to_string(), "b/c.txt".to_string()]));

        // Bytes exceeding buffer size or truncating FileNameLength are rejected.
        assert_eq!(changes(&buf, std::mem::size_of_val(&buf) + 4), None);
        assert_eq!(changes(&buf, 16), None);

        // Odd FileNameLength is rejected.
        let mut odd = [0u32; 16];
        write_entry(&mut odd, 0, 0, "ab");
        odd[2] = 3;
        assert_eq!(changes(&odd, 24), None);

        // NextEntryOffset smaller than entry length or past `bytes` is rejected.
        let mut bad_next = [0u32; 16];
        write_entry(&mut bad_next, 0, 12, "ab");
        assert_eq!(changes(&bad_next, 32), None);
        write_entry(&mut bad_next, 0, 64, "a");
        assert_eq!(changes(&bad_next, 32), None);
    }
}
