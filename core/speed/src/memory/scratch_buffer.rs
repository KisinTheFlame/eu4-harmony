//! Reserve `CApplication`'s 140 MiB scratch buffer (`0x14c02b0`: 50 MiB at `+0x330`
//! and 90 MiB at `+0x338`) with `VirtualAlloc(MEM_RESERVE)` instead of committing
//! and zero-filling 140 MiB permanently at startup, and commit/decommit the
//! contiguous 140 MiB block on demand around its scoped callers.
//!
//! In vanilla, `CApplication::Init` (`0x14c02b0`) allocates a single contiguous
//! `0x8c00000`-byte (140 MiB) block via `operator new`, zeroes it with `memset`,
//! stores the base in `[app+0x340]`, and exposes two nominal sub-buffers:
//! - `[app+0x330]` (offset `0`, nominally 50 MiB, `0x3200000`): handed to
//!   `CTextureHandler+0x68` in `CGraphics::Init` (`0x14d9a20`) and borrowed
//!   inside 15 scoped functions. `CTextureHandler::LoadTexture` (`0x16c2980`)
//!   already falls back cleanly to exact-sized `new`/`delete` when `+0x68 == 0`,
//!   so skipping the assignment at `0x14daaf9` decouples texture loading from
//!   `+0x330`. `CTextureHandler::ReloadTexture` (`0x16c4220`) reads `[rdi+0x68]`
//!   without a null check and may retain zero-copy pointers into that buffer
//!   through D3D9 texture upload (`0x16c45d4`), so `0x16c4220` is observed in
//!   `SMALL_CALLERS` for its full duration and `0x16c43bb` supplies the
//!   committed base into `r14`.
//! - `[app+0x338]` (offset `50 MiB`, 90 MiB, `0x5a00000`): borrowed by 3
//!   functions (`0x5cd120`, `0x5ce5f0`, `0x812b10`).
//!
//! Large-map mods can write past the nominal 50 MiB split into the contiguous
//! trailing 90 MiB (for example `0x12eebf0` writes `width * height * 4` bytes
//! from `[app+0x330]`, which is 62.5 MiB on a `6400 x 2560` map), which succeeds
//! in vanilla because the entire 140 MiB allocation is committed together.
//! Therefore a single reference-counted commit guard covers all 140 MiB
//! (`0 -> 1` calls `VirtualAlloc(MEM_COMMIT, PAGE_READWRITE)` over `TOTAL_SIZE`,
//! `1 -> 0` calls `VirtualFree(MEM_DECOMMIT)` over `TOTAL_SIZE`), preserving
//! vanilla's contiguous-buffer semantics while still saving the full 140 MiB
//! whenever no scratch caller is active. `~CApplication` (`0x14c0010`) releases
//! the reserved region with `VirtualFree(MEM_RELEASE)` and zeroes `[app+0x340]`
//! so the native destructor never passes it to `operator delete`.
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::hooks::Call;
use eu4_harmony_core_native::points::Point;
use eu4_harmony_core_native::speed_up::SpeedUp;
use std::ffi::c_void;
use std::sync::Mutex;
use windows_sys::Win32::System::Memory::{VirtualAlloc, VirtualFree, MEM_COMMIT, MEM_DECOMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_NOACCESS, PAGE_READWRITE};

const SMALL_SIZE: usize = 0x320_0000; // 50 MiB (`+0x330`)
const LARGE_SIZE: usize = 0x5a0_0000; // 90 MiB (`+0x338`)
const TOTAL_SIZE: usize = SMALL_SIZE + LARGE_SIZE; // 140 MiB (`+0x340`)

const APP_SMALL_OFFSET: usize = 0x330;
const APP_LARGE_OFFSET: usize = 0x338;
const APP_BASE_OFFSET: usize = 0x340;

/// Inside `CApplication::Init` (`0x14c02b0`): replaces `operator new(0x8c00000)`
/// + `memset(0, 0x8c00000)` with `VirtualAlloc(MEM_RESERVE)`.
const APP_INIT_ALLOC: usize = 0x14c02e3;
const APP_INIT_AFTER: usize = 0x14c0300;
/// `CApplication::~CApplication` (`0x14c0010`): releases reserved region before
/// `[rbx+0x340]` reaches `operator delete`.
const APP_DTOR: usize = 0x14c0010;
/// Inside `CGraphics::Init` (`0x14d9a20`): `je 0x14dab14` (`74 19`) rewritten
/// to `jmp 0x14dab14` (`eb 19`) so `CTextureHandler+0x68` stays null.
const GRAPHICS_TEXBUF_JE: usize = 0x14daaf9;

