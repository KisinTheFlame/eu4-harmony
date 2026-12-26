//! Simulation-side economy runtime primitives:
//! 1. Decoupled pricing of the four economy maintenance sliders (colonies
//!    `0x34b7a0`, missionaries `0x34c660`, armies `0x34a7f0`, fleets `0x34b180`)
//!    and lock-free substitution in `0x36a540` across the simulation thread and
//!    its joined TBB workers, without touching any GUI control pointers
//!    (ADR publish-game-data-for-interface-reads, docs/game/day/simulation-interface.md).
//! 2. Ordered maintenance and root-out-corruption commit command serialization
//!    matching `0xeb3e60`.
//! 3. Shared `raise_war_taxes` command serialization and simulation-side war
//!    taxes state and tooltip evaluation, distinguishing the acting country
//!    (including `country in view` in observe mode) from the session sender
//!    (docs/game/countries/power-spending.md).

use crate::CapacityError;
use crate::{
    command_session,
    commands::{write, Block},
    country, fail, modifiers, Country, GResult, InWorld, Status, Tag, World,
};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    mid_hook,
    objects::{campaign::globals, GameSession, RouteOptions},
    points::{GameFunction, Point},
    speed_up::{self, SpeedUp},
};
use std::sync::{
    atomic::{self, AtomicBool, AtomicI32, AtomicU64, Ordering},
    Mutex,
};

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

/// Sender recorded by the command session, independent of the country tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionSender(i32);

impl SessionSender {
    pub const fn from_raw(id: i32) -> Self {
        Self(id)
    }
    pub const fn to_raw(self) -> i32 {
        self.0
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

/// Temporary price (`-1 * 1000`) stored before pricing in row refresh (`0xebfe73`–`0xebfef3`).
pub const ROW_REFRESH_TEMP_PRICE: i32 = -1000;

/// `(country, i32* out, text, i32* factor_thousandths, vector_of_provinces) -> out`:
/// monthly colonial upkeep before applying the country's factor (`0x34b7a0`).
pub const COLONIAL_UPKEEP: GameFunction<5> = GameFunction::at(0x34b7a0);
/// `(country, i32* out, i32* factor_thousandths) -> out`:
/// monthly missionary upkeep (`0x34c660`).
pub const MISSIONARY_UPKEEP: GameFunction<3> = GameFunction::at(0x34c660);
/// `(country, i32[15]* out_terms, i32* factor_thousandths, 0, 0) -> out_terms`:
/// fifteen monthly army upkeep and reinforcement terms (`0x34a7f0`).
pub const ARMY_UPKEEP_TERMS: GameFunction<5> = GameFunction::at(0x34a7f0);
/// `(country, i32* out, i32* mutable_factor_thousandths) -> out`:
/// monthly fleet upkeep (`0x34b180`; mutates its third parameter in place).
pub const FLEET_UPKEEP: GameFunction<3> = GameFunction::at(0x34b180);

/// `(country) -> i32`: monthly war taxes cost in military monarch points (`0x33ce70`).
pub const WAR_TAXES_MONTHLY_COST: GameFunction<1> = GameFunction::at(0x33ce70);
/// `(std::string* text)`: ensures a non-empty string ends with `"\n\n"` (`0x1705610`).
pub const COMPLETE_PARAGRAPH_BREAK: GameFunction<1> = GameFunction::at(0x1705610);
/// `(modifier_values, out_str, modifier_id, i32* base_scale, u32, u8) -> out_str`:
/// formats a country's active modifier breakdown for a single modifier (`0x8e9ea0`).
pub(crate) const FORMAT_MODIFIER_BREAKDOWN: GameFunction<6> = GameFunction::at(0x8e9ea0);

/// Country maintenance setting offsets in thousandths (`0..=1000`).
pub const LAND_MAINTENANCE: usize = 0xe0c;
pub const NAVAL_MAINTENANCE: usize = 0xe10;
pub const COLONIAL_MAINTENANCE: usize = 0xe14;
pub const MISSIONARY_MAINTENANCE: usize = Country::MISSIONARY_MAINTENANCE;

/// Frame-inside-a-day flag on `CWorld` (`world + 0x1e18`), paired with
/// `page + 0x5f6` to skip re-entrant economy refreshes (`0xeb42ae`, `0xeb7d05`).
const WORLD_FRAME_INSIDE_DAY: usize = eu4_harmony_core_native::objects::World::FRAME_INSIDE_DAY;

/// Static modifiers database global pointer (`[0x242bd08]`, read by `0x8ecec0`)
/// and its `war_taxes` modifier slot (`+0x570`), whose vtable `+0x50` formats
/// the modifier's effect lines (`0xec3506`–`0xec3532`).
const STATIC_MODIFIERS_DB: usize = 0x242bd08;
const STATIC_WAR_TAXES_MODIFIER: usize = 0x570;
pub(crate) const STATIC_MODIFIER_DESCRIBE_SLOT: usize = 0x50;

/// Modifier index `0x12d` (`war_taxes_cost_modifier`) and war taxes duration define (`0x233f5ac`).
const WAR_TAXES_COST_MODIFIER: usize = 0x12d;
const WAR_TAXES_DURATION_DEFINE: usize = 0x233f5ac;

/// Localisation integer value kind (`+0x28 = 5`) and integer payload offset (`+0x60`).
const LOC_VALUE_KIND: usize = 0x28;
const LOC_INT_KIND: u32 = 5;
const LOC_FIXED_KIND: u32 = 7;
const LOC_FLOAT_KIND: u32 = 3;
const LOC_VALUE_FIXED: usize = 0x50;
const LOC_TEXT_KIND: u32 = 1;
const LOC_VALUE_INT: usize = 0x60;

/// `0x36a540` hook site and resume targets.
const EXPENSES_SITE: usize = 0x36a605;
const EXPENSES_NATIVE_RESUME: usize = 0x36a60c;
const EXPENSES_COUNTRY_SETTINGS: usize = 0x36a681;
const EXPENSES_AFTER_MAINTENANCE: usize = 0x36a79f;
/// Reciprocal constant loaded into `rbp` at `0x36a619` and reused by loan
/// interest division at `0x36a6c7` and `0x36a7d8`.
const DIV_1000_MAGIC: usize = 0x20c4_9ba5_e353_f7cf;

/// Expense array byte offsets written by the economy-page branch (`0x36a658`–`0x36a679`).
const EXPENSE_COLONIES_OFFSET: usize = 0x04;
const EXPENSE_MISSIONARIES_OFFSET: usize = 0x08;
const EXPENSE_ARMIES_OFFSET: usize = 0x10;
const EXPENSE_FLEETS_OFFSET: usize = 0x14;

/// Named lookup handle for the `drawing-thread` reference-path switch
/// (`dev.toml`: `game-paths = ["drawing-thread"]`), constructed without
/// registering a duplicate `SpeedUp::new` entry.
const DRAWING_THREAD_SWITCH: SpeedUp = SpeedUp { name: "drawing-thread", group: "frames", points: Vec::new, checkable: false, compare_points: None };

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(COLONIAL_UPKEEP, "4c 89 4c 24 20 4c 89 44 24 18 48 89 54 24 10 48 89 4c 24 08 55 53", "colonial upkeep"),
        Point::keep(
            MISSIONARY_UPKEEP,
            "48 89 5c 24 10 48 89 6c 24 18 56 57 41 56 48 83 ec 20 48 8b fa 4d 8b f0",
            "monthly missionary upkeep",
        ),
        Point::keep(
            ARMY_UPKEEP_TERMS,
            "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 48 89 7c 24 20 41 54 41 56 41 57",
            "army upkeep fifteen terms",
        ),
        Point::keep(
            FLEET_UPKEEP,
            "48 89 5c 24 20 55 56 57 41 56 41 57 48 83 ec 20 48 8b f2 4d 8b f0",
            "fleet upkeep",
        ),
        Point::mid_hook(
            EXPENSES_SITE,
            "48 8b 05 6c 58 fd 01",
            "substitute simulation economy maintenance prices in country expenses",
            &EXPENSES_HOOK,
        )
        .uses(&[globals::WORLD]),
        Point::keep(EXPENSES_NATIVE_RESUME, "48 8b 88 00 1e 00 00 48 8b 01 ff 50 58", "native idler check in country expenses"),
        Point::keep(EXPENSES_COUNTRY_SETTINGS, "48 63 9e 14 0e 00 00", "country colonial maintenance setting in expenses")
            .uses(&[COLONIAL_MAINTENANCE]),
        Point::keep(0x36a6e9usize, "8b 86 dc 0e 00 00", "country missionary maintenance setting in expenses")
            .uses(&[MISSIONARY_MAINTENANCE]),
        Point::keep(0x36a718usize, "8b 86 0c 0e 00 00", "country land maintenance setting in expenses").uses(&[LAND_MAINTENANCE]),
        Point::keep(0x36a788usize, "8b 86 10 0e 00 00", "country naval maintenance setting in expenses").uses(&[NAVAL_MAINTENANCE]),
        Point::keep(EXPENSES_AFTER_MAINTENANCE, "48 8b 8e e8 0d 00 00 48 85 c9", "loan interest expenses after maintenance"),
        Point::keep(0xeb7d05usize, "40 38 b8 18 1e 00 00", "economy row refresh frame-inside-a-day guard")
            .uses(&[WORLD_FRAME_INSIDE_DAY]),
        // War taxes command check (`0xc20f0`) and `members` tuple writer (`0xc2069`).
        Point::keep(
            0xc20f0usize,
            "48 8b 41 52 48 c1 e8 20 80 79 50 00 4c 0f bf c0 48 8b 05 c9 b7 27 02 48 8b 90 18 01 00 00 4a 8b 04 c2 0f b6 80 08 0d 00 00 74 05 84 c0 0f 94 c0 c3",
            "war taxes command check",
        )
        .uses(&[Country::WAR_TAXES]),
        Point::keep(0xc2069usize, "ba a9 2a 00 00", "war taxes command's members"),
        Point::keep(WAR_TAXES_MONTHLY_COST, "48 83 ec 68 48 8b 51 20 48 8d 05 01 86 91 01", "monthly war taxes cost"),
        Point::keep(0x14b2e57usize, "f3 43 0f 10 4c 06 60", "Floating-point localisation argument").uses(&[LOC_VALUE_INT]),
        Point::keep(0x14b2fdausize, "4b 63 7c 06 50", "Localisation value in thousandths").uses(&[LOC_VALUE_FIXED]),
        Point::keep(0xeb531dusize, "c7 85 d0 01 00 00 03 00 00 00 f3 44 0f 11 8d 08 02 00 00", "Colony cost as a floating-point localisation value")
            .uses(&[LOC_FLOAT_KIND as usize]),
        Point::keep(0x1ede25usize, "48 89 5c 24 40 c7 44 24 68 07 00 00 00 8b 07 89 84 24 90 00 00 00", "Loan cost as a fixed-point localisation value")
            .uses(&[LOC_FIXED_KIND as usize]),
        Point::keep(0x1aa605usize, "48 89 5c 24 40 c7 44 24 68 05 00 00 00 8b 07 89 84 24 a0 00 00 00", "Whole number localisation value")
            .uses(&[LOC_INT_KIND as usize]),
        Point::keep(
            COMPLETE_PARAGRAPH_BREAK,
            "48 89 5c 24 10 48 89 6c 24 18 56 57 41 56 48 83 ec 40 48 8b d9",
            "complete a paragraph break",
        ),
        Point::keep(
            FORMAT_MODIFIER_BREAKDOWN,
            "40 53 48 83 ec 50 41 8b 01 48 8b da 33 d2 89 44 24 24",
            "format modifier breakdown",
        ),
        Point::keep(0x8ecec6usize, "48 8b 05 3b ee b3 01", "static modifiers database global").uses(&[STATIC_MODIFIERS_DB]),
        Point::keep(0xec350busize, "48 8b 88 70 05 00 00 48 8b 01", "war taxes static modifier")
            .uses(&[STATIC_WAR_TAXES_MODIFIER]),
        Point::keep(0xec3532usize, "ff 50 50", "static modifier description slot").uses(&[STATIC_MODIFIER_DESCRIBE_SLOT]),
        Point::keep(0xec3590usize, "41 b8 2d 01 00 00", "war taxes cost modifier id").uses(&[WAR_TAXES_COST_MODIFIER]),
        Point::keep(0xec3604usize, "48 8d 05 a1 bf 47 01", "war taxes duration define").uses(&[WAR_TAXES_DURATION_DEFINE]),
    ]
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

impl MaintenanceSettings {
    /// Reads `country`'s own stored maintenance settings (`+0xe14`, `+0xedc`,
    /// `+0xe0c`, `+0xe10`).
    pub fn of_country(m: &Memory, country: Country) -> GResult<Self> {
        let base = country.addr();
        Ok(Self {
            colonies: Permille::new(m.i32(base + COLONIAL_MAINTENANCE)?),
            missionaries: Permille::new(m.i32(base + MISSIONARY_MAINTENANCE)?),
            armies: Permille::new(m.i32(base + LAND_MAINTENANCE)?),
            fleets: Permille::new(m.i32(base + NAVAL_MAINTENANCE)?),
        })
    }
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

/// Four monthly maintenance prices in thousandths of ducats retained on the
/// simulation side for `0x36a540` expense indices 1, 2, 4, and 5.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EconomyMaintenancePrices {
    /// Expense 1 (`[expenses + 0x04]`, native page `+0x58c`).
    pub colonies: i32,
    /// Expense 2 (`[expenses + 0x08]`, native page `+0x598`).
    pub missionaries: i32,
    /// Expense 4 (`[expenses + 0x10]`, native page `+0x590`).
    pub armies: i32,
    /// Expense 5 (`[expenses + 0x14]`, native page `+0x594`).
    pub fleets: i32,
}

impl EconomyMaintenancePrices {
    /// Temporary prices (`-1000`) written by row refresh before calling `0xeb4aa0`.
    pub const ROW_REFRESH_TEMPORARY: Self =
        Self { colonies: ROW_REFRESH_TEMP_PRICE, missionaries: ROW_REFRESH_TEMP_PRICE, armies: ROW_REFRESH_TEMP_PRICE, fleets: ROW_REFRESH_TEMP_PRICE };
}

/// Calculates the four monthly maintenance prices for `country` at `settings`
/// using the game's native country functions (`0x34b7a0`, `0x34c660`, `0x34a7f0`,
/// `0x34b180`), matching `0xeb7840`, `0xeb4aa0`, and `0x36a681`.
pub fn calculate_maintenance_prices(m: &Memory, country: Country, settings: MaintenanceSettings) -> GResult<EconomyMaintenancePrices> {
    let addr = country.addr();

    let (mut colonial_base, full_factor) = (0i32, 1000i32);
    COLONIAL_UPKEEP.call(m, [addr, &mut colonial_base as *mut i32 as usize, 0, &full_factor as *const i32 as usize, 0])?;
    let colonies = ((i64::from(colonial_base) * i64::from(settings.colonies.raw())) / 1000) as i32;

    let mut missionaries = 0i32;
    let missionary_setting = settings.missionaries.raw();
    MISSIONARY_UPKEEP.call(m, [addr, &mut missionaries as *mut i32 as usize, &missionary_setting as *const i32 as usize])?;

    let mut army_terms = [0i32; 15];
    let army_setting = settings.armies.raw();
    ARMY_UPKEEP_TERMS.call(m, [addr, army_terms.as_mut_ptr() as usize, &army_setting as *const i32 as usize, 0, 0])?;
    let armies = army_terms.into_iter().fold(0i32, i32::wrapping_add);

    let mut fleets = 0i32;
    // `0x34b180` overwrites `*param_3` with `500 + p / 2` in place.
    let mut fleet_setting_copy = settings.fleets.raw();
    FLEET_UPKEEP.call(m, [addr, &mut fleets as *mut i32 as usize, &mut fleet_setting_copy as *mut i32 as usize])?;

    Ok(EconomyMaintenancePrices { colonies, missionaries, armies, fleets })
}

/// Lock-free seqlock cell read concurrently by the simulation thread and its
/// joined TBB workers inside `0x36a540`.
struct PublishedEconomyCell {
    seq: AtomicU64,
    authorized: AtomicBool,
    initialized: AtomicBool,
    substitute_active: AtomicBool,
    colonies: AtomicI32,
    missionaries: AtomicI32,
    armies: AtomicI32,
    fleets: AtomicI32,
}

impl PublishedEconomyCell {
    const fn new() -> Self {
        Self {
            seq: AtomicU64::new(0),
            authorized: AtomicBool::new(false),
            initialized: AtomicBool::new(false),
            substitute_active: AtomicBool::new(false),
            colonies: AtomicI32::new(0),
            missionaries: AtomicI32::new(0),
            armies: AtomicI32::new(0),
            fleets: AtomicI32::new(0),
        }
    }

