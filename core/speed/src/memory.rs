//! Memory footprint reductions that preserve game behavior while avoiding
//! redundant heap allocations and permanently committed scratch pages.
//!
//! - `scope_names`: interns immutable `CScopeName` (`0x218` B) instances
//!   allocated by `CScopeEffect` (`0xdd2c90`) and `CScopeTrigger` (`0xb89f60`).
//! - `trigger_switch`: stores `CTriggerSwitchEffect` (`0x69edf0`) case tokens
//!   in a compact byte arena instead of `std::vector<CToken>` (`0x208` B each).
//! - `scratch_buffer`: reserves `CApplication`'s 140 MiB scratch buffer with
//!   `VirtualAlloc(MEM_RESERVE)` and commits/decommits its 50 MiB and 90 MiB
//!   halves on demand around their scoped callers.
pub mod scope_names;
pub mod scratch_buffer;
pub mod trigger_switch;

/// Offset of the NUL-terminated raw token text (`char[512]`) inside `CToken` (`0x208` B).
pub(crate) const TOKEN_TEXT_OFFSET: usize = 0x04;
/// Capacity of `CToken`'s raw text buffer (`char[512]`, including NUL).
pub(crate) const TOKEN_TEXT_CAP: usize = 0x200;
/// Offset of `CToken::is_quoted` (`u8`) immediately following `char[512]`.
pub(crate) const TOKEN_QUOTED_OFFSET: usize = 0x204;
