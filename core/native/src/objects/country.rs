//! Strongly typed handles for countries (`CCountry`) and their directly
//! referenced sub-objects (`CReligion`, `CTechGroup`, `CTechnology`,
//! `CCountryDiplomacy`).
pub use super::generated::country::*;
use crate::{
    containers,
    layout::{NativeObject, NativeString, PtrList},
    memory::Memory,
    objects::{
        campaign::{globals, Tag},
        list,
        province::ModifierSet,
        world::World,
        UnitTask,
    },
    points::Point,
};
use eu4_harmony_core_base::Result;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Mutex,
};

impl ReligionDatabase {
    /// Reads the live global religions database pointer from [`globals::RELIGIONS`].
    #[inline]
    pub fn current(m: &Memory) -> Result<Option<Self>> {
        Ok(Self::from_addr(m.ptr(m.at(globals::RELIGIONS))?))
    }
}

impl Technology {
    /// Global RVA of the administrative technology category index (`i32`).
    pub const ADM: usize = 0x2340000;
    /// Global RVA of the diplomatic technology category index (`i32`).
    pub const DIP: usize = 0x233fffc;
    /// Global RVA of the military technology category index (`i32`).
    pub const MIL: usize = 0x233fff8;
}

impl Leader {
    /// ID type value stored at [`Self::ID`] for every leader.
    pub const TYPE: u32 = 49;

    /// Calls `CLeader::IsReal` directly through the vtable without SEH overhead.
    ///
    /// # Safety
    /// `self` must point to a live, readable `CLeader` on the game's simulation thread.
    #[inline(always)]
    pub unsafe fn is_real_raw(self) -> Option<bool> {
        let method = unsafe { self.vslot_raw(Self::REAL)? };
        let is_real: unsafe extern "C" fn(usize) -> u8 = unsafe { std::mem::transmute(method) };
        Some(unsafe { is_real(self.addr()) != 0 })
    }
}

impl RouteOptions {
    /// Raw tag bits naming no country (`---`).
    pub const NO_TAG: u64 = 0x2d2d2d;
}

impl ModifierType {
    /// Global vector (`begin`, `end`) of built-in modifier type records.
    pub const TYPES: usize = 0x2358080;
}

impl AgeAbility {
    /// Offset of the database's vector of every age's abilities.
    pub const DATABASE_LIST: usize = AgeDatabase::ABILITIES;
}

impl NamedModifier {
    /// Date threshold (`1.1.1`) at or below which a named modifier never expires.
    pub const NEVER: i32 = 0x29c77f8;
}

impl Unit {
    /// On a fleet, the same offset as [`Self::FLEET`] holds the `list` of armies aboard.
    pub const ABOARD: usize = Self::FLEET;
    /// Vtable offset of `CUnitMission::GetType` (`0x50`).
    pub const MISSION_KIND_SLOT: usize = UnitTask::KIND;
    /// Task vtable offsets that idle tasks share with `classes::IDLE_TASK`.
    pub const IDLE_TASK_METHODS: [usize; 3] = [UnitTask::KIND, UnitTask::IDLE_78, UnitTask::IDLE_80];

    /// Typed view of the `list` of armies aboard a fleet (`+0x218`).
    #[inline(always)]
    pub const fn aboard(self) -> PtrList<Unit> {
        match self.addr().checked_add(Self::ABOARD) {
            Some(addr) => match core::num::NonZeroUsize::new(addr) {
                Some(nz) => PtrList::new(nz),
                None => panic!("unit aboard list address is null"),
            },
            None => panic!("unit aboard list address overflow"),
        }
    }

    /// Calls `CUnit::IsLockedInMovement` directly through the vtable without SEH overhead.
    ///
    /// # Safety
    /// `self` must point to a live, readable army `CUnit` on the simulation thread.
    #[inline(always)]
    pub unsafe fn is_locked_in_move_raw(self) -> Option<bool> {
        let method = unsafe { self.vslot_raw(Self::LOCKED_IN_MOVE_SLOT)? };
        let locked_fn: unsafe extern "C" fn(usize) -> u8 = unsafe { std::mem::transmute(method) };
        Some(unsafe { locked_fn(self.addr()) != 0 })
    }

    /// Calls `CArmy::GetMilitaryTag` directly through the vtable without SEH overhead.
    ///
    /// # Safety
    /// `self` must point to a live, readable army `CUnit` on the simulation thread.
    #[inline(always)]
    pub unsafe fn military_tag_raw(self) -> Option<Tag> {
        let method = unsafe { self.vslot_raw(Self::MILITARY_TAG)? };
        let get_tag: unsafe extern "C" fn(usize, *mut u64) -> *mut u64 = unsafe { std::mem::transmute(method) };
        let mut raw = 0u64;
        unsafe { get_tag(self.addr(), &mut raw as *mut u64) };
        Some(Tag(raw))
    }
}

impl GuruTeaching {
    /// Teaching key offset (`std::string`, inherited from [`ModifierSet::NAME`]).
    pub const KEY: usize = ModifierSet::NAME;