    fn write(&self, snapshot: EconomyPriceSnapshot) {
        let EconomyPriceSnapshot { authorized, initialized, substitute_active, prices } = snapshot;
        self.seq.fetch_add(1, Ordering::Release);
        atomic::fence(Ordering::AcqRel);
        self.authorized.store(authorized, Ordering::Relaxed);
        self.initialized.store(initialized, Ordering::Relaxed);
        self.substitute_active.store(substitute_active, Ordering::Relaxed);
        self.colonies.store(prices.colonies, Ordering::Relaxed);
        self.missionaries.store(prices.missionaries, Ordering::Relaxed);
        self.armies.store(prices.armies, Ordering::Relaxed);
        self.fleets.store(prices.fleets, Ordering::Relaxed);
        atomic::fence(Ordering::Release);
        self.seq.fetch_add(1, Ordering::Release);
    }

    fn read(&self) -> EconomyPriceSnapshot {
        loop {
            let s1 = self.seq.load(Ordering::Acquire);
            if (s1 & 1) != 0 {
                std::hint::spin_loop();
                continue;
            }
            let authorized = self.authorized.load(Ordering::Relaxed);
            let initialized = self.initialized.load(Ordering::Relaxed);
            let substitute_active = self.substitute_active.load(Ordering::Relaxed);
            let prices = EconomyMaintenancePrices {
                colonies: self.colonies.load(Ordering::Relaxed),
                missionaries: self.missionaries.load(Ordering::Relaxed),
                armies: self.armies.load(Ordering::Relaxed),
                fleets: self.fleets.load(Ordering::Relaxed),
            };
            atomic::fence(Ordering::Acquire);
            if self.seq.load(Ordering::Relaxed) == s1 {
                return EconomyPriceSnapshot { authorized, initialized, substitute_active, prices };
            }
        }
    }
}

/// Consistent lock-free snapshot of the simulation's economy substitution state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EconomyPriceSnapshot {
    /// Whether this session allows simulation-side expense replacement.
    pub authorized: bool,
    /// Whether ordered simulation inputs have been initialized for the active world.
    pub initialized: bool,
    /// Whether `0x36a540` currently substitutes `prices` into expenses 1, 2, 4, and 5.
    pub substitute_active: bool,
    /// Retained maintenance prices from the latest seed or slider pricing step.
    pub prices: EconomyMaintenancePrices,
}

#[derive(Clone, Copy, Debug, Default)]
struct AuthoritativeEconomyState {
    authorized: bool,
    initialized: bool,
    has_prices: bool,
    selection: CountryPageSelection,
    prices: EconomyMaintenancePrices,
    /// Mirrors `page + 0x5f6`: set by balance update before testing control slots,
    /// gating frame-inside-a-day updates when `world + 0x1e18` is also set.
    balance_update_seen: bool,
}

