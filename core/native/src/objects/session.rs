//! The game's session (Clausewitz's `CSession`, `session.cpp`), which takes
//! the commands the player gives and carries them out at its next update
//! (docs/game/military/recruiting.md, docs/game/scripts/commands.md).
pub use super::generated::session::*;
use super::{campaign::classes::MAP_MANAGER, InGameIdler};
use crate::points::{GameFunction, Point};

impl GameSession {
    /// Vtable RVA of `CSession`.
    pub const CLASS: usize = 0x1d8c900;
    /// Map manager method returning its session (`InGameIdler::SESSION`): `[[idler + 0x330] + 0x370]`.
    pub const OF_MAP_MANAGER: GameFunction<1> = GameFunction::at(0x811aa0);
    /// Bitmask of session states in which update drains queued commands.
    pub const RUNS_QUEUE: u32 = 0xc014;
    /// Running session state ID.
    pub const RUNNING: u32 = 6;
}

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(0x14c841cusize, "48 8d 05 dd 44 8c 00 48 89 01", "session class").uses(&[GameSession::CLASS]),
        Point::method(MAP_MANAGER, InGameIdler::SESSION, GameSession::OF_MAP_MANAGER.rva(), "map manager session"),
        Point::keep(GameSession::OF_MAP_MANAGER, "48 8b 81 30 03 00 00 48 8b 80 70 03 00 00 c3", "map manager session"),
    ]
}