/// Inside `CTextureHandler::ReloadTexture` (`0x16c4220`, whose full lifetime is
/// guarded via `SMALL_CALLERS` because decoded images may keep zero-copy
/// pointers into the buffer through D3D9 upload at `0x16c45d4`): loads the
/// committed 50 MiB base into `r14` right before `PHYSFS_read`, bailing out to
/// `0x16c44b1` if the 50 MiB commit failed.
const RELOAD_TEXTURE_CHECK: usize = 0x16c43ab;
const RELOAD_TEXTURE_BUF: usize = 0x16c43bb;
const RELOAD_TEXTURE_AFTER_BUF: usize = 0x16c43c7;
const RELOAD_TEXTURE_BAILOUT: usize = 0x16c44b1;

/// Inside `0x10b6c50` (minimap redraw, whose entry is jump-hooked by
/// `render::drawing::deferred`): acquires 50 MiB at `+0x330` load and releases
/// right after both texture-upload paths converge (`0x10b7ea7`, immediately
/// after `deferred.rs`'s `0x10b7ea0` resume target).
const MINIMAP_ACQUIRE: usize = 0x10b6fa6;
const MINIMAP_AFTER_ACQUIRE: usize = 0x10b6fb4;
const MINIMAP_RELEASE: usize = 0x10b7ea7;
const MINIMAP_AFTER_RELEASE: usize = 0x10b7eae;

/// Inside `0xd7aad0` (file transfer add, whose entry is replaced by
/// `speed::loading::transfer`): acquires 50 MiB at `+0x330` load and releases
/// right after the temporary zip builder finishes.
const TRANSFER_ACQUIRE: usize = 0xd7ad6a;
const TRANSFER_AFTER_ACQUIRE: usize = 0xd7ad78;
const TRANSFER_RELEASE: usize = 0xd7afbf;
const TRANSFER_AFTER_RELEASE: usize = 0xd7afce;

resume!(APP_INIT_RESUME: APP_INIT_AFTER_AT = APP_INIT_AFTER);
resume!(
    RELOAD_TEXTURE_BUF_RESUME:
    RELOAD_TEXTURE_AFTER_BUF_AT = RELOAD_TEXTURE_AFTER_BUF,
    RELOAD_TEXTURE_BAILOUT_AT = RELOAD_TEXTURE_BAILOUT
);
resume!(MINIMAP_ACQUIRE_RESUME: MINIMAP_AFTER_ACQUIRE_AT = MINIMAP_AFTER_ACQUIRE);
resume!(MINIMAP_RELEASE_RESUME: MINIMAP_AFTER_RELEASE_AT = MINIMAP_AFTER_RELEASE);
resume!(TRANSFER_ACQUIRE_RESUME: TRANSFER_AFTER_ACQUIRE_AT = TRANSFER_AFTER_ACQUIRE);
resume!(TRANSFER_RELEASE_RESUME: TRANSFER_AFTER_RELEASE_AT = TRANSFER_AFTER_RELEASE);

struct ObservedCaller {
    rva: usize,
    bytes: &'static str,
    argc: u32,
    what: &'static str,
}

/// All 3 callers of `[app + 0x338]` (90 MiB).
#[rustfmt::skip]
const LARGE_CALLERS: [ObservedCaller; 3] = [
    ObservedCaller { rva: 0x5cd120, bytes: "48 89 5c 24 08 48 89 74 24 10 55 57 41 54 41 56 41 57", argc: 5, what: "read compressed save uses 90 MiB scratch" },
    ObservedCaller { rva: 0x5ce5f0, bytes: "48 89 4c 24 08 53 56 57 41 54 41 55 41 56 41 57", argc: 1, what: "write compressed save uses 90 MiB scratch" },
    ObservedCaller { rva: 0x812b10, bytes: "48 89 5c 24 08 55 56 57 41 56 41 57 48 8d 6c 24 b0", argc: 3, what: "F10 map screenshot uses 90 MiB scratch" },
];