impl AuthoritativeEconomyState {
    fn snapshot(&self) -> EconomyPriceSnapshot {
        EconomyPriceSnapshot {
            authorized: self.authorized,
            initialized: self.initialized,
            substitute_active: self.authorized && self.initialized && self.has_prices && self.selection.substitutes_economy_prices(),
            prices: self.prices,
        }
    }

    fn publish(&self) {
        PUBLISHED_ECONOMY.write(self.snapshot());
    }

    fn retained_prices(self) -> Option<EconomyMaintenancePrices> {
        self.has_prices.then_some(self.prices)
    }
}

static PUBLISHED_ECONOMY: PublishedEconomyCell = PublishedEconomyCell::new();
static ECONOMY_STATE: Mutex<AuthoritativeEconomyState> = Mutex::new(AuthoritativeEconomyState {
    authorized: false,
    initialized: false,
    has_prices: false,
    selection: CountryPageSelection::CLOSED,
    prices: EconomyMaintenancePrices { colonies: 0, missionaries: 0, armies: 0, fleets: 0 },
    balance_update_seen: false,
});

/// Observation and replacement counters for `EXPENSES_HOOK` (`0x36a605`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExpenseHookCounts {
    /// Total invocations observed at `0x36a605`.
    pub observations: u64,
    /// Invocations handled by simulation-side replacement (`0` on the reference path).
    pub replacements: u64,
    /// Expense queries made after authorization but before initialization.
    pub uninitialized_fallbacks: u64,
}

static EXPENSE_OBSERVATIONS: AtomicU64 = AtomicU64::new(0);
static UNINITIALIZED_FALLBACKS: AtomicU64 = AtomicU64::new(0);
static EXPENSE_REPLACEMENTS: AtomicU64 = AtomicU64::new(0);
#[cfg(test)]
static TEST_FORCE_REFERENCE_PATH: AtomicBool = AtomicBool::new(false);

fn use_native_reference_path() -> bool {
    #[cfg(test)]
    if TEST_FORCE_REFERENCE_PATH.load(Ordering::Relaxed) {
        return true;
    }
    speed_up::game_path(&DRAWING_THREAD_SWITCH)
}

/// Returns the current observation and replacement counts recorded at `0x36a605`.
pub fn expense_substitution_counts() -> ExpenseHookCounts {
    ExpenseHookCounts {
        uninitialized_fallbacks: UNINITIALIZED_FALLBACKS.load(Ordering::Relaxed),
        observations: EXPENSE_OBSERVATIONS.load(Ordering::Relaxed),
        replacements: EXPENSE_REPLACEMENTS.load(Ordering::Relaxed),
    }
}

/// Resets the `0x36a605` observation and replacement counters to zero.
pub fn reset_expense_substitution_counts() {
    EXPENSE_OBSERVATIONS.store(0, Ordering::Relaxed);
    EXPENSE_REPLACEMENTS.store(0, Ordering::Relaxed);
    UNINITIALIZED_FALLBACKS.store(0, Ordering::Relaxed);
}

/// Reads the current lock-free economy substitution snapshot.
pub fn current_economy_snapshot() -> EconomyPriceSnapshot {
    PUBLISHED_ECONOMY.read()
}

/// One simulation-side preview input in GUI submission sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EconomyPreviewAction {
    /// Seed from the country's settings even during a frame inside a day (0xeb7840).
    OpenSeed,
    /// Price the maintenance sliders during row refresh (0xeb7cb0).
    RowRefresh(EconomySliders),
    /// Set the reentry latch before checking all ten controls (0xeb4280).
    BalanceUpdate { sliders: EconomySliders, controls: EconomyControlSlots },
    /// Change the page selection without pricing.
    SelectionOnly,
    /// Change the selection and clear the recreated page's reentry latch.
    PageRecreated,
}

fn report_input_failure(reported: &AtomicBool, message: &'static str) {
    #[cfg(not(test))]
    eu4_harmony_core_base::broken_invariant(reported, message);
    // The testing build panics on every report. Verify the report and let
    // tests exercise the same recovery path as the player build.
    #[cfg(test)]
    {
        let panic = std::panic::catch_unwind(|| eu4_harmony_core_base::broken_invariant(reported, message)).unwrap_err();
        assert_eq!(panic.downcast_ref::<String>(), Some(&format!("broken invariant: {message}")));
    }
}

fn initialized_state() -> GResult<std::sync::MutexGuard<'static, AuthoritativeEconomyState>> {
    let state = ECONOMY_STATE.lock().unwrap_or_else(|e| e.into_inner());
    if state.initialized {
        return Ok(state);
    }
    drop(state);
    static REPORTED: AtomicBool = AtomicBool::new(false);
    const MESSAGE: &str = "economy simulation inputs not initialized";
    report_input_failure(&REPORTED, MESSAGE);
    fail(Status::NotReady, MESSAGE)
}

// The page uses the country in view when present and the player's own tag
// otherwise, including O00 in observe mode (0x811b20).
fn price_for_player(m: &Memory, world: &World, sliders: Option<EconomySliders>) -> GResult<EconomyMaintenancePrices> {
    let actor = country(m, world, world.player.seen_as())?;
    let settings = match sliders {
        Some(sliders) => sliders.maintenance(),
        None => MaintenanceSettings::of_country(m, actor)?,
    };
    calculate_maintenance_prices(m, actor, settings)
}

/// Seed and authorize the simulation's inputs before the first expense query.
pub fn initialize_economy_inputs(m: &Memory, world: &World, selection: CountryPageSelection) -> GResult<EconomyPriceSnapshot> {
    let prices = price_for_player(m, world, None).inspect_err(|_| reset_economy_simulation())?;
    let mut state = ECONOMY_STATE.lock().unwrap_or_else(|e| e.into_inner());
    *state = AuthoritativeEconomyState { authorized: true, initialized: true, has_prices: true, selection, prices, balance_update_seen: false };
    state.publish();
    Ok(state.snapshot())
}

/// Suspend or resume replacement without discarding initialized prices.
pub fn set_economy_simulation_authorized(authorized: bool) {
    let mut state = ECONOMY_STATE.lock().unwrap_or_else(|e| e.into_inner());
    state.authorized = authorized;
    state.publish();
}

/// Apply one input after world entry. Only the simulation owner writes previews.
pub fn apply_economy_preview(m: &Memory, world: &World, selection: CountryPageSelection, action: EconomyPreviewAction) -> GResult<EconomyPriceSnapshot> {
    Ok(apply_preview(m, world, selection, action)?.snapshot())
}

fn apply_preview(m: &Memory, world: &World, selection: CountryPageSelection, action: EconomyPreviewAction) -> GResult<AuthoritativeEconomyState> {
    let state = initialized_state()?;
    refresh_preview(m, world, selection, action, state).inspect_err(|_| {
        let mut state = ECONOMY_STATE.lock().unwrap_or_else(|e| e.into_inner());
        state.selection = selection;
        state.has_prices = false;
        state.publish();
    })
}

fn refresh_preview(
    m: &Memory,
    world: &World,
    selection: CountryPageSelection,
    action: EconomyPreviewAction,
    mut state: std::sync::MutexGuard<'_, AuthoritativeEconomyState>,
) -> GResult<AuthoritativeEconomyState> {
    use EconomyPreviewAction::*;
    let sliders = match action {
        SelectionOnly | PageRecreated => {
            if action == PageRecreated {
                state.balance_update_seen = false;
            }
            state.selection = selection;
            state.publish();
            return Ok(*state);
        }
        OpenSeed => None,
        RowRefresh(sliders) | BalanceUpdate { sliders, .. } => {
            let inside_day = m.u8(world.world.addr() + WORLD_FRAME_INSIDE_DAY)? != 0;
            let skip = if inside_day && state.balance_update_seen {
                true
            } else if let BalanceUpdate { controls, .. } = action {
                state.balance_update_seen = true;
                !controls.all_present()
            } else {
                false
            };
            if skip {
                state.selection = selection;
                state.publish();
                return Ok(*state);
            }
            Some(sliders)
        }
    };
    drop(state);

    // Native pricing can query expenses itself. Keep the previous complete
    // publication visible throughout pricing, never the page's temporary -1000.
    let prices = price_for_player(m, world, sliders)?;
    let mut state = initialized_state()?;
    state.selection = selection;
    state.has_prices = true;
    state.prices = prices;
    state.publish();
    Ok(*state)
}

/// Seed the open page from current country settings (0xeb7840).
pub fn seed_economy_on_open(m: &Memory, world: &World, selection: CountryPageSelection) -> GResult<Option<EconomyMaintenancePrices>> {
    Ok(apply_preview(m, world, selection, EconomyPreviewAction::OpenSeed)?.retained_prices())
}

/// Refresh rows unless a balance update already ran during a frame inside a day.
pub fn refresh_economy_rows(m: &Memory, world: &World, sliders: EconomySliders, selection: CountryPageSelection) -> GResult<Option<EconomyMaintenancePrices>> {
    Ok(apply_preview(m, world, selection, EconomyPreviewAction::RowRefresh(sliders))?.retained_prices())
}

/// Update the balance, retaining prices if any control is absent.
pub fn update_economy_balance(
    m: &Memory,
    world: &World,
    sliders: EconomySliders,
    controls: EconomyControlSlots,
    selection: CountryPageSelection,
) -> GResult<Option<EconomyMaintenancePrices>> {
    Ok(apply_preview(m, world, selection, EconomyPreviewAction::BalanceUpdate { sliders, controls })?.retained_prices())
}

/// Change the selection without calculating prices.
pub fn update_country_page_selection(selection: CountryPageSelection) -> GResult<()> {
    let mut state = initialized_state()?;
    state.selection = selection;
    state.publish();
    Ok(())
}

