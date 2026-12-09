//! Trim redundant work during a single-player save-to-save switch on the setup
//! screen (`0x11305a0 -> 0x112aba0 -> 0x210000`).
//!
//! When a save is already loaded on the setup screen (`world+0x7480 != 0`) and
//! the player clicks another compatible single-player save, vanilla `0x11305a0`
//! synchronously dispatches `0x112aba0(setup, without_history = 0)` *before*
//! checking whether the click targeted a save or a folder. That runs a full
//! `0x210000(app, 0)` reset — re-reading every `history/` file (~281 ms),
//! refreshing diplomatic caches `0x93fe30` three separate times (~470 ms across
//! `0x210000` and two `0x75f110` calls), rebuilding country/province modifiers
//! (~100 ms), and rebuilding map names (`0x10a9be0`) — all of which is wiped
//! 100 ms later when `0x1130bb0 -> 0x110d760 -> 0x5cf740` clears the world and
//! loads the clicked save.
//!
//! When clicking a compatible single-player save (so `0x1130bb0` will proceed
//! directly to `0x1130f40` without showing the old-version Cancel dialog), this
//! speed-up:
//! 1. Forwards `without_history = 0` unchanged to `0x112aba0` so its
//!    `0x112abe7..0x112ac92` save/restore of `world+0xa50` (local human player
//!    slots) still runs, and skips the `history/` reload (`0x7ea2c0` /
//!    `0x7e8470`) at `0x210485` inside `0x210000` instead.
//! 2. Inside that revert only, skips the immediately-overwritten `0x93fe30` /
//!    `0x327dc0` / `0x9f9500` / `0x10a9be0` passes while keeping `0xa40700`
//!    (province display-name reset) and `0x75f110`'s active-country vector clear
//!    intact.
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::objects::{
    application::functions::RESET_GAME_HISTORY_CHECK,
    campaign::{
        functions::{MAKE_NAMES, REBUILD_PROVINCE_MODIFIERS},
        globals::WORLD,
    },
};
use eu4_harmony_core_native::points::{Function, Point};
use eu4_harmony_core_native::speed_up::SpeedUp;
use std::cell::Cell;

const ON_SAVE_CLICK: usize = 0x11305a0;
const REVERT_SAVE: usize = 0x112aba0;
const IS_SAVE_COMPATIBLE: usize = 0xb29ca0;
const SAVE_ENTRY_VTABLE: usize = 0x1d65e28;

const RESET_HISTORY_LOAD: usize = 0x21048e;
const RESET_HISTORY_SKIP: usize = 0x21052d;

const RESET_COUNTRY_LOOP_CHECK: usize = 0x2105eb;
const RESET_COUNTRY_LOOP_BODY: usize = 0x2105f0;
const RESET_COUNTRY_LOOP_DONE: usize = 0x210629;

const RESET_PROV_MOD_CALL: usize = 0x210661;
const RESET_PROV_MOD_NEXT: usize = 0x210666;

const ACTIVE_REFRESH_LOOP_BODY: usize = 0x75f150;
const ACTIVE_REFRESH_LOOP_CONT: usize = 0x75f159;
const ACTIVE_REFRESH_LOOP_DONE: usize = 0x75f180;

const REVERT_MAP_NAMES_CALL: usize = 0x112ae94;
const REVERT_MAP_NAMES_NEXT: usize = 0x112ae99;

type OnSaveClick = unsafe extern "C" fn(usize, usize, u8);
type RevertSave = unsafe extern "C" fn(usize, u8);
type IsSaveCompatible = unsafe extern "C" fn(usize) -> u8;

static ORIGINAL_ON_SAVE_CLICK: Function<OnSaveClick> = Function::new();
static ORIGINAL_REVERT_SAVE: Function<RevertSave> = Function::new();
static IS_SAVE_COMPATIBLE_FN: Function<IsSaveCompatible> = Function::new();

thread_local! {
    static SWITCHING_TO_COMPATIBLE_SAVE: Cell<bool> = const { Cell::new(false) };
    static SKIPPING_REVERT_REFRESH: Cell<bool> = const { Cell::new(false) };
}

