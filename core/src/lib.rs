//! EU4 Harmony core. Loaded by the `version.dll` proxy during process start
//! (deferred past `DllMain` via the host IAT so the Windows loader lock is
//! released before `eu4_harmony_bootstrap` runs, while remaining compatible
//! with older proxies that call it from `DllMain`). `eu4_harmony_bootstrap`
//! checks the executable and installs every dependency point, all or none
//! (ADR framework-succeeds-or-fails-as-a-whole). Everything that needs the
//! game's own setup (its file system, the user directory) waits for the game's
//! first `PHYSFS_init`, on the game thread. When startup fails nothing is
//! hooked; a thread of its own writes the report and tells the player.
// The capability groups' list declares every group's modules inside its
// macro, so a module's own macros, such as a test's large `json!`, expand
// deeper with each group the list holds.
#![recursion_limit = "256"]

#[macro_use]
extern crate eu4_harmony_core_base;
#[cfg(feature = "dev")]
#[macro_use]
extern crate eu4_harmony_core_native;

// Miri's Windows `std::alloc::System` over-aligned header wrapper conflicts
// with Stacked Borrows when wrapped by a custom `#[global_allocator]`; let
// Miri use its built-in allocator during UB checks.
#[cfg(not(miri))]
#[global_allocator]
static HEAP: eu4_harmony_core_base::heap::Counting = eu4_harmony_core_base::heap::Counting;

mod app;
mod base;
mod capabilities;
mod dev;
#[cfg(test)]
mod fake_game;
mod fonts;
mod framework_ui;
mod interface;
mod lua;
mod native;
mod remote;
mod render;
mod repairs;
mod session;
mod speed;
mod text;
mod tweaks;
mod world;

/// Called by the proxy from its DllMain. Returns 0 on success.
#[no_mangle]
pub extern "system" fn eu4_harmony_bootstrap() -> u32 {
    app::bootstrap_entry()
}