/// The 14 entry-observed callers of `[app + 0x330]` (50 MiB), including
/// `CTextureHandler::ReloadTexture` (`0x16c4220`); the remaining two
/// (`0x10b6c50` and `0xd7aad0`) use interior jump guards above to avoid entry
/// collisions with `deferred.rs` and `transfer.rs`.
#[rustfmt::skip]
const SMALL_CALLERS: [ObservedCaller; 14] = [
    ObservedCaller { rva: 0x5c58c0, bytes: "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", argc: 2, what: "cloud save upload uses 50 MiB scratch" },
    ObservedCaller { rva: 0x87b9e0, bytes: "48 8b c4 88 50 10 48 89 48 08 55 53 56 57 41 54", argc: 2, what: "INIT_MAP_LOGIC uses 50 MiB scratch" },
    ObservedCaller { rva: 0x89ed90, bytes: "48 8b c4 44 89 48 20 44 89 40 18 48 89 50 10 48 89 48 08", argc: 8, what: "map terrain generation uses 50 MiB scratch" },
    ObservedCaller { rva: 0x8a0a70, bytes: "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 48 89 4c 24 08", argc: 5, what: "map generator pass uses 50 MiB scratch" },
    ObservedCaller { rva: 0xd81c50, bytes: "40 53 41 56 48 83 ec 28 48 83 7a 18 10 4c 8b f1", argc: 2, what: "file copy helper uses 50 MiB scratch" },
    ObservedCaller { rva: 0xd84b80, bytes: "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 4c 89 4c 24 20", argc: 5, what: "save load decompression uses 50 MiB scratch" },
    ObservedCaller { rva: 0x10b2b70, bytes: "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", argc: 2, what: "flag atlas load uses 50 MiB scratch" },
    ObservedCaller { rva: 0x10d9aa0, bytes: "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57", argc: 1, what: "frontend F10 screenshot uses 50 MiB scratch" },
    ObservedCaller { rva: 0x1115350, bytes: "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57", argc: 1, what: "gamesetup transfer receive uses 50 MiB scratch" },
    ObservedCaller { rva: 0x11c0930, bytes: "48 89 5c 24 20 44 88 44 24 18 48 89 4c 24 08 55 56 57", argc: 4, what: "save description parser uses 50 MiB scratch" },
    ObservedCaller { rva: 0x12eebf0, bytes: "48 89 54 24 10 48 89 4c 24 08 55 53 56 57 41 54", argc: 2, what: "map terrain texture build uses 50 MiB scratch" },
    ObservedCaller { rva: 0x1301190, bytes: "48 89 5c 24 20 48 89 4c 24 08 55 56 57 41 54 41 55", argc: 3, what: "map texture builder 2 uses 50 MiB scratch" },
    ObservedCaller { rva: 0x1301330, bytes: "48 89 54 24 10 48 89 4c 24 08 55 53 56 57 41 54", argc: 3, what: "map texture builder 3 uses 50 MiB scratch" },
    ObservedCaller { rva: 0x16c4220, bytes: "48 89 5c 24 08 48 89 74 24 10 44 88 4c 24 20 55 57", argc: 6, what: "CTextureHandler::ReloadTexture uses 50 MiB scratch" },
];

pub const SPEED_UP: SpeedUp = SpeedUp::new("scratch-buffer", "memory", points, false);