resume!(RESET_HISTORY_RESUME: RESET_HISTORY_LOAD_AT = RESET_HISTORY_LOAD, RESET_HISTORY_SKIP_AT = RESET_HISTORY_SKIP);
resume!(RESET_COUNTRY_RESUME: RESET_COUNTRY_BODY_AT = RESET_COUNTRY_LOOP_BODY, RESET_COUNTRY_DONE_AT = RESET_COUNTRY_LOOP_DONE);
resume!(RESET_PROV_RESUME: RESET_PROV_NEXT_AT = RESET_PROV_MOD_NEXT);
resume!(ACTIVE_REFRESH_RESUME: ACTIVE_REFRESH_CONT_AT = ACTIVE_REFRESH_LOOP_CONT, ACTIVE_REFRESH_DONE_AT = ACTIVE_REFRESH_LOOP_DONE);
resume!(REVERT_NAMES_RESUME: REVERT_NAMES_NEXT_AT = REVERT_MAP_NAMES_NEXT);

pub const SPEED_UP: SpeedUp = SpeedUp::new("save-switch-reset", "loading", points, false);

fn points() -> Vec<Point> {
    vec![
        Point::replace(
            ON_SAVE_CLICK,
            "48 89 5c 24 08 55 56 57 41 54 41 55 41 56 41 57 48 8d 6c 24 d9 48 81 ec 00 01 00 00",
            "setup screen save entry click handler",
            on_save_click as OnSaveClick,
            &ORIGINAL_ON_SAVE_CLICK,
        ),
        Point::replace(
            REVERT_SAVE,
            "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 4c 89 74 24 20 55 48 8d 6c 24 b0",
            "setup screen revert save",
            revert_save as RevertSave,
            &ORIGINAL_REVERT_SAVE,
        ),
        Point::keep(IS_SAVE_COMPATIBLE, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57 41 56 41 57 48 83 ec 60 48 8b e9", "save meta compatibility check")
            .recorded(IS_SAVE_COMPATIBLE_FN.slot()),
        Point::keep(0x11bfa05usize, "48 8d 05 1c 64 ba 00 48 89 06", "save entry vtable reference").uses(&[SAVE_ENTRY_VTABLE]),
        Point::jump(
            RESET_GAME_HISTORY_CHECK,
            "45 84 ed 0f 85 9f 00 00 00",
            "skip history reload in game reset during save-switch revert",
            reset_history_stub as *const () as usize,
            &RESET_HISTORY_RESUME,
        ),
        Point::keep(RESET_HISTORY_LOAD, "48 8b 1d 0b fa 12 02 48 85 db 75 21", "game reset loads history"),
        Point::keep(RESET_HISTORY_SKIP, "45 33 ed 4c 89 6d 38 4c 89 6d 48", "game reset continues after history"),
        Point::jump(
            RESET_COUNTRY_LOOP_CHECK,
            "85 c0 7e 3a 90",
            "skip country diplomatic/modifier refresh during save-switch reset",
            reset_country_loop_stub as *const () as usize,
            &RESET_COUNTRY_RESUME,
        ),
        Point::keep(RESET_COUNTRY_LOOP_BODY, "48 8b 8e e8 1c 00 00 48 8d 15 5a 7c a3 01", "reset country loop body"),
        Point::keep(RESET_COUNTRY_LOOP_DONE, "41 8b fd 48 8b 86 98 1c 00 00", "reset country loop done"),
        Point::jump(
            RESET_PROV_MOD_CALL,
            "e8 9a 8e 7e 00",
            "skip province modifier rebuild during save-switch reset",
            reset_prov_mod_stub as *const () as usize,
            &RESET_PROV_RESUME,
        ),
        Point::keep(RESET_PROV_MOD_NEXT, "48 8b 8e a8 1c 00 00 48 8b 4c 0b 28", "reset province loop continues to name reset"),
        Point::jump(
            ACTIVE_REFRESH_LOOP_BODY,
            "8b cb 48 8b 85 e8 1c 00 00",
            "skip diplomatic cache refresh in BuildActiveCountries during save-switch reset",
            active_refresh_loop_stub as *const () as usize,
            &ACTIVE_REFRESH_RESUME,
        ),
        Point::keep(ACTIVE_REFRESH_LOOP_CONT, "48 8b d6 48 8b 0c c8 e8 cb 0c 1e 00", "BuildActiveCountries refresh loop continues"),
        Point::keep(ACTIVE_REFRESH_LOOP_DONE, "89 bd 14 1d 00 00 89 bd 2c 1d 00 00", "BuildActiveCountries after refresh loop"),
        Point::jump(
            REVERT_MAP_NAMES_CALL,
            "e8 47 ed f7 ff",
            "skip map-name rebuild during save-switch revert",
            revert_map_names_stub as *const () as usize,
            &REVERT_NAMES_RESUME,
        ),
        Point::keep(REVERT_MAP_NAMES_NEXT, "49 8b 7e f8 48 8b 87 30 03 00 00", "revert save continues after map names"),
    ]
}

struct FlagGuard(&'static std::thread::LocalKey<Cell<bool>>, bool);

impl FlagGuard {
    fn set(key: &'static std::thread::LocalKey<Cell<bool>>, value: bool) -> Self {
        let prev = key.try_with(|c| c.replace(value)).unwrap_or(false);
        Self(key, prev)
    }
}

impl Drop for FlagGuard {
    fn drop(&mut self) {
        let _ = self.0.try_with(|c| c.set(self.1));
    }
}

/// Checks whether `clicked_button` belongs to a local, non-directory,
/// compatible save entry (`0x112efa0` stores `CSaveGameEntry*` at
/// `clicked_button + 0x10`).
unsafe fn is_compatible_local_save_click(clicked_button: usize) -> bool {
    let m = eu4_harmony_core_native::hooked_memory();
    let world = (m.at(WORLD) as *const usize).read();
    if world == 0 || clicked_button == 0 {
        return false;
    }
    // Single-player only (`world+0x747c == 0`) with a save currently loaded (`world+0x7480 != 0`).
    if ((world + 0x747c) as *const i32).read() != 0 || ((world + 0x7480) as *const u8).read() == 0 {
        return false;
    }
    let entry = ((clicked_button + 0x10) as *const usize).read();
    if entry == 0 {
        return false;
    }
    if (entry as *const usize).read() != m.at(SAVE_ENTRY_VTABLE) {
        return false;
    }
    // `*(entry + 0xa0) == 0` -> save file (not a directory entry).
    if ((entry + 0xa0) as *const u8).read() != 0 {
        return false;
    }
    // `0xb29ca0(entry + 0xa8) != 0` -> compatible version, so `0x1130bb0` will
    // load directly without presenting a Cancel confirmation dialog.
    IS_SAVE_COMPATIBLE_FN.get()(entry + 0xa8) != 0
}

#[called_by_game]
unsafe extern "C" fn on_save_click(setup: usize, clicked_button: usize, is_deferred: u8) {
    eu4_harmony_core_base::guarded("save switch click", || {
        let fast = is_deferred == 0 && is_compatible_local_save_click(clicked_button);
        let _guard = FlagGuard::set(&SWITCHING_TO_COMPATIBLE_SAVE, fast);
        ORIGINAL_ON_SAVE_CLICK.get()(setup, clicked_button, is_deferred);
    });
}

#[called_by_game]
unsafe extern "C" fn revert_save(setup: usize, without_history: u8) {
    eu4_harmony_core_base::guarded("save switch revert", || {
        let switching = SWITCHING_TO_COMPATIBLE_SAVE.try_with(Cell::get).unwrap_or(false);
        let _guard = switching.then(|| FlagGuard::set(&SKIPPING_REVERT_REFRESH, true));
        // Keep `without_history` intact so `0x112aba0` preserves `world+0xa50`
        // (local human player slots); history loading inside `0x210000` is
        // skipped at `0x210485` instead.
        ORIGINAL_REVERT_SAVE.get()(setup, without_history);
    });
}

#[called_by_game]
extern "C" fn should_skip_refresh() -> u8 {
    u8::from(SKIPPING_REVERT_REFRESH.try_with(Cell::get).unwrap_or(false))
}

#[called_by_game]
unsafe extern "C" fn maybe_rebuild_prov_mods(prov: usize) {
    if !SKIPPING_REVERT_REFRESH.try_with(Cell::get).unwrap_or(false) {
        let m = eu4_harmony_core_native::hooked_memory();
        let _ = REBUILD_PROVINCE_MODIFIERS.call(&m, [prov]);
    }
}

#[called_by_game]
unsafe extern "C" fn maybe_build_map_names(map_gfx: usize, flag: u8) {
    if !SKIPPING_REVERT_REFRESH.try_with(Cell::get).unwrap_or(false) {
        let m = eu4_harmony_core_native::hooked_memory();
        let make_names: unsafe extern "C" fn(usize, u8) = std::mem::transmute(m.at(MAKE_NAMES.rva()));
        make_names(map_gfx, flag);
    }
}

/// Replaces `test r13b, r13b; jne 0x21052d` at `0x210485`.
#[unsafe(naked)]
extern "C" fn reset_history_stub() {
    std::arch::naked_asm!(
        "test r13b, r13b",
        "jnz 2f",
        call_rust!(call skip => bool),
        "jnz 2f",
        "jmp qword ptr [rip + {load}]",
        "2:",
        "jmp qword ptr [rip + {skip_to}]",
        skip = sym should_skip_refresh,
        load = sym RESET_HISTORY_LOAD_AT,
        skip_to = sym RESET_HISTORY_SKIP_AT,
    );
}

/// Replaces `test eax, eax; jle 0x210629; nop` at `0x2105eb`.
#[unsafe(naked)]
extern "C" fn reset_country_loop_stub() {
    std::arch::naked_asm!(
        "test eax, eax",
        "jle 2f",
        call_rust!(call skip => bool),
        "jnz 2f",
        "jmp qword ptr [rip + {body}]",
        "2:",
        "jmp qword ptr [rip + {done}]",
        skip = sym should_skip_refresh,
        body = sym RESET_COUNTRY_BODY_AT,
        done = sym RESET_COUNTRY_DONE_AT,
    );
}

/// Replaces `call 0x9f9500` at `0x210661`.
#[unsafe(naked)]
extern "C" fn reset_prov_mod_stub() {
    std::arch::naked_asm!(
        call_rust!(call maybe_rebuild),
        "jmp qword ptr [rip + {next}]",
        maybe_rebuild = sym maybe_rebuild_prov_mods,
        next = sym RESET_PROV_NEXT_AT,
    );
}

/// Replaces `mov ecx, ebx; mov rax, [rbp+0x1ce8]` at `0x75f150`.
#[unsafe(naked)]
extern "C" fn active_refresh_loop_stub() {
    std::arch::naked_asm!(
        call_rust!(call skip => bool),
        "jnz 2f",
        "mov ecx, ebx",
        "mov rax, [rbp + 0x1ce8]",
        "jmp qword ptr [rip + {cont}]",
        "2:",
        "mov rcx, [rbp + 0x1ce8]",
        "jmp qword ptr [rip + {done}]",
        skip = sym should_skip_refresh,
        cont = sym ACTIVE_REFRESH_CONT_AT,
        done = sym ACTIVE_REFRESH_DONE_AT,
    );
}

/// Replaces `call 0x10a9be0` at `0x112ae94`.
#[unsafe(naked)]
extern "C" fn revert_map_names_stub() {
    std::arch::naked_asm!(
        call_rust!(call maybe_names),
        "jmp qword ptr [rip + {next}]",
        maybe_names = sym maybe_build_map_names,
        next = sym REVERT_NAMES_NEXT_AT,
    );
}
