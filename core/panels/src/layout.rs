//! Native values shared by panel projection and the drawing hooks that declare them.
use eu4_harmony_core_native::points::GameFunction;
pub const APP_SERVICES: usize = 0x348;
pub const PROVINCE_SELECTABLE: usize = 0x10;
pub const IDLER_MAP: usize = 0x11c0;
pub const SAVE_SETTINGS: GameFunction<1> = GameFunction::at(0x155a590);
pub const MAKE: GameFunction<5> = GameFunction::at(0x10a03f0);
pub const TABLE: usize = 0x1d2aba8;
pub const NOTICE_TABLE: usize = 0x1d65a28;
pub const POPUP_VTABLE: usize = 0x1d25410;
pub const TRIBUTE: usize = 0x1d547b8;
pub const SELECT_SHORTCUT: GameFunction<2> = GameFunction::at(0x1249820);
pub const SHORTCUTS: usize = 0x290;
pub const TUTORIAL_SHORTCUTS: usize = 0x2a8;
pub const MARKERS: usize = 0x70;
pub const MARKER_COUNT: usize = 0x7c;
pub const MARKER_SIZE: usize = 0x1400;