/// Clear the balance update latch when the page is recreated.
pub fn clear_economy_reentry_guard() -> GResult<()> {
    initialized_state()?.balance_update_seen = false;
    Ok(())
}

/// Resets simulation-side economy state on world reset, in-game load, or shutdown.
pub fn reset_economy_simulation() {
    let mut state = ECONOMY_STATE.lock().unwrap_or_else(|e| e.into_inner());
    *state = AuthoritativeEconomyState::default();
    state.publish();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExpensesRoute {
    Native,
    CountrySettings,
    Substituted,
}

fn handle_expenses_hook(m: &Memory, ctx: &mut eu4_harmony_core_native::mid_hook::MidContext) -> ExpensesRoute {
    EXPENSE_OBSERVATIONS.fetch_add(1, Ordering::Relaxed);
    let role = eu4_harmony_core_base::current_thread_role();
    // The native path reads live GUI pointers, even when selected during a day.
    let fallback = |ctx: &mut eu4_harmony_core_native::mid_hook::MidContext| {
        if role.in_simulation_domain() {
            ctx.rbp = DIV_1000_MAGIC;
            ExpensesRoute::CountrySettings
        } else {
            ctx.rax = m.ptr(m.at(globals::WORLD)).unwrap_or(0);
            ExpensesRoute::Native
        }
    };
    if use_native_reference_path() {
        return fallback(ctx);
    }
    let snapshot = PUBLISHED_ECONOMY.read();
    if !snapshot.authorized {
        return fallback(ctx);
    }
    if !snapshot.initialized {
        static REPORTED: AtomicBool = AtomicBool::new(false);
        UNINITIALIZED_FALLBACKS.fetch_add(1, Ordering::Relaxed);
        report_input_failure(&REPORTED, "expense substitution authorized before economy inputs were initialized");
        return fallback(ctx);
    }
    if !role.in_simulation_domain() && !role.in_main_domain() {
        return fallback(ctx);
    }
    EXPENSE_REPLACEMENTS.fetch_add(1, Ordering::Relaxed);
    ctx.rbp = DIV_1000_MAGIC;
    if snapshot.substitute_active {
        let expenses = ctx.rdi;
        let _ = m.write(expenses + EXPENSE_COLONIES_OFFSET, &snapshot.prices.colonies.to_le_bytes());
        let _ = m.write(expenses + EXPENSE_MISSIONARIES_OFFSET, &snapshot.prices.missionaries.to_le_bytes());
        let _ = m.write(expenses + EXPENSE_ARMIES_OFFSET, &snapshot.prices.armies.to_le_bytes());
        let _ = m.write(expenses + EXPENSE_FLEETS_OFFSET, &snapshot.prices.fleets.to_le_bytes());
        ExpensesRoute::Substituted
    } else {
        ExpensesRoute::CountrySettings
    }
}

mid_hook! {
    EXPENSES_HOOK(ctx) ->
        Native = EXPENSES_NATIVE_RESUME,
        CountrySettings = EXPENSES_COUNTRY_SETTINGS,
        Substituted = EXPENSES_AFTER_MAINTENANCE
    => {
        let m = eu4_harmony_core_native::hooked_memory();
        match handle_expenses_hook(&m, ctx) {
            ExpensesRoute::Native => Exit::Native,
            ExpensesRoute::CountrySettings => Exit::CountrySettings,
            ExpensesRoute::Substituted => Exit::Substituted,
        }
    }
}

/// Written `change_colonial_maintenance` command (`token 0x2cfc`).
pub fn written_colonial_maintenance(country: Tag, thousandths: i32) -> String {
    write("change_colonial_maintenance", Block::new().tag("country", country.letters()).word("colonial_maintenance", format_thousandths(thousandths)))
}

/// Written `root_out_corruption_command` (`token 0x33f6`).
pub fn written_root_out_corruption(country: Tag, thousandths: i32) -> String {
    write("root_out_corruption_command", Block::new().tag("country", country.letters()).word("slider", format_thousandths(thousandths)))
}

/// Written `change_missionary_maintenance` command (`token 0x2d0f`).
pub fn written_missionary_maintenance(country: Tag, thousandths: i32) -> String {
    write("change_missionary_maintenance", Block::new().tag("country", country.letters()).word("missionary_maintenance", format_thousandths(thousandths)))
}

/// Written combined `change_maintenance` command (`token 0x2918`) for land and
/// naval maintenance.
pub fn written_army_fleet_maintenance(country: Tag, land_thousandths: i32, naval_thousandths: i32) -> String {
    write(
        "change_maintenance",
        Block::new()
            .tag("country", country.letters())
            .word("land_maintenance", format_thousandths(land_thousandths))
            .word("naval_maintenance", format_thousandths(naval_thousandths)),
    )
}

/// Builds the written maintenance and corruption commit commands in exact
/// vanilla `0xeb3e60` order:
/// 1. `change_colonial_maintenance` when `controls.colonial_slider` exists,
/// 2. `root_out_corruption_command` when `controls.corruption_slider` exists,
/// 3. `change_missionary_maintenance` when `controls.missionary_slider` exists,
/// 4. `change_maintenance` (combined armies and fleets) only when **both**
///    `controls.land_slider` and `controls.naval_slider` exist.
pub fn written_slider_commits(country: Tag, sliders: EconomySliders, controls: EconomyControlSlots) -> Vec<String> {
    let mut commands = Vec::with_capacity(4);
    if controls.colonial_slider {
        commands.push(written_colonial_maintenance(country, sliders.colonies.raw()));
    }
    if controls.corruption_slider {
        commands.push(written_root_out_corruption(country, sliders.corruption.raw()));
    }
    if controls.missionary_slider {
        commands.push(written_missionary_maintenance(country, sliders.missionaries.raw()));
    }
    if controls.has_both_land_and_naval_sliders() {
        commands.push(written_army_fleet_maintenance(country, sliders.armies.raw(), sliders.fleets.raw()));
    }
    commands
}

// ============================================================================
// Part 2: War taxes command serialization and simulation-side state & tooltip
// ============================================================================

/// Written `raise_war_taxes` command (`token 0x382d`): `members` tuple carrying
/// `tag` and `raise` (`yes` to raise, `no` to lower). Shared by `capabilities`
/// and simulation/render dispatch.
pub fn written_war_taxes(tag: Tag, raise: bool) -> String {
    write("raise_war_taxes", Block::new().block("members", Block::new().tag("dummy", tag.letters()).word("dummy", if raise { "yes" } else { "no" })))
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

/// Main and delayed game text for the economy page's `raise_wartaxes` button (`0xec3440`–`0xec367c`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WarTaxesTooltip {
    /// Main tooltip (`DOMESTIC_WAR_TAXES`).
    pub main: GameText,
    /// Detailed effects and monthly cost tooltip (`WAR_TAXES_TOOLTIP_START`,
    /// static `war_taxes` modifier lines, paragraph break, and
    /// `WAR_TAXES_TOOLTIP_COST` with `COST`, `VAL`, and `MODIFIERS`).
    pub delayed: GameText,
}

/// Simulation-side state of war taxes for a resolved acting country.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WarTaxesActorState {
    /// Canonical country in view or the player's own country, including O00.
    pub actor: Tag,
    pub player_tag: Tag,
    /// Only normal countries can issue player toggle commands.
    pub is_normal_country: bool,
    pub session_sender: Option<SessionSender>,
    /// Current war taxes setting (`country + 0xd08 != 0`).
    pub raised: bool,
    /// Explicit target setting a button click for this initial state must send (`!raised`).
    pub intended_toggle: bool,
    /// Button sprite frame (`1` when lowered, `2` when raised; `0xec06ab`).
    pub frame: SpriteFrame,
    /// The game shows the button as enabled even for O00.
    pub eligible: bool,
    /// Monthly military power cost (`0x33ce70(country)`).
    pub monthly_cost: i32,
}

impl WarTaxesActorState {
    /// Whether a normal country can send this change under the command check
    /// (`0xc20f0`: target setting must oppose the current setting).
    pub const fn can_set(&self, desired_raise: bool) -> bool {
        self.is_normal_country && desired_raise != self.raised
    }

    /// Serializes the toggle command targeting `self.actor` for `self.intended_toggle`.
    pub fn written_toggle_command(&self) -> GResult<String> {
        if !self.is_normal_country {
            return fail(Status::NoCountry, "cannot toggle war taxes without a normal acting country");
        }
        Ok(written_war_taxes(self.actor, self.intended_toggle))
    }
}

/// Every successful query resolves a country, including O00 in observe mode.
pub type WarTaxesStatus = WarTaxesActorState;

/// Combined war taxes state and formatted tooltip evaluation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WarTaxesEvaluation {
    pub state: WarTaxesActorState,
    pub tooltip: WarTaxesTooltip,
}

fn read_session_sender(m: &Memory, world: &impl InWorld, explicit_session: Option<GameSession>) -> Option<SessionSender> {
    let session = explicit_session.or_else(|| command_session(m, world).ok())?;
    session.sender(m).ok().map(SessionSender::from_raw)
}

/// Evaluate the button state without building localisation text.
pub fn read_war_taxes_status(m: &Memory, world: &World, session: Option<GameSession>) -> GResult<WarTaxesStatus> {
    let actor_country = country(m, world, world.player.seen_as())?;
    war_taxes_state(m, world, session, actor_country)
}

fn war_taxes_state(m: &Memory, world: &World, session: Option<GameSession>, actor_country: Country) -> GResult<WarTaxesActorState> {
    let canonical_actor = actor_country.tag(m)?;
    let raised = actor_country.war_taxes(m)?;
    let monthly_cost = WAR_TAXES_MONTHLY_COST.call(m, [actor_country.addr()])? as i32;
    Ok(WarTaxesActorState {
        actor: canonical_actor,
        player_tag: world.player.own(),
        is_normal_country: canonical_actor.normal(),
        session_sender: read_session_sender(m, world, session),
        raised,
        intended_toggle: !raised,
        frame: SpriteFrame::from_raw(1 + i32::from(raised)),
        eligible: true,
        monthly_cost,
    })
}

