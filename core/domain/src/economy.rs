use crate::CapacityError;
/// Country page index of `countryeconomyview` (`idler + 0x1108 == 0`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CountryPageIndex(u8);
impl CountryPageIndex {
    pub const COUNT: usize = 14;
    pub const ECONOMY: Self = Self(0);
    pub const DIPLOMACY: Self = Self(4);
    pub const MISSIONS: Self = Self(7);
    pub const fn try_from_u8(index: u8) -> Option<Self> {
        Self::try_from_usize(index as usize)
    }
    pub const fn try_from_u32(index: u32) -> Option<Self> {
        Self::try_from_usize(index as usize)
    }
    pub const fn try_from_i32(index: i32) -> Option<Self> {
        Self::try_from_usize(index as usize)
    }
    pub const fn try_from_usize(index: usize) -> Option<Self> {
        if index < Self::COUNT {
            Some(Self(index as u8))
        } else {
            None
        }
    }
    pub const fn as_u8(self) -> u8 {
        self.0
    }
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
    pub const fn get(self) -> u8 {
        self.0
    }
    pub const fn is_economy(self) -> bool {
        self.0 == Self::ECONOMY.0
    }
}
/// Signed frame selected for a game sprite.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SpriteFrame(i32);

impl SpriteFrame {
    pub const fn new(frame: i32) -> Self {
        Self(frame)
    }
    pub const fn raw(self) -> i32 {
        self.0
    }
    pub const fn get(self) -> i32 {
        self.0
    }
    pub const fn from_raw(frame: i32) -> Self {
        Self(frame)
    }
    pub const fn to_raw(self) -> i32 {
        self.0
    }
}
// ============================================================================
// Part 1: Economy page slider pricing, AI expense decoupling, and commit text
// ============================================================================

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Permille(i32);
impl Permille {
    pub const ZERO: Self = Self(0);
    pub const FULL: Self = Self(1000);
    pub const TEMPORARY_ROW_REFRESH: Self = Self(-1000);
    pub const fn new(value: i32) -> Self {
        Self(value)
    }
    pub const fn raw(self) -> i32 {
        self.0
    }
    pub fn format_fixed(self) -> String {
        format_thousandths(self.0)
    }
    /// Converts a GUI scrollbar float (`0.0..=1.0`) to integer thousandths
    /// following `0xeb3e60` and `0xeb4aa0`: `trunc(value * 1000.0 + 0.5)` for
    /// non-negative values and `trunc(floorf(value * 1000.0 + 0.5))` for negative.
    pub fn from_slider_float(value: f32) -> Self {
        if !value.is_finite() {
            return Self::ZERO;
        }
        let scaled = value * 1000.0_f32 + 0.5_f32;
        Self((if value < 0.0_f32 { scaled.floor() } else { scaled }) as i32)
    }
}

pub fn slider_float_to_thousandths(value: f32) -> i32 {
    Permille::from_slider_float(value).raw()
}

/// Formats a fixed-point integer in thousandths (`1000` -> `"1.000"`,
/// `-250` -> `"-0.250"`) as written by `0x246bc0` in maintenance commands.
pub fn format_thousandths(thousandths: i32) -> String {
    let sign = if thousandths < 0 { "-" } else { "" };
    let abs = thousandths.unsigned_abs();
    format!("{sign}{}.{:03}", abs / 1000, abs % 1000)
}

/// Open state and page index supplied through GUI input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CountryPageSelection {
    /// Whether any country page currently reports open (`0x8208a0`).
    pub any_country_page_open: bool,
    /// Page index (`idler + 0x1108`, `0` for economy).
    pub selected_page: Option<CountryPageIndex>,
}

impl CountryPageSelection {
    /// Open country window with the economy tab (`0`) selected.
    pub const OPEN_ECONOMY: Self = Self::open(CountryPageIndex::ECONOMY);
    /// Country window closed.
    pub const CLOSED: Self = Self { any_country_page_open: false, selected_page: None };

    pub const fn open(selected_page: CountryPageIndex) -> Self {
        Self { any_country_page_open: true, selected_page: Some(selected_page) }
    }

    /// Whether `0x36a540` should substitute the four economy page prices.
    pub const fn substitutes_economy_prices(self) -> bool {
        self.any_country_page_open && matches!(self.selected_page, Some(CountryPageIndex::ECONOMY))
    }
}

