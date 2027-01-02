//! Strongly typed handles for the campaign world (`CWorld`) and country
//! manager (`CCountryManager`) singletons.
pub use super::generated::world::*;
use crate::{
    layout::{self, PtrVec},
    memory::Memory,
    objects::{campaign::globals, country::Country, province::Province},
    points::{GameFunction, Point},
};
use eu4_harmony_core_base::Result;

impl Outliner {
    pub const CATEGORY_COUNT: usize = 0x1a;
    pub const VIEW_EMPTIED: usize = 0x48;

    /// Returns the typed handle for category `index` (`0..CATEGORY_COUNT`).
    #[inline(always)]
    pub const fn category(self, index: usize) -> Option<OutlinerCategory> {
        if index >= Self::CATEGORY_COUNT {
            return None;
        }
        match index.checked_mul(OutlinerCategory::SIZE) {
            Some(off) => match self.categories_addr().checked_add(off) {
                Some(addr) => OutlinerCategory::from_addr(addr),
                None => None,
            },
            None => None,
        }
    }
}

impl InGameIdler {
    /// Vtable offset of the refresh method.
    pub const REFRESH: usize = 0xc8;
    /// Vtable offset of the method returning the session ([`super::GameSession`]).
    pub const SESSION: usize = 0x80;
    /// Vtable offset of `CInGameIdler::ShowEvent`.
    pub const SHOW_EVENT: usize = 0x108;
    /// Vtable offset of a popup window's `Update` method answering whether it stays.
    pub const POPUP_UPDATE: usize = 0x18;
    /// Session-scoped interface windows allocated by rebuild (`0x81af10`) and
    /// never freed by `CInGameIdler`'s destructor.
    pub const SESSION_WINDOWS: [usize; 19] =
        [0x12e0, 0x558, 0x1450, 0x11b8, 0x11b0, 0x1b80, 0x5ba0, 0x1280, 0x1288, 0x1290, 0x1270, 0x1278, 0x12c0, 0x12a8, 0x12b0, 0x1228, 0x1230, 0x1408, 0x1458];
    /// Releases the outliner: `(outliner)`.
    pub const LET_OUTLINER_GO: GameFunction<1> = GameFunction::at(0x81dc30);
    /// Releases the map modes panel: `(panel)`.
    pub const LET_MAP_MODES_GO: GameFunction<1> = GameFunction::at(0x81de20);
    /// `(map_manager, window)`: removes a window from [`Self::WINDOWS`].
    pub const TAKE_WINDOW_OFF: GameFunction<2> = GameFunction::at(0x6ecc80);
    /// Session-scoped objects released via dedicated teardown functions.
    pub const SESSION_OBJECTS: [(usize, GameFunction<1>); 2] = [(0x1418, Self::LET_OUTLINER_GO), (0x2448, Self::LET_MAP_MODES_GO)];
    /// Byte size of [`Self::MESSAGE_ICON_HOLDER`].
    pub const MESSAGE_ICON_HOLDER_SIZE: usize = 0x7000;
}

impl Achievements {
    /// Offsets of all three achievement ID vectors on [`Achievements`].
    pub const LISTS: [usize; 3] = [Self::WHEN_POSSIBLE, Self::WHEN_NOT, Self::COMPLETED];
    /// Empty country tag (`"---\0\0\0\0\0"`) written into [`Self::PLAYER_TAG`] at reset.
    pub const EMPTY_PLAYER_TAG: u64 = u64::from_le_bytes(*b"---\0\0\0\0\0");

    /// Reads the live global achievements manager pointer from [`globals::ACHIEVEMENTS`].
    #[inline]
    pub fn current(m: &Memory) -> Result<Option<Self>> {
        Ok(Self::from_addr(m.ptr(m.at(globals::ACHIEVEMENTS))?))
    }
}

impl ReligionStates {
    /// Returns the state record for zero-based religion slot `index`.
    #[inline]
    pub fn get(self, m: &Memory, index: usize) -> Result<Option<ReligionState>> {
        let base = self.data(m)?;
        if base == 0 {
            return Ok(None);
        }
        let addr = index.checked_mul(ReligionState::SIZE).and_then(|off| base.checked_add(off)).ok_or_else(|| "religion state address overflow".to_string())?;
        Ok(ReligionState::from_addr(addr))
    }
}

impl CountryTable {
    /// Reads the country handle at tag `index`, returning `None` for null slots.
    #[inline]
    pub fn get(self, m: &Memory, index: usize) -> Result<Option<Country>> {
        let addr = index.checked_mul(8).and_then(|off| self.addr().checked_add(off)).ok_or_else(|| "country table index overflow".to_string())?;
        Ok(Country::from_addr(m.ptr(addr)?))
    }

    /// Reads the country handle at tag `index` directly without SEH overhead.
    ///
    /// # Safety
    /// `self` must point to a valid country pointer array with at least `index + 1` slots.
    #[inline(always)]
    pub unsafe fn get_raw(self, index: usize) -> Option<Country> {
        Country::from_addr(unsafe { std::ptr::read_unaligned((self.addr() + index * 8) as *const usize) })
    }
}

impl CountryManager {
    /// Reads the global country manager singleton, returning `None` if null.
    #[inline]
    pub fn current(m: &Memory) -> Result<Option<Self>> {
        Ok(Self::from_addr(m.ptr(m.at(globals::COUNTRY_MANAGER))?))
    }

    /// Reads the global country manager singleton without SEH overhead.
    ///
    /// # Safety
    /// `m.at(globals::COUNTRY_MANAGER)` must be a valid, readable global slot in live game memory.
    #[inline(always)]
    pub unsafe fn current_raw(m: &Memory) -> Option<Self> {
        Self::from_addr(unsafe { std::ptr::read_unaligned(m.at(globals::COUNTRY_MANAGER) as *const usize) })
    }