fn points() -> Vec<Point> {
    let mut out = vec![
        Point::jump(
            APP_INIT_ALLOC,
            "b9 00 00 c0 08 e8 23 30 57 00 48 8b f0 33 d2 41 b8 00 00 c0 08 48 8b c8 e8 00 5b 57 00",
            "CApplication::Init reserves 140 MiB scratch buffer lazily",
            app_init_alloc_stub as *const () as usize,
            &APP_INIT_RESUME,
        ),
        Point::keep(APP_INIT_AFTER, "48 8d bb 40 03 00 00 48 8d 44 24 70 48 3b", "CApplication::Init stores reserved scratch base"),
        Point::observe(
            APP_DTOR,
            "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57 48 83 ec 40",
            "CApplication destructor frees reserved 140 MiB scratch buffer",
            1,
            Some(before_app_dtor),
            None,
        ),
        Point::keep(0x14daaefusize, "48 8b 05 5a 14 f5 00 48 85 c0", "CGraphics::Init checks application before sharing 50 MiB scratch with texture handler"),
        Point::write(GRAPHICS_TEXBUF_JE, "74 19", "CGraphics::Init skips sharing 50 MiB scratch with CTextureHandler", "eb 19"),
        Point::keep(
            0x14daafbusize,
            "48 8b 80 30 03 00 00 48 8b 8f 80 04 00 00 48 89 41 68 c7 41 70 00 00 20 03",
            "CGraphics::Init texture handler scratch assignment bypassed",
        ),
        Point::keep(
            RELOAD_TEXTURE_CHECK,
            "4c 8b 77 68 81 fb 00 00 00 01 0f 8d f6 00 00 00",
            "CTextureHandler::ReloadTexture loads scratch pointer before 16 MiB bound check",
        ),
        Point::jump(
            RELOAD_TEXTURE_BUF,
            "44 8b cb 41 b8 01 00 00 00 49 8b d6",
            "CTextureHandler::ReloadTexture supplies committed 50 MiB scratch base into r14",
            reload_texture_buf_stub as *const () as usize,
            &RELOAD_TEXTURE_BUF_RESUME,
        ),
        Point::keep(RELOAD_TEXTURE_AFTER_BUF, "48 8b 4d 98 48 8b 09 e8 7d 3d 33 00", "CTextureHandler::ReloadTexture calls PHYSFS_read with committed scratch"),
        Point::keep(RELOAD_TEXTURE_BAILOUT, "48 8b 5d 98 48 85 db 74 2c", "CTextureHandler::ReloadTexture cleans up cleanly when scratch commit fails"),
        Point::jump(
            MINIMAP_ACQUIRE,
            "48 8b 05 a3 4f 37 01 4c 8b b8 30 03 00 00",
            "minimap redraw commits 50 MiB scratch before writing pixels",
            minimap_acquire_stub as *const () as usize,
            &MINIMAP_ACQUIRE_RESUME,
        ),
        Point::keep(MINIMAP_AFTER_ACQUIRE, "4c 89 7c 24 70 49 81 c4 20 02 00 00", "minimap redraw continues after scratch commit"),
        Point::jump(
            MINIMAP_RELEASE,
            "48 8b 8f e8 01 00 00",
            "minimap redraw decommits 50 MiB scratch after texture upload",
            minimap_release_stub as *const () as usize,
            &MINIMAP_RELEASE_RESUME,
        ),
        Point::keep(MINIMAP_AFTER_RELEASE, "e8 cd 76 42 00 48 85 c0 74 15", "minimap redraw continues after scratch decommit"),
        Point::jump(
            TRANSFER_ACQUIRE,
            "48 8b 05 df 11 6b 01 48 8b 90 30 03 00 00",
            "file transfer add commits 50 MiB scratch before zip build",
            transfer_acquire_stub as *const () as usize,
            &TRANSFER_ACQUIRE_RESUME,
        ),
        Point::keep(TRANSFER_AFTER_ACQUIRE, "48 8d 45 50 48 89 45 90 48 8b 85 88", "file transfer add continues after scratch commit"),
        Point::jump(
            TRANSFER_RELEASE,
            "80 7d d9 00 74 09 48 8b 4d e0 e8 22 e5 9b 00",
            "file transfer add decommits 50 MiB scratch after zip build",
            transfer_release_stub as *const () as usize,
            &TRANSFER_RELEASE_RESUME,
        ),
        Point::keep(TRANSFER_AFTER_RELEASE, "48 8b 4d d0 e8 19 e5 9b 00", "file transfer add continues after scratch decommit"),
    ];

    for c in LARGE_CALLERS.into_iter().chain(SMALL_CALLERS) {
        out.push(Point::observe(c.rva, c.bytes, c.what, c.argc, Some(before_caller), Some(after_caller)));
    }
    out
}

#[derive(Default)]
struct RegionState {
    base: usize,
    active: usize,
}

