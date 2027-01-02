/// A cursor position in Win32 window client-area pixels (`ScreenToClient`,
/// `WM_MOUSEMOVE` `lParam`, or remote control's virtual cursor).
///
/// Kept distinct from [`GameCursor`], [`GuiPos`], and `DesktopCursor` so
/// client-area coordinates cannot be silently compared against desktop-screen,
/// GUI logical, or `0x14e5e50` coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientCursor([i32; 2]);

impl ClientCursor {
    pub const fn new(x: i32, y: i32) -> Self {
        Self([x, y])
    }

    pub const fn from_raw(xy: [i32; 2]) -> Self {
        Self(xy)
    }

    /// Unpacks signed 16-bit Win32 client coordinates from a mouse message `lParam`.
    pub const fn from_lparam(lparam: isize) -> Self {
        let x = (lparam & 0xffff) as u16 as i16 as i32;
        let y = ((lparam >> 16) & 0xffff) as u16 as i16 as i32;
        Self([x, y])
    }

    pub const fn xy(self) -> [i32; 2] {
        self.0
    }

    pub const fn manhattan_distance(self, other: Self) -> i32 {
        self.0[0].saturating_sub(other.0[0]).saturating_abs().saturating_add(self.0[1].saturating_sub(other.0[1]).saturating_abs())
    }
}
/// A position in GUI logical units (after scaling by the game's `to_gui`
/// factors, as tooltip placement and GUI hit testing use).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuiPos([i32; 2]);

impl GuiPos {
    pub const fn new(x: i32, y: i32) -> Self {
        Self([x, y])
    }

    pub const fn from_raw(xy: [i32; 2]) -> Self {
        Self(xy)
    }

    pub const fn xy(self) -> [i32; 2] {
        self.0
    }
}
/// A cursor position in the game's own `0x14e5e50` coordinate space, matching
/// what tooltip placement (`0x1415390`) and GUI input preparation (`0x14e9a70`)
/// read.
///
/// In windowed mode (`fullScreen=no`, `borderless=no`), `0x14e5e50` omits
/// Windows' padded border, so its returned coordinates differ from
/// [`ClientCursor`] by a constant offset; when unfocused it falls back to
/// `SDL_GetMouseState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameCursor([i32; 2]);

impl GameCursor {
    pub const fn from_raw(xy: [i32; 2]) -> Self {
        Self(xy)
    }

    pub const fn xy(self) -> [i32; 2] {
        self.0
    }

    /// Scales into GUI units using the game's `cvttss2si` truncation
    /// (`0x141578b..0x14157b2` and `0x14e9ad6..0x14e9b16`).
    pub fn to_gui(self, scale: [f32; 2]) -> GuiPos {
        GuiPos([(self.0[0] as f32 * scale[0]) as i32, (self.0[1] as f32 * scale[1]) as i32])
    }
}
/// Which modifier keys remote control is currently holding down for the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeldModifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}
/// Address of the in-game idler that received a time control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdlerId(usize);

impl IdlerId {
    pub const fn from_addr(addr: usize) -> Self {
        Self(addr)
    }

    pub const fn addr(self) -> usize {
        self.0
    }
}

/// Comparison-only identity of a displayed GUI element or control object.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DisplayedObjectId(usize);

impl DisplayedObjectId {
    pub const NONE: Self = Self(0);

    pub const fn from_addr(addr: usize) -> Self {
        Self(addr)
    }

    pub const fn addr(self) -> usize {
        self.0
    }

    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// Comparison-only identity of a control's host root window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostWindowId(usize);

impl HostWindowId {
    pub const NONE: Self = Self(0);

    pub const fn from_addr(addr: usize) -> Self {
        Self(addr)
    }

    pub const fn addr(self) -> usize {
        self.0
    }

    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// Address of the GUI-owned shield receiver helper (`[idler + 0x58]`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShieldHelperId(usize);

impl ShieldHelperId {
    pub const NONE: Self = Self(0);

    pub const fn from_addr(addr: usize) -> Self {
        Self(addr)
    }

    pub const fn addr(self) -> usize {
        self.0
    }

    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}