    /// Reads every slot in the country table through SEH-guarded [`Memory`],
    /// preserving tag indices as `Option<Country>`.
    #[inline]
    pub fn countries(self, m: &Memory, most: usize) -> Result<Vec<Option<Country>>> {
        self.array().slots(m, most)
    }

    /// Reads `(data_ptr, count)` from the embedded `CArray<CCountry*>` without SEH overhead.
    ///
    /// # Safety
    /// `self` must point to a live, readable `CCountryManager`.
    #[inline(always)]
    pub unsafe fn list_and_count_raw(self) -> Option<(usize, usize)> {
        unsafe { self.array().raw_bounds() }
    }

    /// Returns a zero-copy slice over the country table without SEH overhead.
    ///
    /// # Safety
    /// `self` must point to a live `CCountryManager` whose backing array stays valid while the returned slice is in use.
    #[inline(always)]
    pub unsafe fn countries_raw(&self) -> &[Option<Country>] {
        unsafe { layout::raw_carray_slice(self.array().addr()) }
    }
}

impl World {
    /// Byte offset of the player tag's kind byte (`Self::PLAYER + 6`).
    pub const PLAYER_KIND: usize = Self::PLAYER + 6;
    /// Tag kind of the observer tag `O00` (same as `tag::REBELS`).
    pub const OBSERVE: u8 = 7;
    /// Byte offset of the `in_view` tag's validity byte (`Self::IN_VIEW + 7`).
    pub const IN_VIEW_VALID: usize = Self::IN_VIEW + 7;

    /// Address of the embedded game date field (`+0x1dd0`).
    #[inline(always)]
    pub const fn date_addr(self) -> usize {
        self.addr() + Self::DATE
    }

    /// Reads the global `CWorld` singleton, returning `None` if null.
    #[inline]
    pub fn current(m: &Memory) -> Result<Option<Self>> {
        Ok(Self::from_addr(m.ptr(m.at(globals::WORLD))?))
    }

    /// Reads the global `CWorld` singleton without SEH overhead.
    ///
    /// # Safety
    /// `m.at(globals::WORLD)` must be a valid, readable global slot in live game memory.
    #[inline(always)]
    pub unsafe fn current_raw(m: &Memory) -> Option<Self> {
        Self::from_addr(unsafe { std::ptr::read_unaligned(m.at(globals::WORLD) as *const usize) })
    }

    /// Typed view of the province pointer vector (`0x1c90..0x1c98`).
    #[inline(always)]
    pub const fn province_slots_vec(self) -> PtrVec<Province> {
        match self.addr().checked_add(Self::PROVINCE_SLOTS_BEGIN) {
            Some(addr) => match core::num::NonZeroUsize::new(addr) {
                Some(nz) => PtrVec::new(nz),
                None => panic!("province_slots_vec address is null"),
            },
            None => panic!("province_slots_vec address overflow"),
        }
    }

    /// Typed view of the all-countries pointer vector (`0x1ce8..0x1cf0`).
    #[inline(always)]
    pub const fn all_countries_vec(self) -> PtrVec<Country> {
        match self.addr().checked_add(Self::ALL_COUNTRIES_BEGIN) {
            Some(addr) => match core::num::NonZeroUsize::new(addr) {
                Some(nz) => PtrVec::new(nz),
                None => panic!("all_countries_vec address is null"),
            },
            None => panic!("all_countries_vec address overflow"),
        }
    }

    /// Reads the province pointer vector (`0x1c90..0x1c98`) through SEH-guarded [`Memory`].
    #[inline]
    pub fn province_slots(self, m: &Memory, most: usize) -> Result<Vec<Option<Province>>> {
        self.province_slots_vec().slots(m, most)
    }

    /// Returns a zero-copy slice over the province pointer vector (`0x1c90..0x1c98`).
    ///
    /// # Safety
    /// `self` must point to a live `CWorld` whose province pointer vector stays valid while the returned slice is in use.
    #[inline(always)]
    pub unsafe fn province_slots_raw(&self) -> &[Option<Province>] {
        unsafe { layout::raw_ptr_vec_slice(self.province_slots_vec().addr()) }
    }

    /// Reads the all-countries pointer vector (`0x1ce8..0x1cf0`) through SEH-guarded [`Memory`].
    #[inline]
    pub fn all_countries(self, m: &Memory, most: usize) -> Result<Vec<Option<Country>>> {
        self.all_countries_vec().slots(m, most)
    }

    /// Returns a zero-copy slice over the all-countries pointer vector (`0x1ce8..0x1cf0`).
    ///
    /// # Safety
    /// `self` must point to a live `CWorld` whose all-countries vector stays valid while the returned slice is in use.
    #[inline(always)]
    pub unsafe fn all_countries_raw(&self) -> &[Option<Country>] {
        unsafe { layout::raw_ptr_vec_slice(self.all_countries_vec().addr()) }
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x13c29dfusize, "48 8b 82 98 1c 00 00 48 2b 82 90 1c 00 00 48 c1 f8 03", "world province pointer vector")
            .uses(&[World::PROVINCE_SLOTS_BEGIN, World::PROVINCE_SLOTS_END]),
        Point::keep(0x13c2b5busize, "49 8b 80 f0 1c 00 00 49 2b 80 e8 1c 00 00 48 c1 f8 03", "world country pointer vector")
            .uses(&[World::ALL_COUNTRIES_BEGIN, World::ALL_COUNTRIES_END]),
    ]
}