/// Non-null presence flags for the ten economy slider and value-text slots at
/// `page + 0x680..=0x6c8`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct EconomyControlSlots {
    /// `+0x680` colonial maintenance scrollbar.
    pub colonial_slider: bool,
    /// `+0x688` colonial maintenance value text.
    pub colonial_text: bool,
    /// `+0x690` missionary maintenance scrollbar.
    pub missionary_slider: bool,
    /// `+0x698` missionary maintenance value text.
    pub missionary_text: bool,
    /// `+0x6a0` naval maintenance scrollbar.
    pub naval_slider: bool,
    /// `+0x6a8` naval maintenance value text.
    pub naval_text: bool,
    /// `+0x6b0` land maintenance scrollbar.
    pub land_slider: bool,
    /// `+0x6b8` land maintenance value text.
    pub land_text: bool,
    /// `+0x6c0` root-out-corruption scrollbar.
    pub corruption_slider: bool,
    /// `+0x6c8` root-out-corruption value text.
    pub corruption_text: bool,
}

impl EconomyControlSlots {
    pub const fn has_both_land_and_naval_sliders(self) -> bool {
        self.land_slider && self.naval_slider
    }
    /// All ten control slots present on `countryeconomyview`.
    pub const ALL_PRESENT: Self = Self {
        colonial_slider: true,
        colonial_text: true,
        missionary_slider: true,
        missionary_text: true,
        naval_slider: true,
        naval_text: true,
        land_slider: true,
        land_text: true,
        corruption_slider: true,
        corruption_text: true,
    };

    /// Whether all ten slots from `+0x680` through `+0x6c8` are non-null,
    /// matching the balance update gate at `0xeb4307`–`0xeb438d`.
    pub const fn all_present(self) -> bool {
        self.colonial_slider
            && self.colonial_text
            && self.missionary_slider
            && self.missionary_text
            && self.naval_slider
            && self.naval_text
            && self.land_slider
            && self.land_text
            && self.corruption_slider
            && self.corruption_text
    }
}

/// Maintenance settings for the four upkeep categories in thousandths.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MaintenanceSettings {
    pub colonies: Permille,
    pub missionaries: Permille,
    pub armies: Permille,
    pub fleets: Permille,
}

/// All five economy slider positions in thousandths (the four maintenance
/// sliders plus root-out-corruption).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct EconomySliders {
    pub colonies: Permille,
    pub missionaries: Permille,
    pub armies: Permille,
    pub fleets: Permille,
    pub corruption: Permille,
}

impl EconomySliders {
    pub const TEMPORARY_ROW_REFRESH: Self = Self {
        colonies: Permille::TEMPORARY_ROW_REFRESH,
        missionaries: Permille::TEMPORARY_ROW_REFRESH,
        armies: Permille::TEMPORARY_ROW_REFRESH,
        fleets: Permille::TEMPORARY_ROW_REFRESH,
        corruption: Permille::TEMPORARY_ROW_REFRESH,
    };
    /// Extracts the four maintenance slider settings that participate in
    /// `0x36a540` expense substitution.
    pub const fn maintenance(self) -> MaintenanceSettings {
        MaintenanceSettings { colonies: self.colonies, missionaries: self.missionaries, armies: self.armies, fleets: self.fleets }
    }
}
pub const MAX_GAME_TEXT_BYTES: usize = 64 * 1024;
/// Bounded owned game text (single Windows-1252 bytes for 1252 characters and
/// UTF-8 sequences for all other characters, preserving formatting codes).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GameText(Box<[u8]>);

impl GameText {
    pub fn from_vec(bytes: Vec<u8>) -> Result<Self, CapacityError> {
        if bytes.len() > MAX_GAME_TEXT_BYTES {
            return Err(CapacityError { limit: MAX_GAME_TEXT_BYTES, requested: bytes.len() });
        }
        Ok(Self(bytes.into_boxed_slice()))
    }
    pub fn into_bytes(self) -> Vec<u8> {
        self.0.into_vec()
    }
    pub fn into_boxed_bytes(self) -> Box<[u8]> {
        self.0
    }
    pub fn empty() -> Self {
        Self(Box::new([]))
    }

    pub fn from_bytes(bytes: impl AsRef<[u8]>) -> Result<Self, CapacityError> {
        let slice = bytes.as_ref();
        if slice.len() > MAX_GAME_TEXT_BYTES {
            return Err(CapacityError { limit: MAX_GAME_TEXT_BYTES, requested: slice.len() });
        }
        Ok(Self(slice.into()))
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn byte_len(&self) -> usize {
        self.0.len()
    }
}

impl AsRef<[u8]> for GameText {
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}