impl RegionState {
    fn acquire(&mut self, size: usize) -> usize {
        if self.base == 0 {
            return 0;
        }
        if self.active == 0 {
            let committed = unsafe { VirtualAlloc(self.base as *const c_void, size, MEM_COMMIT, PAGE_READWRITE) };
            if committed.is_null() {
                log_once!("scratch-buffer: VirtualAlloc(MEM_COMMIT, {size} bytes) failed: {}", std::io::Error::last_os_error());
                return 0;
            }
        }
        self.active += 1;
        self.base
    }

    fn release(&mut self, size: usize) {
        if self.base == 0 || self.active == 0 {
            return;
        }
        self.active -= 1;
        if self.active == 0 {
            let ok = unsafe { VirtualFree(self.base as *mut c_void, size, MEM_DECOMMIT) };
            if ok == 0 {
                log_once!("scratch-buffer: VirtualFree(MEM_DECOMMIT, {size} bytes) failed: {}", std::io::Error::last_os_error());
            }
        }
    }
}

static SCRATCH_REGION: Mutex<RegionState> = Mutex::new(RegionState { base: 0, active: 0 });

#[called_by_game]
unsafe extern "C" fn reserve_scratch_buffer(app: usize) -> usize {
    // Guard against re-initialization: if we already reserved a block and it
    // is still stored on `app + 0x340`, release it before overwriting.
    let mut region = SCRATCH_REGION.lock().unwrap_or_else(|e| e.into_inner());
    let base_slot = (app + APP_BASE_OFFSET) as *mut usize;
    if region.base != 0 && base_slot.read() == region.base {
        release_reserved_locked(&mut region, app);
    }

    let ptr = VirtualAlloc(std::ptr::null(), TOTAL_SIZE, MEM_RESERVE, PAGE_NOACCESS) as usize;
    assert!(ptr != 0, "scratch-buffer: VirtualAlloc(MEM_RESERVE, {TOTAL_SIZE} bytes) failed: {}", std::io::Error::last_os_error());
    region.base = ptr;
    region.active = 0;
    ptr
}

unsafe fn release_reserved_locked(region: &mut RegionState, app: usize) {
    let base = region.base;
    if base == 0 {
        return;
    }
    region.base = 0;
    region.active = 0;
    if app != 0 {
        let base_slot = (app + APP_BASE_OFFSET) as *mut usize;
        if base_slot.read() == base {
            base_slot.write(0);
            ((app + APP_SMALL_OFFSET) as *mut usize).write(0);
            ((app + APP_LARGE_OFFSET) as *mut usize).write(0);
        }
    }
    let _ = VirtualFree(base as *mut c_void, 0, MEM_RELEASE);
}

fn before_app_dtor(call: &mut Call) {
    let app = call.arg(0);
    let mut region = SCRATCH_REGION.lock().unwrap_or_else(|e| e.into_inner());
    unsafe { release_reserved_locked(&mut region, app) };
}

fn before_caller(call: &mut Call) {
    let mut region = SCRATCH_REGION.lock().unwrap_or_else(|e| e.into_inner());
    if region.acquire(TOTAL_SIZE) != 0 {
        call.set_state(1);
    }
}

fn after_caller(call: &mut Call) {
    if call.state() != 0 {
        let mut region = SCRATCH_REGION.lock().unwrap_or_else(|e| e.into_inner());
        region.release(TOTAL_SIZE);
    }
}

#[called_by_game]
extern "C" fn acquire_small_ptr() -> usize {
    let mut region = SCRATCH_REGION.lock().unwrap_or_else(|e| e.into_inner());
    region.acquire(TOTAL_SIZE)
}

#[called_by_game]
extern "C" fn small_region_base() -> usize {
    let region = SCRATCH_REGION.lock().unwrap_or_else(|e| e.into_inner());
    if region.active > 0 {
        region.base
    } else {
        0
    }
}

#[called_by_game]
extern "C" fn release_small() {
    let mut region = SCRATCH_REGION.lock().unwrap_or_else(|e| e.into_inner());
    region.release(TOTAL_SIZE);
}

#[called_by_game]
extern "C" fn release_transfer_small(owned_heap: u8, buf: usize) {
    if owned_heap != 0 {
        if buf != 0 {
            let _ = eu4_harmony_core_native::game_heap::delete(&eu4_harmony_core_native::hooked_memory(), buf, 50_000_000);
        }
    } else {
        release_small();
    }
}

