//! Strongly typed handle for provinces (`CProvince`).
pub use super::generated::province::*;
use crate::{memory::Memory, objects::campaign::globals};
use eu4_harmony_core_base::Result;

impl ModifierSet {
    /// Byte size of one `(modifier_id: i32, value: i32)` pair in [`Self::PAIRS`].
    pub const PAIR: usize = ModifierPair::SIZE;
    /// Sentinel modifier index marking an unused slot when [`Self::BY_MODIFIER`] is set.
    pub const NONE: i32 = 0x286;
}

impl Building {
    pub fn is_goods_manufactory(self, m: &Memory) -> Result<bool> {
        Ok(self.manufactory_goods_count(m)? > 0 && self.not_generic_manufactory(m)? == 0)
    }
}

impl Adjacency {
    pub const LAND: i32 = 0;
    pub const STRAIT: i32 = 1;
    pub const RIVER: i32 = 2;
    pub const CANAL: i32 = 4;

    /// Returns the adjacency record at `index` inside a `ProvinceGeometry::ADJACENT` buffer.
    #[inline(always)]
    pub const fn at_index(base: usize, index: usize) -> Option<Self> {
        if base == 0 {
            return None;
        }
        match index.checked_mul(Self::SIZE) {
            Some(off) => match base.checked_add(off) {
                Some(addr) => Self::from_addr(addr),
                None => None,
            },
            None => None,
        }
    }
}

impl ProvinceGeometry {
    pub const LAND: u8 = 8;
    pub const LAKE: u8 = 0x10;
    pub const IMPASSABLE: u8 = 8;
}

impl Institution {
    /// Offset of the database's vector (`begin`, `end`) of pointers to institutions.
    pub const DATABASE_LIST: usize = InstitutionDatabase::INSTITUTIONS;
}

impl GreatProjectDef {
    pub const CANAL: u8 = 1;
}

impl Map {
    /// Reads the global map singleton, returning `None` if null.
    #[inline]
    pub fn current(m: &Memory) -> Result<Option<Self>> {
        Ok(Self::from_addr(m.ptr(m.at(globals::MAP))?))
    }
}

impl Province {
    pub const HIDDEN_BIT: u8 = 2;
    pub const FOGGED_BIT: u8 = 0x20;
    pub const UNDISCOVERED_BIT: u8 = 0x10;
    pub const BUILDING_SLOT: usize = BuildingSlot::SIZE;
    pub const MOTHBALLED: u8 = 2;
    pub const VALID: usize = Culture::VALID;
    pub const TRADE_COMPANY_BIT: u8 = 4;
    pub const CITY_BIT: u8 = 0x10;
    pub const HISTORY_ENTRY_DATE: usize = HistoryEntry::DATE;
    pub const HISTORY_ENTRY_TAG: usize = HistoryEntry::TAG;

    /// Returns the province at `index` inside a contiguous `World::PROVINCES` array,
    /// returning `None` on null base or address overflow.
    #[inline(always)]
    pub const fn at_index(array_base: usize, index: usize) -> Option<Self> {
        if array_base == 0 {
            return None;
        }
        match index.checked_mul(Self::SIZE) {
            Some(off) => match array_base.checked_add(off) {
                Some(addr) => Self::from_addr(addr),
                None => None,
            },
            None => None,
        }
    }

    /// Whether this province is a finished city (not a colony) via SEH-guarded [`Memory`].
    #[inline]
    pub fn is_city(self, m: &Memory) -> Result<bool> {
        Ok((self.hidden(m)? & Self::CITY_BIT) != 0)
    }

    /// Whether this province is a finished city without SEH overhead.
    ///
    /// # Safety
    /// `self` must point to a live, readable `CProvince`.
    #[inline(always)]
    pub unsafe fn is_city_raw(self) -> bool {
        (unsafe { self.hidden_raw() } & Self::CITY_BIT) != 0
    }

    /// Whether this province's fort is currently mothballed via SEH-guarded [`Memory`].
    #[inline]
    pub fn is_mothballed(self, m: &Memory) -> Result<bool> {
        Ok(self.mothball(m)? == Self::MOTHBALLED)
    }
}