/// Completes a paragraph break in `text` matching `0x1705610`: leaves empty
/// text and text ending with `"\n\n"` unchanged, otherwise appends one or two
/// `'\n'` bytes so `text` ends with `"\n\n"`.
pub fn ensure_paragraph_break(text: &mut Vec<u8>) {
    if text.is_empty() || text.ends_with(b"\n\n") {
        return;
    }
    if !text.ends_with(b"\n") {
        text.push(b'\n');
    }
    text.push(b'\n');
}

/// Evaluates the vanilla `raise_wartaxes` main and delayed `GameText` tooltip
/// (`0xec3463`–`0xec367c`) for `actor_country` with `monthly_cost`.
pub fn format_war_taxes_tooltip(m: &Memory, actor_country: Country, monthly_cost: i32) -> GResult<WarTaxesTooltip> {
    let main = game_string::localized(m, c"DOMESTIC_WAR_TAXES".as_ptr() as usize)?;

    let mut delayed = game_string::localized(m, c"WAR_TAXES_TOOLTIP_START".as_ptr() as usize)?;

    let static_db = m.ptr(m.at(STATIC_MODIFIERS_DB))?;
    if static_db != 0 {
        let war_taxes_mod = m.ptr(static_db + STATIC_WAR_TAXES_MODIFIER)?;
        if war_taxes_mod != 0 {
            let (_, mod_lines) = game_string::written(m, |out| {
                let describe = m.vslot(war_taxes_mod, STATIC_MODIFIER_DESCRIBE_SLOT)?;
                m.call(describe, &[war_taxes_mod, out, 0, 0, 0, RouteOptions::NO_TAG as usize, 0])
            })?;
            delayed.extend_from_slice(&mod_lines);
        }
    }

    let (_, delayed_with_break) = game_string::written(m, |out| -> GResult<()> {
        if !delayed.is_empty() {
            if delayed.len() <= game_string::INLINE {
                unsafe { game_string::set_inline(out as *mut u8, &delayed) };
            } else {
                game_string::append_checked(m, out, &delayed)?;
            }
        }
        COMPLETE_PARAGRAPH_BREAK.call(m, [out])?;
        Ok(())
    })?;
    delayed = delayed_with_break;

    let mod_values = modifiers::values(m, actor_country.addr())?;
    let base_scale = 1000i32;
    let (_, modifier_breakdown) =
        game_string::written(m, |out| FORMAT_MODIFIER_BREAKDOWN.call(m, [mod_values, out, WAR_TAXES_COST_MODIFIER, &base_scale as *const i32 as usize, 0, 0]))?;

    let duration_years = m.i32(m.at(WAR_TAXES_DURATION_DEFINE))?;
    let cost_line = localized(
        m,
        c"WAR_TAXES_TOOLTIP_COST",
        [(c"COST", Value::Integer(monthly_cost)), (c"VAL", Value::Integer(duration_years)), (c"MODIFIERS", Value::Text(&modifier_breakdown))],
    )?;
    delayed.extend_from_slice(cost_line.as_bytes());
    if delayed.last() == Some(&b'\n') {
        delayed.pop();
    }

    Ok(WarTaxesTooltip { main: GameText::from_vec(main)?, delayed: GameText::from_vec(delayed)? })
}

/// Preserve the kind of each substitution. The game's numeric format directives
/// use different precision and colors for whole numbers and thousandths.
pub(crate) enum Value<'a> {
    Integer(i32),
    Float(f32),
    Fixed(i32),
    Text(&'a [u8]),
}