    /// Typed view of the teaching key (`std::string`).
    #[inline(always)]
    pub const fn key(self) -> NativeString {
        self.modifiers().name()
    }
}

impl SubjectEntry {
    /// Returns the entry at `index` inside a `CountryDiplomacy::SUBJECTS` buffer.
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

impl CountryRelation {
    /// Returns the relation record at `index` inside a `Country::RELATIONS` buffer.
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

impl CountryDiplomacy {
    pub const OPINIONS_SIZE: usize = list::SIZE;
    pub const OPINIONS_LIST: usize = containers::ARRAY_DATA;
    pub const OPINIONS_COUNT: usize = containers::ARRAY_COUNT;
}

static WAITING_MODIFIERS_COUNT: AtomicUsize = AtomicUsize::new(0);
static WAITING_MODIFIERS_OWNERS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

impl CountryModifiers {
    /// Records that the modifier-leak repair holds deferred sets waiting for
    /// `mods`'s destructor (`0x93ae10`) to run.
    pub fn mark_waiting(mods: usize) {
        let mut owners = WAITING_MODIFIERS_OWNERS.lock().unwrap_or_else(|e| e.into_inner());
        if !owners.contains(&mods) {
            owners.push(mods);
            WAITING_MODIFIERS_COUNT.fetch_add(1, Ordering::Release);
        }
    }

    /// Clears `mods` once its destructor has drained any deferred sets.
    pub fn clear_waiting(mods: usize) {
        if WAITING_MODIFIERS_COUNT.load(Ordering::Acquire) == 0 {
            return;
        }
        let mut owners = WAITING_MODIFIERS_OWNERS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pos) = owners.iter().position(|&m| m == mods) {
            owners.swap_remove(pos);
            WAITING_MODIFIERS_COUNT.fetch_sub(1, Ordering::Release);
        }
    }

    /// Returns whether the modifier-leak repair currently holds deferred sets
    /// waiting for `mods`'s destructor. Uses a single atomic check when no
    /// modifiers anywhere are waiting.
    #[inline]
    pub fn has_waiting(mods: usize) -> bool {
        if WAITING_MODIFIERS_COUNT.load(Ordering::Acquire) == 0 {
            return false;
        }
        let owners = WAITING_MODIFIERS_OWNERS.lock().unwrap_or_else(|e| e.into_inner());
        owners.contains(&mods)
    }
}

impl Country {
    pub const HOSTILE_SIZE: usize = HostilityRecord::SIZE;
    pub const UNIT_KINDS: usize = 7;
    pub const ADVISOR_REAL: usize = Advisor::REAL;
    pub const POLICY_LISTS: usize = ActivePolicies::LISTS;
    pub const POLICY_STRIDE: usize = ActivePolicySlot::SIZE;
    pub const POLICY_DEFINITION: usize = ActivePolicy::DEFINITION;
    pub const AGENDA_EXPIRES: usize = ActiveAgenda::EXPIRES;
    pub const RIVAL_TAG: usize = RivalNode::TAG;
    pub const RIVAL_NEXT: usize = RivalNode::NEXT;
    pub const IDEA_GROUP_SIZE: usize = IdeaGroupEntry::SIZE;
    pub const IDEA_GROUP_COUNT: usize = IdeaGroupEntry::COUNT;
    pub const ARMY_PROFESSIONALISM_ONE: i64 = 1 << 15;
    pub const INCOME_CATEGORIES: usize = 19;
    pub const EXPENSE_CATEGORIES: usize = 38;

    /// Address of the embedded country history list header (`+0x11c8`).
    #[inline(always)]
    pub const fn history_head_addr(self) -> usize {
        self.addr() + Self::HISTORY_HEAD
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x22a449usize, "48 8b 47 30 ba 70 28 00 00 48 8b ce 8b 58 20", "combat province").uses(&[Battle::PROVINCE]),
        Point::keep(0x23a0abusize, "4c 8b 92 08 01 00 00 48 8b 92 00 01 00 00", "battle side countries").uses(&[BattleSide::COUNTRIES]),
        Point::keep(
            0x403224usize,
            "48 8b 42 20 4c 8b 88 08 01 00 00 4c 8b 80 00 01 00 00 49 8b c1 49 2b c0 48 83 f8 20 0f 82 f7 fe ff ff 4d 8b 50 10 49 c1 ea 20",
            "leading besieger for artillery barrage",
        )
        .uses(&[Battle::SIDES, BattleSide::COUNTRIES, BattleCountry::SIZE, BattleCountry::TAG]),
        Point::keep(0x13c2b80usize, "49 8b 80 e8 1c 00 00 48 8b 14 d8 4c 8d 82 c8 11 00 00 48 8b 52 20", "country history list and final tag").uses(&[
            World::ALL_COUNTRIES_BEGIN,
            Country::HISTORY_HEAD,
            Country::TAG,
        ]),
        Point::keep(0xa08e25usize, "49 8b 85 48 24 00 00 0f b6 90 78 01 00 00 49 8b 80 48 24 00 00", "country tech group and primitive flag")
            .uses(&[Country::TECH_GROUP, TechGroup::PRIMITIVE]),
    ]
}
