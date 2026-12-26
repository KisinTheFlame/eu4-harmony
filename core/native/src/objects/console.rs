//! The game console (GLOSSARY) and what running one of its commands answers
//! (docs/game/scripts/game-console.md).
use crate::{
    layout::NativeString,
    points::{GameFunction, Point},
};
use eu4_harmony_core_macros::native_object;

/// The game console, a pointer in this global: its commands, then whether
/// the commands only developers may run are locked and whether the game is
/// ironman or multiplayer. Made when first asked for.
pub const GLOBAL: usize = 0x2357b58;
/// `console() -> console`: the game console ([`GLOBAL`]), made if there is none.
pub const GET: GameFunction<0> = GameFunction::at(0x6e74c0);
/// `run(console, &result, &words) -> &result`: runs a game console command and fills [`ConsoleResult`].
pub const RUN: GameFunction<3> = GameFunction::at(0x1721320);

native_object! {
    /// Result returned by running a game console command (`0x28` bytes).
    pub struct ConsoleResult (size = 0x28) {
        /// Nonzero when the command succeeded.
        succeeded: bool @ 0x00,
        /// Console output text (`std::string`, game text).
        sub text: NativeString @ 0x08,
    }
}

pub fn points() -> Vec<Point> {
    vec![
        // Running a command, filling in its result's text.
        Point::keep(0x17213d4usize, "48 89 44 24 48 c6 07 00 0f 10 44 24 48 0f 11 47 08", "game console run result").uses(&[ConsoleResult::TEXT]),
    ]
}