/// Replaces `0x14c02e3..0x14c0300` in `CApplication::Init`: reserves 140 MiB
/// via `VirtualAlloc(MEM_RESERVE)`, places base in `rsi`, and resumes at `0x14c0300`.
#[unsafe(naked)]
extern "C" fn app_init_alloc_stub() {
    std::arch::naked_asm!(
        call_rust!("mov rcx, rbx", call reserve -> rsi),
        "jmp qword ptr [rip + {next}]",
        reserve = sym reserve_scratch_buffer,
        next = sym APP_INIT_AFTER_AT,
    );
}

/// Replaces `0x16c43bb..0x16c43c7` in `CTextureHandler::ReloadTexture`: loads
/// the scratch region base (already committed by `0x16c4220`'s entry observer)
/// into `r14`. If the commit failed (`r14 == 0`), jumps to the function's
/// native bailout at `0x16c44b1`; otherwise replays `mov r9d, ebx; mov r8d, 1;
/// mov rdx, r14` and resumes at `0x16c43c7`.
#[unsafe(naked)]
extern "C" fn reload_texture_buf_stub() {
    std::arch::naked_asm!(
        call_rust!(call base -> r14),
        "test r14, r14",
        "jz 2f",
        "mov r9d, ebx",
        "mov r8d, 1",
        "mov rdx, r14",
        "jmp qword ptr [rip + {next}]",
        "2:",
        "jmp qword ptr [rip + {bailout}]",
        base = sym small_region_base,
        next = sym RELOAD_TEXTURE_AFTER_BUF_AT,
        bailout = sym RELOAD_TEXTURE_BAILOUT_AT,
    );
}

/// Replaces `0x10b6fa6..0x10b6fb4` in `0x10b6c50` (minimap redraw): commits
/// the 140 MiB scratch region, places its base in `r15`, and resumes at `0x10b6fb4`.
#[unsafe(naked)]
extern "C" fn minimap_acquire_stub() {
    std::arch::naked_asm!(
        call_rust!(call acquire -> r15),
        "jmp qword ptr [rip + {next}]",
        acquire = sym acquire_small_ptr,
        next = sym MINIMAP_AFTER_ACQUIRE_AT,
    );
}

/// Replaces `0x10b7ea7..0x10b7eae` in `0x10b6c50` (minimap redraw): decommits
/// the 140 MiB scratch region, replays `mov rcx, [rdi + 0x1e8]`, and resumes at `0x10b7eae`.
#[unsafe(naked)]
extern "C" fn minimap_release_stub() {
    std::arch::naked_asm!(
        call_rust!(call release),
        "mov rcx, [rdi + 0x1e8]",
        "jmp qword ptr [rip + {next}]",
        release = sym release_small,
        next = sym MINIMAP_AFTER_RELEASE_AT,
    );
}

/// Replaces `0xd7ad6a..0xd7ad78` in `0xd7aad0` (file transfer add): commits
/// the 140 MiB scratch region, places its base in `rdx`, and resumes at `0xd7ad78`.
#[unsafe(naked)]
extern "C" fn transfer_acquire_stub() {
    std::arch::naked_asm!(
        call_rust!(call acquire -> rdx),
        "jmp qword ptr [rip + {next}]",
        acquire = sym acquire_small_ptr,
        next = sym TRANSFER_AFTER_ACQUIRE_AT,
    );
}