pub(crate) fn localized<const N: usize>(m: &Memory, key: &std::ffi::CStr, values: [(&std::ffi::CStr, Value<'_>); N]) -> GResult<GameText> {
    let mut args = [[0u64; game_string::VALUE / 8]; N];
    let mut constructed = 0;
    let result = (|| -> GResult<GameText> {
        for (arg, (name, value)) in args.iter_mut().zip(values) {
            let at = arg.as_mut_ptr() as usize;
            game_string::VALUE_NEW.call(m, [at])?;
            constructed += 1;
            arg[0] = name.as_ptr() as u64;
            let (kind, offset, number) = match value {
                Value::Integer(n) => (LOC_INT_KIND, LOC_VALUE_INT, n),
                Value::Float(n) => (LOC_FLOAT_KIND, LOC_VALUE_INT, n.to_bits() as i32),
                Value::Fixed(n) => (LOC_FIXED_KIND, LOC_VALUE_FIXED, n),
                Value::Text(bytes) => {
                    arg[LOC_VALUE_KIND / 8] = u64::from(LOC_TEXT_KIND);
                    let string = at + game_string::VALUE_TEXT;
                    if bytes.len() <= game_string::INLINE {
                        unsafe { game_string::set_inline(string as *mut u8, bytes) };
                    } else {
                        game_string::append_checked(m, string, bytes)?;
                    }
                    continue;
                }
            };
            arg[LOC_VALUE_KIND / 8] = u64::from(kind);
            arg[offset / 8] = u64::from(number as u32);
        }
        let (_, bytes) = game_string::written(m, |out| game_string::LOCALIZE_AT.call(m, [out, key.as_ptr() as usize, args.as_mut_ptr() as usize, N]))?;
        Ok(GameText::from_vec(bytes)?)
    })();
    for arg in &mut args[..constructed] {
        game_string::VALUE_DESTROY.call(m, [arg.as_mut_ptr() as usize])?;
    }
    result
}

/// Evaluate state and formatted tooltips even with no country in view.
pub fn evaluate_war_taxes(m: &Memory, world: &World, session: Option<GameSession>) -> GResult<WarTaxesEvaluation> {
    let actor_country = country(m, world, world.player.seen_as())?;
    let state = war_taxes_state(m, world, session, actor_country)?;
    let tooltip = format_war_taxes_tooltip(m, actor_country, state.monthly_cost)?;
    Ok(WarTaxesEvaluation { state, tooltip })
}

#[cfg(test)]
pub(crate) use tests::{setup_pricing_world, ECON_TEST_LOCK};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player;
    use eu4_harmony_core_base::{threads, ThreadRole, WorkSetDomain};
    use eu4_harmony_core_native::{
        mid_hook::MidContext,
        objects::{campaign::tag, CountryManager, CountryTable, World as NativeWorld},
        test_image::{Image, Object as TestObject},
    };
    use std::ffi::CStr;

    pub(crate) static ECON_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn numeric_localisation_preserves_native_kinds_offsets_and_signs() {
        extern "C" fn unused(_: usize) -> usize {
            0
        }
        extern "C" fn inspect(out: usize, _: usize, values: usize, count: usize) -> usize {
            let mut result = Vec::new();
            for i in 0..count {
                let arg = values + i * game_string::VALUE;
                let kind = unsafe { *((arg + 0x28) as *const u8) };
                result.push(kind);
                let number = unsafe { *((arg + if kind == 7 { 0x50 } else { 0x60 }) as *const u32) };
                result.extend_from_slice(&number.to_le_bytes());
            }
            unsafe { game_string::set_inline(out as *mut u8, &result) };
            out
        }
        let image = Image::new();
        image
            .function(game_string::DESTROY_AT.rva(), unused as *const ())
            .function(game_string::VALUE_NEW.rva(), unused as *const ())
            .function(game_string::VALUE_DESTROY.rva(), unused as *const ())
            .function(game_string::LOCALIZE_AT.rva(), inspect as *const ());
        let bytes = localized(image.memory(), c"NUMBERS", [(c"A", Value::Integer(5)), (c"B", Value::Fixed(-1250)), (c"C", Value::Float(1.25))]).unwrap();
        let mut expected = vec![5];
        expected.extend_from_slice(&5i32.to_le_bytes());
        expected.push(7);
        expected.extend_from_slice(&(-1250i32).to_le_bytes());
        expected.push(3);
        expected.extend_from_slice(&1.25f32.to_le_bytes());
        assert_eq!(bytes.as_bytes(), expected);
    }

    struct ThreadRegistration {
        main: u32,
        simulation: u32,
        worker: Option<(usize, WorkSetDomain)>,
        _scope: Option<threads::WorkSetWorkerGuard>,
    }

    impl ThreadRegistration {
        fn enter(role: ThreadRole) -> Self {
            let tid = threads::thread_id();
            let mut guard = Self {
                main: threads::MAIN_THREAD.swap(if role == ThreadRole::Main { tid } else { 0 }, Ordering::SeqCst),
                simulation: threads::SIM_THREAD.swap(if role == ThreadRole::Simulation { tid } else { 0 }, Ordering::SeqCst),
                worker: None,
                _scope: None,
            };
            if matches!(role, ThreadRole::MainParallelWorker | ThreadRole::SimParallelWorker) {
                let domain = WorkSetDomain::of_role(role).unwrap();
                let key = tid as usize;
                assert!(threads::register_work_set(key, domain));
                guard.worker = Some((key, domain));
                guard._scope = threads::enter_work_set_worker(key);
            }
            assert_eq!(threads::current_thread_role(), role);
            guard
        }
    }

    impl Drop for ThreadRegistration {
        fn drop(&mut self) {
            if let Some((key, domain)) = self.worker {
                threads::unregister_work_set(key, domain);
            }
            threads::MAIN_THREAD.store(self.main, Ordering::SeqCst);
            threads::set_sim_thread(self.simulation);
        }
    }

    #[test]
    fn only_sequential_roles_pass_the_default_world_check() {
        let _lock = ECON_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for role in [ThreadRole::Main, ThreadRole::Simulation, ThreadRole::MainParallelWorker, ThreadRole::SimParallelWorker, ThreadRole::Background] {
            let _role = ThreadRegistration::enter(role);
            assert_eq!(crate::can_access_world_here(), role.is_sequential_world());
            assert_eq!(matches!(crate::game(), Err(crate::Fail { status: crate::Status::WrongContext, .. })), !role.is_sequential_world());
        }
    }

    fn make_tag(letters: &[u8; 3], index: i16, kind: u8, valid: bool) -> Tag {
        let mut bytes = [0u8; 8];
        bytes[..3].copy_from_slice(letters);
        let raw = u64::from_le_bytes(bytes) | (index as u16 as u64) << tag::INDEX | (u64::from(kind)) << tag::KIND | (u64::from(valid)) << tag::VALID;
        Tag(raw)
    }

    extern "C" fn fake_colonial_upkeep(_country: usize, out: usize, _text: usize, factor_ptr: usize, _provs: usize) -> usize {
        let factor = unsafe { *(factor_ptr as *const i32) };
        assert_eq!(factor, 1000);
        unsafe { *(out as *mut i32) = 2000 };
        out
    }

    extern "C" fn fake_missionary_upkeep(_country: usize, out: usize, factor_ptr: usize) -> usize {
        let p = unsafe { *(factor_ptr as *const i32) };
        // Base 800/month scaled after monthly conversion.
        unsafe { *(out as *mut i32) = (800 * p) / 1000 };
        out
    }

    extern "C" fn fake_army_upkeep(_country: usize, out_terms: usize, factor_ptr: usize, p4: usize, p5: usize) -> usize {
        assert_eq!((p4, p5), (0, 0));
        let p = unsafe { *(factor_ptr as *const i32) };
        let terms = unsafe { std::slice::from_raw_parts_mut(out_terms as *mut i32, 15) };
        for (idx, slot) in terms.iter_mut().enumerate() {
            *slot = if idx == 0 { 1000 + p * 3 } else { 100 };
        }
        out_terms
    }

    extern "C" fn fake_fleet_upkeep(_country: usize, out: usize, factor_ptr: usize) -> usize {
        // Mutates `*factor_ptr` in place to `500 + p / 2`, matching `0x34b180`.
        let p = unsafe { *(factor_ptr as *const i32) };
        let effective = 500 + p / 2;
        unsafe {
            *(factor_ptr as *mut i32) = effective;
            *(out as *mut i32) = effective * 2;
        }
        out
    }

    pub(crate) fn setup_pricing_world() -> (Image, TestObject, World, Tag) {
        let fra = make_tag(b"FRA", 1, 0, true);
        let hab = make_tag(b"HAB", 2, 0, true);

        let fra_country = TestObject::new(0x2a00)
            .u64(Country::TAG, fra.0)
            .i32(COLONIAL_MAINTENANCE, 500)
            .i32(MISSIONARY_MAINTENANCE, 1000)
            .i32(LAND_MAINTENANCE, 1000)
            .i32(NAVAL_MAINTENANCE, 0);
        let hab_country = TestObject::new(0x2a00)
            .u64(Country::TAG, hab.0)
            .i32(COLONIAL_MAINTENANCE, 1000)
            .i32(MISSIONARY_MAINTENANCE, 0)
            .i32(LAND_MAINTENANCE, 500)
            .i32(NAVAL_MAINTENANCE, 1000);

        let table = TestObject::new(32 * 8).u64(8, fra_country.at() as u64).u64(2 * 8, hab_country.at() as u64);
        let manager = TestObject::new(0x200).points_to(CountryManager::LIST, table).i32(CountryManager::COUNT, 4);
        let native_world = TestObject::new(0x7500).u64(NativeWorld::PLAYER, fra.0);

        // Keep country objects alive inside `manager` via extra pointers past `0x140`.
        let manager = manager.points_to(0x180, fra_country).points_to(0x188, hab_country);
        let root_holder = TestObject::new(0x20).points_to(0, manager).points_to(8, native_world);

        let image = Image::new();
        let mgr_addr = unsafe { *(root_holder.at() as *const usize) };
        let world_addr = unsafe { *((root_holder.at() + 8) as *const usize) };
        let table_addr = unsafe { *((mgr_addr + CountryManager::LIST) as *const usize) };

        image
            .u64(globals::WORLD, world_addr as u64)
            .u64(globals::COUNTRY_MANAGER, mgr_addr as u64)
            .function(COLONIAL_UPKEEP.rva(), fake_colonial_upkeep as *const ())
            .function(MISSIONARY_UPKEEP.rva(), fake_missionary_upkeep as *const ())
            .function(ARMY_UPKEEP_TERMS.rva(), fake_army_upkeep as *const ())
            .function(FLEET_UPKEEP.rva(), fake_fleet_upkeep as *const ());

        let m = image.memory();
        let nw = NativeWorld::from_addr(world_addr).unwrap();
        let w = World { world: nw, date: 0, countries: CountryTable::from_addr(table_addr).unwrap(), player: player::read(m, nw).unwrap() };
        (image, root_holder, w, hab)
    }

    #[test]
    fn economy_pricing_substitutes_four_expenses_even_for_foreign_countries_and_honors_reference_switch() {
        let _guard = ECON_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_economy_simulation();
        reset_expense_substitution_counts();
        TEST_FORCE_REFERENCE_PATH.store(false, Ordering::SeqCst);

        let _role = ThreadRegistration::enter(ThreadRole::Main);
        let (image, _holder, world, hab) = setup_pricing_world();
        let m = image.memory();

        // Seed on opening economy page: FRA settings (500, 1000, 1000, 0).
        // Colonies = 2000 * 500 / 1000 = 1000; Missionaries = 800;
        // Armies = (1000 + 3000) + 14 * 100 = 5400; Fleets = (500 + 0) * 2 = 1000.
        initialize_economy_inputs(m, &world, CountryPageSelection::CLOSED).unwrap();
        let seeded = seed_economy_on_open(m, &world, CountryPageSelection::OPEN_ECONOMY).unwrap().unwrap();
        assert_eq!(seeded, EconomyMaintenancePrices { colonies: 1000, missionaries: 800, armies: 5400, fleets: 1000 });

        // Invoke `EXPENSES_HOOK` directly on a foreign country (`HAB`): must substitute
        // FRA's open economy page prices into expenses 1, 2, 4, 5 without reading any GUI pointers!
        let hab_country = country(m, &world, hab).unwrap();
        let mut expenses = [99i32; 21];
        let mut ctx = unsafe { std::mem::zeroed::<MidContext>() };
        ctx.rsi = hab_country.addr();
        ctx.rdi = expenses.as_mut_ptr() as usize;
        let exit_route = handle_expenses_hook(m, &mut ctx);
        assert_eq!(exit_route, ExpensesRoute::Substituted);
        assert_eq!(ctx.rbp, DIV_1000_MAGIC);
        assert_eq!(expenses[1], 1000);
        assert_eq!(expenses[2], 800);
        assert_eq!(expenses[4], 5400);
        assert_eq!(expenses[5], 1000);
        assert_eq!(expenses[0], 99, "unrelated expense slots stay untouched");
        assert_eq!(expenses[3], 99, "unrelated expense slots stay untouched");

        // Update balance with moved sliders, first with a missing control slot (must skip pricing!).
        let moved = EconomySliders {
            colonies: Permille::new(1000),
            missionaries: Permille::new(250),
            armies: Permille::new(0),
            fleets: Permille::new(1000),
            corruption: Permille::new(500),
        };
        let mut missing_one = EconomyControlSlots::ALL_PRESENT;
        missing_one.naval_text = false;
        let retained = update_economy_balance(m, &world, moved, missing_one, CountryPageSelection::OPEN_ECONOMY).unwrap().unwrap();
        assert_eq!(retained, seeded, "any null slot among the ten must skip pricing");

        // Now with all ten slots present, during a frame inside a day (`world + 0x1e18 = 1`): must skip because `balance_update_seen` was set BEFORE checking slots!
        m.write(world.world.addr() + WORLD_FRAME_INSIDE_DAY, &[1]).unwrap();
        let guarded = update_economy_balance(m, &world, moved, EconomyControlSlots::ALL_PRESENT, CountryPageSelection::OPEN_ECONOMY).unwrap().unwrap();
        assert_eq!(guarded, seeded, "frame inside a day after balance update must skip pricing");

        // Clear frame-inside-a-day byte -> balance update prices the moved sliders!
        m.write(world.world.addr() + WORLD_FRAME_INSIDE_DAY, &[0]).unwrap();
        let updated = update_economy_balance(m, &world, moved, EconomyControlSlots::ALL_PRESENT, CountryPageSelection::OPEN_ECONOMY).unwrap().unwrap();
        assert_eq!(updated, EconomyMaintenancePrices { colonies: 2000, missionaries: 200, armies: 2400, fleets: 2000 });

        // Switching away from tab 0 or closing the country window routes `EXPENSES_HOOK` to `CountrySettings`.
        update_country_page_selection(CountryPageSelection::open(CountryPageIndex::try_from_u8(3).unwrap())).unwrap();
        let exit_other_tab = handle_expenses_hook(m, &mut ctx);
        assert_eq!(exit_other_tab, ExpensesRoute::CountrySettings, "non-economy tab must take CountrySettings branch");

        // Reference path (`drawing-thread`) records observations with ZERO replacements and takes `Native`.
        reset_expense_substitution_counts();
        TEST_FORCE_REFERENCE_PATH.store(true, Ordering::SeqCst);
        let exit_ref = handle_expenses_hook(m, &mut ctx);
        TEST_FORCE_REFERENCE_PATH.store(false, Ordering::SeqCst);
        assert_eq!(exit_ref, ExpensesRoute::Native);
        assert_eq!(ctx.rax, world.world.addr());
        assert_eq!(expense_substitution_counts(), ExpenseHookCounts { observations: 1, ..Default::default() });
    }

    #[test]
    fn expense_routes_follow_authorization_and_thread_domain() {
        use ThreadRole::*;
        let _lock = ECON_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (image, _holder, world, _) = setup_pricing_world();
        let m = image.memory();
        let mut ctx = unsafe { std::mem::zeroed::<MidContext>() };
        let mut expenses = [0i32; 21];
        ctx.rdi = expenses.as_mut_ptr() as usize;
        for (initialized, authorized, reference) in [(false, false, false), (true, false, false), (false, true, false), (true, true, true)] {
            reset_economy_simulation();
            reset_expense_substitution_counts();
            if initialized {
                initialize_economy_inputs(m, &world, CountryPageSelection::OPEN_ECONOMY).unwrap();
            }
            set_economy_simulation_authorized(authorized);
            let snapshot = current_economy_snapshot();
            assert_eq!(snapshot.initialized, initialized);
            assert_eq!(snapshot.authorized, authorized);
            assert_eq!(snapshot.substitute_active, authorized && initialized);
            for role in [Main, MainParallelWorker, Background, Simulation, SimParallelWorker] {
                let _guard = ThreadRegistration::enter(role);
                ctx.rbp = 0;
                ctx.rax = 0;
                TEST_FORCE_REFERENCE_PATH.store(reference, Ordering::SeqCst);
                let route = handle_expenses_hook(m, &mut ctx);
                TEST_FORCE_REFERENCE_PATH.store(false, Ordering::SeqCst);
                if role.in_simulation_domain() {
                    assert_eq!(route, ExpensesRoute::CountrySettings);
                    assert_eq!(ctx.rbp, DIV_1000_MAGIC);
                } else {
                    assert_eq!(route, ExpensesRoute::Native);
                    assert_eq!(ctx.rax, world.world.addr());
                }
            }
            let uninitialized_fallbacks = if authorized && !initialized { 5 } else { 0 };
            assert_eq!(expense_substitution_counts(), ExpenseHookCounts { observations: 5, replacements: 0, uninitialized_fallbacks });
        }
        reset_expense_substitution_counts();
        for role in [Main, MainParallelWorker, Simulation, SimParallelWorker, Background] {
            let _guard = ThreadRegistration::enter(role);
            expenses.fill(0);
            let route = handle_expenses_hook(m, &mut ctx);
            if role == Background {
                assert_eq!(route, ExpensesRoute::Native);
                assert_eq!(expenses, [0; 21]);
            } else {
                assert_eq!(route, ExpensesRoute::Substituted);
                assert_eq!(&expenses[..6], &[0, 1000, 800, 0, 5400, 1000]);
            }
        }
        assert_eq!(expense_substitution_counts(), ExpenseHookCounts { observations: 5, replacements: 4, uninitialized_fallbacks: 0 });
        reset_economy_simulation();
    }

    #[test]
    fn unreadable_frame_flag_withdraws_seeded_prices() {
        let _lock = ECON_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (image, _holder, world, _) = setup_pricing_world();
        let m = image.memory();
        let open = CountryPageSelection::OPEN_ECONOMY;
        let sliders = EconomySliders::default();
        // The test image reserves its first pages without committing them.
        let unreadable = World { world: NativeWorld::from_addr(m.base).unwrap(), ..world };
        assert!(m.u8(unreadable.world.addr() + WORLD_FRAME_INSIDE_DAY).is_err());
        for action in [EconomyPreviewAction::RowRefresh(sliders), EconomyPreviewAction::BalanceUpdate { sliders, controls: EconomyControlSlots::ALL_PRESENT }] {
            assert!(initialize_economy_inputs(m, &world, open).unwrap().substitute_active);
            assert!(apply_economy_preview(m, &unreadable, open, action).is_err());
            assert!(!current_economy_snapshot().substitute_active);
        }
        reset_economy_simulation();
    }

    #[test]
    fn previews_require_entry_and_only_publish_complete_prices() {
        use EconomyPreviewAction::*;
        let _lock = ECON_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (image, _holder, world, _) = setup_pricing_world();
        let m = image.memory();
        let open = CountryPageSelection::OPEN_ECONOMY;
        let sliders = EconomySliders::default();
        let balance = BalanceUpdate { sliders, controls: EconomyControlSlots::ALL_PRESENT };
        reset_economy_simulation();
        for action in [SelectionOnly, PageRecreated, OpenSeed, RowRefresh(sliders), balance] {
            assert_eq!(apply_economy_preview(m, &world, open, action).unwrap_err().status, Status::NotReady);
        }
        assert_eq!(update_country_page_selection(open).unwrap_err().status, Status::NotReady);
        assert_eq!(clear_economy_reentry_guard().unwrap_err().status, Status::NotReady);
        assert_eq!(current_economy_snapshot(), EconomyPriceSnapshot::default());
        let seed = initialize_economy_inputs(m, &world, open).unwrap();
        assert!(seed.initialized && seed.authorized && seed.substitute_active);
        let moved = apply_economy_preview(m, &world, open, balance).unwrap();
        assert_ne!(moved.prices, seed.prices);
        m.write(world.world.addr() + WORLD_FRAME_INSIDE_DAY, &[1]).unwrap();
        let bad = World { player: player::Player::Plays(Tag(0)), ..world };
        assert_eq!(refresh_economy_rows(m, &bad, sliders, open).unwrap(), Some(moved.prices));
        assert_eq!(apply_economy_preview(m, &world, open, OpenSeed).unwrap(), seed);
        assert!(initialized_state().unwrap().balance_update_seen);
        apply_economy_preview(m, &world, open, PageRecreated).unwrap();
        assert!(!initialized_state().unwrap().balance_update_seen);
        assert_eq!(refresh_economy_rows(m, &bad, sliders, open).unwrap_err().status, Status::NotFound);
        let failed = current_economy_snapshot();
        assert!(!failed.substitute_active);
        assert!(!initialized_state().unwrap().has_prices);
        assert_eq!(failed.prices, seed.prices);
        assert_ne!(failed.prices, EconomyMaintenancePrices::ROW_REFRESH_TEMPORARY);
        // Observe the publication inside native pricing, before it returns.
        static DURING_PRICING: Mutex<Option<EconomyPriceSnapshot>> = Mutex::new(None);
        extern "C" fn observe_pricing(actor: usize, out: usize, factor: usize) -> usize {
            let snapshot = std::thread::spawn(current_economy_snapshot).join().unwrap();
            *DURING_PRICING.lock().unwrap() = Some(snapshot);
            fake_fleet_upkeep(actor, out, factor)
        }
        image.function(FLEET_UPKEEP.rva(), observe_pricing as *const ());
        assert_eq!(apply_economy_preview(m, &world, open, RowRefresh(sliders)).unwrap(), moved);
        assert_eq!(DURING_PRICING.lock().unwrap().take(), Some(failed));
        reset_economy_simulation();
    }

    #[test]
    fn page_indices_and_fixed_point_values_preserve_native_boundaries() {
        assert_eq!(CountryPageIndex::try_from_i32(-1), None);
        assert_eq!(CountryPageIndex::try_from_u32(14), None);
        assert_eq!(CountryPageIndex::try_from_usize(13).unwrap().as_u8(), 13);
        assert_eq!(CountryPageSelection::CLOSED.selected_page, None);
        assert_eq!(Permille::from_slider_float(f32::NAN), Permille::ZERO);
        assert_eq!(Permille::from_slider_float(f32::INFINITY), Permille::ZERO);
        assert_eq!(Permille::from_slider_float(-0.2506).raw(), -251);
        assert_eq!(Permille::new(-250).format_fixed(), "-0.250");
        assert_eq!(Permille::FULL.format_fixed(), "1.000");
        assert_eq!(GameText::from_vec(vec![0; MAX_GAME_TEXT_BYTES + 1]).unwrap_err().limit, MAX_GAME_TEXT_BYTES);
    }

    #[test]
    fn slider_commits_preserve_vanilla_order_and_require_both_army_and_fleet_controls() {
        let fra = make_tag(b"FRA", 1, 0, true);
        assert_eq!(slider_float_to_thousandths(0.0), 0);
        assert_eq!(slider_float_to_thousandths(0.5), 500);
        assert_eq!(slider_float_to_thousandths(1.0), 1000);
        assert_eq!(slider_float_to_thousandths(-0.25), -250);

        let sliders = EconomySliders {
            colonies: Permille::new(750),
            missionaries: Permille::new(500),
            armies: Permille::new(1000),
            fleets: Permille::new(250),
            corruption: Permille::new(125),
        };
        let full = written_slider_commits(fra, sliders, EconomyControlSlots::ALL_PRESENT);
        assert_eq!(
            full,
            vec![
                r#"change_colonial_maintenance={ country="FRA" colonial_maintenance=0.750 }"#,
                r#"root_out_corruption_command={ country="FRA" slider=0.125 }"#,
                r#"change_missionary_maintenance={ country="FRA" missionary_maintenance=0.500 }"#,
                r#"change_maintenance={ country="FRA" land_maintenance=1.000 naval_maintenance=0.250 }"#,
            ]
        );

        // Missing naval slider suppresses the combined army/fleet command while keeping the first three.
        let mut no_naval = EconomyControlSlots::ALL_PRESENT;
        no_naval.naval_slider = false;
        let partial = written_slider_commits(fra, sliders, no_naval);
        assert_eq!(partial.len(), 3);
        assert!(partial.iter().all(|c| !c.starts_with("change_maintenance=")));
    }

    #[test]
    fn war_taxes_distinguishes_observe_mode_country_in_view_from_session_sender_and_formats_tooltip() {
        let _guard = ECON_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        extern "C" fn fake_str_append(s: usize, bytes: usize, count: usize) -> usize {
            let cur = unsafe { game_string::text(s as *const u8) };
            let extra = unsafe { std::slice::from_raw_parts(bytes as *const u8, count) };
            let mut combined = Vec::with_capacity(cur.len() + extra.len());
            combined.extend_from_slice(cur);
            combined.extend_from_slice(extra);
            unsafe {
                let cap = *((s + game_string::CAPACITY) as *const usize);
                if cap > game_string::INLINE {
                    let old_ptr = *(s as *const *mut u8);
                    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(old_ptr, cap + 1)));
                }
                if combined.len() <= game_string::INLINE {
                    *((s + game_string::CAPACITY) as *mut usize) = game_string::INLINE;
                    game_string::set_inline(s as *mut u8, &combined);
                } else {
                    let new_cap = combined.len();
                    let mut buf = vec![0u8; new_cap + 1].into_boxed_slice();
                    buf[..new_cap].copy_from_slice(&combined);
                    let raw = Box::into_raw(buf) as *mut u8;
                    *(s as *mut *mut u8) = raw;
                    *((s + 0x10) as *mut usize) = new_cap;
                    *((s + game_string::CAPACITY) as *mut usize) = new_cap;
                }
            }
            s
        }
        extern "C" fn fake_str_destroy(s: usize) -> usize {
            unsafe {
                let cap = *((s + game_string::CAPACITY) as *const usize);
                if cap > game_string::INLINE {
                    let ptr = *(s as *const *mut u8);
                    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, cap + 1)));
                }
                *((s + game_string::CAPACITY) as *mut usize) = game_string::INLINE;
                game_string::truncate(s as *mut u8, 0);
            }
            0
        }
        extern "C" fn fake_val_new(slot: usize) -> usize {
            unsafe {
                std::ptr::write_bytes(slot as *mut u8, 0, game_string::VALUE);
                *((slot + 0x20) as *mut usize) = game_string::INLINE;
                *((slot + game_string::VALUE_TEXT + game_string::CAPACITY) as *mut usize) = game_string::INLINE;
            }
            slot
        }
        extern "C" fn fake_val_destroy(slot: usize) -> usize {
            fake_str_destroy(slot + game_string::VALUE_TEXT);
            0
        }
        extern "C" fn fake_war_taxes_cost(_country: usize) -> usize {
            45
        }
        extern "C" fn fake_paragraph_break(s: usize) -> usize {
            let mut cur = unsafe { game_string::text(s as *const u8) }.to_vec();
            let before = cur.len();
            ensure_paragraph_break(&mut cur);
            if cur.len() > before {
                fake_str_append(s, cur[before..].as_ptr() as usize, cur.len() - before);
            }
            0
        }
        extern "C" fn fake_static_describe(_self: usize, out: usize) -> usize {
            unsafe { game_string::set_inline(out as *mut u8, b"\n-15% Maint") };
            out
        }
        extern "C" fn fake_country_mods(mods_field: usize) -> usize {
            mods_field
        }
        extern "C" fn fake_mod_breakdown(_vals: usize, out: usize) -> usize {
            unsafe { game_string::set_inline(out as *mut u8, b"Idea: -10%") };
            out
        }
        extern "C" fn fake_localize(out: usize, key: usize, values: usize, count: usize) -> usize {
            let k = unsafe { CStr::from_ptr(key as *const i8) }.to_str().unwrap();
            let text: &[u8] = match k {
                "DOMESTIC_WAR_TAXES" => b"\xa7YWar Taxes\xa7!",
                "WAR_TAXES_TOOLTIP_START" => b"Effects:",
                "WAR_TAXES_TOOLTIP_COST" => {
                    assert_eq!(count, 3);
                    let cost = unsafe { *((values + LOC_VALUE_INT) as *const i32) };
                    let years = unsafe { *((values + game_string::VALUE + LOC_VALUE_INT) as *const i32) };
                    let mods = unsafe { game_string::text((values + 2 * game_string::VALUE + game_string::VALUE_TEXT) as *const u8) };
                    assert_eq!(cost, 45);
                    assert_eq!(years, 2);
                    assert_eq!(mods, b"Idea: -10%");
                    b"45 MIL / 2y\n"
                }
                other => panic!("unexpected key {other}"),
            };
            unsafe { game_string::set_inline(out as *mut u8, text) };
            out
        }

        let obs = make_tag(b"O00", 6, NativeWorld::OBSERVE, true);
        let tur = make_tag(b"TUR", 5, 0, true);
        let none = make_tag(b"---", 0, 0, false);

        let tur_country = TestObject::new(0x2a00).u64(Country::TAG, tur.0).u8(Country::WAR_TAXES, 1);
        let own_country = TestObject::new(0x2a00).u64(Country::TAG, obs.0).i32(COLONIAL_MAINTENANCE, 750);
        let table = TestObject::new(16 * 8).u64(5 * 8, tur_country.at() as u64).u64(6 * 8, own_country.at() as u64);
        let manager = TestObject::new(0x160).u64(CountryManager::LIST, table.at() as u64).i32(CountryManager::COUNT, 8);

        let static_vtable = TestObject::new(0x60).u64(STATIC_MODIFIER_DESCRIBE_SLOT, fake_static_describe as *const () as usize as u64);
        let static_mod = TestObject::new(0x20).u64(0, static_vtable.at() as u64);
        let static_db = TestObject::new(0x600).u64(STATIC_WAR_TAXES_MODIFIER, static_mod.at() as u64);

        let session_obj = TestObject::new(0x100).i32(GameSession::SENDER, 77);
        let session = GameSession::from_addr(session_obj.at()).unwrap();

        let image = Image::new();
        game_string::APPEND.slot().store(fake_str_append as *const () as usize, Ordering::SeqCst);
        image
            .u64(globals::COUNTRY_MANAGER, manager.at() as u64)
            .u64(STATIC_MODIFIERS_DB, static_db.at() as u64)
            .i32(WAR_TAXES_DURATION_DEFINE, 2)
            .function(game_string::DESTROY_AT.rva(), fake_str_destroy as *const ())
            .function(game_string::VALUE_NEW.rva(), fake_val_new as *const ())
            .function(game_string::VALUE_DESTROY.rva(), fake_val_destroy as *const ())
            .function(game_string::LOCALIZE_AT.rva(), fake_localize as *const ())
            .function(WAR_TAXES_MONTHLY_COST.rva(), fake_war_taxes_cost as *const ())
            .function(COMPLETE_PARAGRAPH_BREAK.rva(), fake_paragraph_break as *const ())
            .function(modifiers::OF_COUNTRY.rva(), fake_country_mods as *const ())
            .function(FORMAT_MODIFIER_BREAKDOWN.rva(), fake_mod_breakdown as *const ());
        let m = image.memory();

        // 1. Observe mode WITH `TUR` in view and session sender = 77:
        let world_in_view = TestObject::new(0x2500).u64(NativeWorld::PLAYER, obs.0).u64(NativeWorld::IN_VIEW, tur.0);
        let nw1 = NativeWorld::from_addr(world_in_view.at()).unwrap();
        let w1 = World { world: nw1, date: 0, countries: CountryTable::from_addr(table.at()).unwrap(), player: player::read(m, nw1).unwrap() };
        let eval = evaluate_war_taxes(m, &w1, Some(session)).unwrap();
        let active = &eval.state;
        assert_eq!(active.player_tag, obs);
        assert!(active.is_normal_country);
        assert_eq!(active.actor, tur);
        assert_eq!(active.session_sender, Some(SessionSender::from_raw(77)));
        assert_ne!(active.actor.index() as i32, active.session_sender.unwrap().to_raw());
        assert!(active.raised);
        assert!(!active.intended_toggle);
        assert_eq!(active.frame.to_raw(), 2);
        assert!(active.eligible);
        assert_eq!(active.monthly_cost, 45);
        assert!(active.can_set(false) && !active.can_set(true));
        assert_eq!(active.written_toggle_command().unwrap(), r#"raise_war_taxes={ members={ dummy="TUR" dummy=no } }"#);
        let tip = eval.tooltip;
        assert_eq!(tip.main.as_bytes(), b"\xa7YWar Taxes\xa7!");
        assert_eq!(tip.delayed.as_bytes(), b"Effects:\n-15% Maint\n\n45 MIL / 2y");

        // 2. Observe mode WITHOUT country in view:
        let world_no_view = TestObject::new(0x2500).u64(NativeWorld::PLAYER, obs.0).u64(NativeWorld::IN_VIEW, none.0);
        let nw2 = NativeWorld::from_addr(world_no_view.at()).unwrap();
        let w2 = World { world: nw2, date: 0, countries: CountryTable::from_addr(table.at()).unwrap(), player: player::read(m, nw2).unwrap() };
        let eval_none = evaluate_war_taxes(m, &w2, Some(session)).unwrap();
        assert_eq!(eval_none.state.actor, obs);
        assert_eq!(eval_none.state.player_tag, obs);
        assert!(!eval_none.state.is_normal_country);
        assert!(eval_none.state.eligible);
        assert!(!eval_none.state.can_set(true));
        assert_eq!(eval_none.state.written_toggle_command().unwrap_err().status, Status::NoCountry);
        assert_eq!(eval_none.state.frame.to_raw(), 1);
        assert_eq!(eval_none.state.session_sender.unwrap().to_raw(), 77);
        assert_eq!(eval_none.state, read_war_taxes_status(m, &w2, Some(session)).unwrap());
        assert_eq!(eval_none.tooltip, tip);

        image
            .function(COLONIAL_UPKEEP.rva(), fake_colonial_upkeep as *const ())
            .function(MISSIONARY_UPKEEP.rva(), fake_missionary_upkeep as *const ())
            .function(ARMY_UPKEEP_TERMS.rva(), fake_army_upkeep as *const ())
            .function(FLEET_UPKEEP.rva(), fake_fleet_upkeep as *const ());
        let seeded = initialize_economy_inputs(m, &w2, CountryPageSelection::OPEN_ECONOMY).unwrap();
        assert!(seeded.substitute_active);
        assert_eq!(seeded.prices.colonies, 1500);
        reset_economy_simulation();
    }
}
