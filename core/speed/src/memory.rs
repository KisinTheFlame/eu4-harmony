//! Memory footprint reductions that preserve game behavior while avoiding
//! redundant heap allocations.
//!
//! - `scope_names`: interns immutable `CScopeName` (`0x218` B) instances
//!   allocated by `CScopeEffect` (`0xdd2c90`) and `CScopeTrigger` (`0xb89f60`).
//! - `trigger_switch`: stores `CTriggerSwitchEffect` (`0x69edf0`) case tokens
//!   in a compact byte arena instead of `std::vector<CToken>` (`0x208` B each).
pub mod scope_names;
pub mod trigger_switch;

/// Offset of the NUL-terminated raw token text inside `CToken` (`0x208` B).
pub(crate) const TOKEN_TEXT_OFFSET: usize = 0x04;
/// Maximum raw token text bytes stored inside `CToken` (including NUL).
pub(crate) const TOKEN_TEXT_CAP: usize = 0x204;