/// Replaces `0xd7afbf..0xd7afce` in `0xd7aad0` (file transfer add): releases
/// either the fallback heap buffer (`[rbp - 0x27] != 0`) or our committed
/// 140 MiB scratch region, then resumes at `0xd7afce`.
#[unsafe(naked)]
extern "C" fn transfer_release_stub() {
    std::arch::naked_asm!(
        call_rust!(
            "mov rax, [rbp]",
            "movzx ecx, byte ptr [rax - 0x27]",
            "mov rdx, [rax - 0x20]",
            call release
        ),
        "jmp qword ptr [rip + {next}]",
        release = sym release_transfer_small,
        next = sym TRANSFER_AFTER_RELEASE_AT,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_state_commits_writes_and_decommits_with_refcount() {
        let size = 64 * 1024;
        let ptr = unsafe { VirtualAlloc(std::ptr::null(), size, MEM_RESERVE, PAGE_NOACCESS) } as usize;
        assert_ne!(ptr, 0);

        let mut region = RegionState { base: ptr, active: 0 };
        assert_eq!(region.acquire(size), ptr);
        assert_eq!(region.active, 1);
        // Nested acquire keeps the region committed.
        assert_eq!(region.acquire(size), ptr);
        assert_eq!(region.active, 2);

        // Verify committed pages are readable and writable.
        unsafe {
            let slice = std::slice::from_raw_parts_mut(ptr as *mut u8, 4096);
            assert!(slice.iter().all(|&b| b == 0));
            slice[0] = 0x5a;
            slice[4095] = 0xa5;
        }

        // First release decrements refcount but keeps pages committed and intact.
        region.release(size);
        assert_eq!(region.active, 1);
        unsafe {
            assert_eq!(*(ptr as *const u8), 0x5a);
            assert_eq!(*((ptr + 4095) as *const u8), 0xa5);
        }

        // Final release decommits; a subsequent acquire yields freshly zeroed pages.
        region.release(size);
        assert_eq!(region.active, 0);
        assert_eq!(region.acquire(size), ptr);
        unsafe {
            assert_eq!(*(ptr as *const u8), 0);
            assert_eq!(*((ptr + 4095) as *const u8), 0);
        }
        region.release(size);

        let freed = unsafe { VirtualFree(ptr as *mut c_void, 0, MEM_RELEASE) };
        assert_ne!(freed, 0);
    }

    #[test]
    fn region_state_edge_cases_when_uninitialized_or_inactive() {
        let mut empty = RegionState::default();
        assert_eq!(empty.acquire(64 * 1024), 0);
        assert_eq!(empty.active, 0);
        empty.release(64 * 1024);
        assert_eq!(empty.active, 0);

        // Releasing when active == 0 is a no-op even with a non-zero base.
        let size = 64 * 1024;
        let ptr = unsafe { VirtualAlloc(std::ptr::null(), size, MEM_RESERVE, PAGE_NOACCESS) } as usize;
        assert_ne!(ptr, 0);
        let mut idle = RegionState { base: ptr, active: 0 };
        idle.release(size);
        assert_eq!(idle.active, 0);
        let freed = unsafe { VirtualFree(ptr as *mut c_void, 0, MEM_RELEASE) };
        assert_ne!(freed, 0);
    }

    #[test]
    fn unified_commit_allows_writes_across_the_50_mib_split() {
        let ptr = unsafe { VirtualAlloc(std::ptr::null(), TOTAL_SIZE, MEM_RESERVE, PAGE_NOACCESS) } as usize;
        assert_ne!(ptr, 0);

        let mut region = RegionState { base: ptr, active: 0 };
        assert_eq!(region.acquire(TOTAL_SIZE), ptr);
        unsafe {
            // Write across the nominal 50 MiB boundary (as `0x12eebf0` does for
            // maps larger than 50 MiB, e.g. 6400x2560x4 = 62.5 MiB) and near
            // the end of the 140 MiB block.
            *((ptr + SMALL_SIZE - 1) as *mut u8) = 0x11;
            *((ptr + SMALL_SIZE) as *mut u8) = 0x22;
            *((ptr + 62 * 1024 * 1024) as *mut u8) = 0x33;
            *((ptr + TOTAL_SIZE - 1) as *mut u8) = 0x44;
            assert_eq!(*((ptr + SMALL_SIZE - 1) as *const u8), 0x11);
            assert_eq!(*((ptr + SMALL_SIZE) as *const u8), 0x22);
            assert_eq!(*((ptr + 62 * 1024 * 1024) as *const u8), 0x33);
            assert_eq!(*((ptr + TOTAL_SIZE - 1) as *const u8), 0x44);
        }
        region.release(TOTAL_SIZE);
        assert_eq!(region.active, 0);

        let freed = unsafe { VirtualFree(ptr as *mut c_void, 0, MEM_RELEASE) };
        assert_ne!(freed, 0);
    }
}
