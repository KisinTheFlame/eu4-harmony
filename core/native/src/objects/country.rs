//! Strongly typed handles for countries (`CCountry`) and their directly
//! referenced sub-objects (`CReligion`, `CTechGroup`, `CTechnology`,
//! `CCountryDiplomacy`).
pub use super::generated::country::*;
use crate::{
    layout::{NativeObject, NativeString, PtrList},
    memory::Memory,
    objects::{
        campaign::{globals, Tag},
        province::ModifierSet,
        world::World,
    },
    points::Point,
};
use eu4_harmony_core_base::Result;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Mutex,
};

const UNIT_KINDS: usize = 7;
const INCOME_CATEGORIES: usize = 19;
const EXPENSE_CATEGORIES: usize = 38;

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

impl Dynasty {
    /// Vtable offset of the method answering whether this is a real dynasty.
    pub const VALID: usize = 8;
}

impl Person {
    /// Vtable offset of the method answering whether this is a present person (not null monarch).
    pub const PRESENT: usize = 0x58;
}

impl IdeaGroup {
    /// Vector of idea definition pointers.
    pub const IDEAS: usize = 0x30;
}

impl Leader {
    /// Vtable offset of the method answering whether this is a real leader (the
    /// game's null leader answers false).
    pub const REAL: usize = 0x50;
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

impl Siege {
    /// Vtable offset of `CSiege` slot `+0x70` (`0x2192d0`): answers whether a
    /// besieging unit may move out (`assault == 0`).
    pub const ALLOWS_MOVEMENT: usize = 0x70;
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
    pub const DATABASE_LIST: usize = 0x60;
}

impl NamedModifier {
    /// Date threshold (`1.1.1`) at or below which a named modifier never expires.
    pub const NEVER: i32 = 0x29c77f8;
}

impl Unit {
    /// On a fleet, the same offset as [`Self::FLEET`] holds the `list` of armies aboard.
    pub const ABOARD: usize = Self::FLEET;
    /// Vtable offset of the maintenance cost method `(unit, out)` on `ARMY` and `FLEET`.
    pub const MAINTENANCE: usize = 0xb8;
    /// Vtable offset of `CUnit::IsLockedInMovement` on `ARMY` (`0xd4f2a0`) and `FLEET` (`0x90f210`).
    pub const LOCKED_IN_MOVE_SLOT: usize = 0x118;
    /// Vtable offset of `CArmy::CanEnter` on `ARMY`.
    pub const CAN_ENTER: usize = 0x120;
    /// Vtable offset of `CArmy::GetMilitaryTag` on `ARMY`.
    pub const MILITARY_TAG: usize = 0x138;
    /// Vtable offset of `CUnitMission::GetType` (`0x50`).
    pub const MISSION_KIND_SLOT: usize = 0x50;
    /// Task vtable offsets that idle tasks share with `classes::IDLE_TASK`.
    pub const IDLE_TASK_METHODS: [usize; 3] = [Self::MISSION_KIND_SLOT, 0x78, 0x80];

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
    pub const OPINIONS_SIZE: usize = 0x18;
    pub const OPINIONS_LIST: usize = 8;
    pub const OPINIONS_COUNT: usize = 0x14;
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
    pub const HOSTILE_SIZE: usize = 16;
    pub const UNIT_KINDS: usize = UNIT_KINDS;
    pub const ADVISOR_SEATS: usize = 0x14e0;
    pub const ADVISOR_REAL: usize = 0x50;
    /// Three lists of active policies (administrative, diplomatic and military).
    pub const ACTIVE_POLICIES: usize = 0x140;
    pub const POLICY_LISTS: usize = 0x10;
    pub const POLICY_STRIDE: usize = 6 * size_of::<usize>();
    pub const POLICY_DEFINITION: usize = 0x10;
    pub const ACTIVE_AGENDA: usize = 0x21c8;
    pub const AGENDA_EXPIRES: usize = 8;
    pub const RIVAL_TAG: usize = 0x10;
    pub const RIVAL_NEXT: usize = 0x28;
    pub const IDEA_GROUP_SIZE: usize = IdeaGroupEntry::SIZE;
    pub const IDEA_GROUP_COUNT: usize = IdeaGroupEntry::COUNT;
    pub const ARMY_PROFESSIONALISM_ONE: i64 = 1 << 15;
    pub const INCOME_CATEGORIES: usize = INCOME_CATEGORIES;
    pub const EXPENSE_CATEGORIES: usize = EXPENSE_CATEGORIES;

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
