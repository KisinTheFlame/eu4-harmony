//! Shared reads under exclusive world ownership. No control or native scope escapes.
use crate::{
    envoys::{self, EnvoyCount, Kind},
    Country, GResult, Province, Tag,
};
use eu4_harmony_core_native::{
    containers,
    memory::Memory,
    objects::{campaign::globals, CountryManager, GameSession, ProvinceGeometry},
    points::{GameFunction, Point},
};
pub use eu4_harmony_remote::countries::LegitimacyKind;

const SAILORS: usize = Country::SAILORS;
const MAX_SAILORS: usize = 0xdc4;
const POWER_PROJECTION: usize = 0x227c;
const HRE: usize = 0x20;
const HOURS_PER_YEAR: usize = 0x2238;

#[derive(Clone, Copy)]
pub(crate) struct Rva(pub(crate) usize);

// Follow calls to functions whose entries the capability crate already checks.
// Derive each target once from the checked E8 instruction.
pub struct CheckedCall<const N: usize> {
    site: Rva,
    bytes: &'static str,
    what: &'static str,
    target: std::sync::OnceLock<[usize; 1]>,
}

impl<const N: usize> CheckedCall<N> {
    pub(crate) const fn new(site: Rva, bytes: &'static str, what: &'static str) -> Self {
        Self { site, bytes, what, target: std::sync::OnceLock::new() }
    }

    /// The entry can be registered in a different crate. Keep the direct
    /// call and derive its target from the same checked displacement.
    pub const fn direct(site: usize, bytes: &'static str, what: &'static str) -> Self {
        Self::new(Rva(site), bytes, what)
    }

    fn target_slot(&self) -> &[usize; 1] {
        self.target.get_or_init(|| {
            let bytes = eu4_harmony_core_native::points::hex(self.bytes).expect("direct call bytes");
            let [0xe8, a, b, c, d] = bytes[..] else { panic!("expected a direct call") };
            let delta = i32::from_le_bytes([a, b, c, d]);
            [(self.site.0 + 5).wrapping_add_signed(delta as isize)]
        })
    }

    pub fn point(&'static self) -> Point {
        Point::keep(self.site.0, self.bytes, self.what).uses(self.target_slot())
    }

    pub fn target(&self) -> GameFunction<N> {
        GameFunction::at(self.target_slot()[0])
    }
}

static REFORMS: CheckedCall<1> = CheckedCall::new(Rva(0x3f7a0d), "e8 be 2c 01 00", "find the country reforms");
static NOMAD: CheckedCall<1> = CheckedCall::new(Rva(0x3f7dec), "e8 ff 49 3b 00", "test for a horde");
static HAS_MERITOCRACY: CheckedCall<1> = CheckedCall::new(Rva(0x3f7a15), "e8 f6 4c 3b 00", "test for meritocracy");
static MONARCHY: CheckedCall<1> = CheckedCall::new(Rva(0x3f7a7a), "e8 21 47 3b 00", "test for a monarchy");
static REPUBLIC: CheckedCall<1> = CheckedCall::new(Rva(0x3f7aeb), "e8 b0 48 3b 00", "test for a republic");
static DEVOTION_REFORM: CheckedCall<1> = CheckedCall::new(Rva(0x14334dd), "e8 1e 91 37 ff", "top bar devotion reform");
static EXCLUDES_DEVOTION: CheckedCall<1> = CheckedCall::new(Rva(0x14334e9), "e8 22 92 37 ff", "meritocracy excludes devotion");
static HORDE_UNITY: CheckedCall<2> = CheckedCall::new(Rva(0x3f7999), "e8 f2 af f6 ff", "read horde unity");
static MONARCH_LEGITIMACY: CheckedCall<2> = CheckedCall::new(Rva(0x3f7a8d), "e8 de b0 f6 ff", "read the displayed legitimacy");

/// The game's getters of a province's base tax, production and manpower, as
/// triggers and the province window read them: (unused, out, province).
const BASE_TAX: GameFunction<3> = GameFunction::at(0x6de7a0);
const BASE_PRODUCTION: GameFunction<3> = GameFunction::at(0x6de830);
const BASE_MANPOWER: GameFunction<3> = GameFunction::at(0x6de8c0);

fn development_points() -> Vec<Point> {
    let getter = |function: GameFunction<3>, bytes: &'static str, what: &'static str, value: &'static [usize]| Point::keep(function, bytes, what).uses(value);
    vec![
        getter(
            BASE_TAX,
            "4c 8b ca 49 8b 88 68 04 00 00 48 8b 05 1f f1 c5 01 48 c1 e9 20 48 0f bf c9 48 8b 80 18 01 00 00 48 8b 14 c8 \
             48 8b 8a 78 9a 00 00 48 85 c9 74 26 41 8b 40 20 39 82 b8 14 00 00 75 1a b8 d3 4d 62 10 f7 69 1c c1 fa 06 8b c2 \
             c1 e8 1f 03 d0 69 c2 e8 03 00 00 eb 02 33 c0 41 8b 90 e4 03 00 00 03 d0 41 89 11 49 8b c1 c3",
            "base tax getter",
            &[Province::OWNER, globals::COUNTRY_MANAGER, CountryManager::LIST, Province::ID, Province::BASE_TAX],
        ),
        getter(
            BASE_PRODUCTION,
            "4c 8b ca 49 8b 88 68 04 00 00 48 8b 05 8f f0 c5 01 48 c1 e9 20 48 0f bf c9 48 8b 80 18 01 00 00 48 8b 14 c8 \
             48 8b 8a 78 9a 00 00 48 85 c9 74 26 41 8b 40 20 39 82 b8 14 00 00 75 1a b8 d3 4d 62 10 f7 69 20 c1 fa 06 8b c2 \
             c1 e8 1f 03 d0 69 c2 e8 03 00 00 eb 02 33 c0 41 8b 90 e8 03 00 00 03 d0 41 89 11 49 8b c1 c3",
            "base production getter",
            &[Province::OWNER, globals::COUNTRY_MANAGER, CountryManager::LIST, Province::ID, Province::BASE_PRODUCTION],
        ),
        getter(
            BASE_MANPOWER,
            "4c 8b ca 49 8b 88 68 04 00 00 48 8b 05 ff ef c5 01 48 c1 e9 20 48 0f bf c9 48 8b 80 18 01 00 00 48 8b 14 c8 \
             48 8b 8a 78 9a 00 00 48 85 c9 74 26 41 8b 40 20 39 82 b8 14 00 00 75 1a b8 d3 4d 62 10 f7 69 24 c1 fa 06 8b c2 \
             c1 e8 1f 03 d0 69 c2 e8 03 00 00 eb 02 33 c0 41 8b 90 e0 03 00 00 03 d0 41 89 11 49 8b c1 c3",
            "base manpower getter",
            &[Province::OWNER, globals::COUNTRY_MANAGER, CountryManager::LIST, Province::ID, Province::BASE_MANPOWER],
        ),
    ]
}

/// One of the base development getters.
fn base_development(m: &Memory, getter: GameFunction<3>, province: usize) -> GResult<i32> {
    let mut out = 0i32;
    let ptr = &mut out as *mut i32 as usize;
    if getter.call(m, [0, ptr, province])? != ptr {
        return Err("development getter returned an unexpected pointer".to_string().into());
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Development {
    pub tax: i32,
    pub production: i32,
    pub manpower: i32,
}

fn whole_development(milli: i32) -> i32 {
    milli / 1000
}

/// The native getters include the whole units of tribal development at the capital.
pub fn development(m: &Memory, p: Province) -> GResult<Development> {
    Ok(Development {
        tax: base_development(m, BASE_TAX, p.addr())?,
        production: base_development(m, BASE_PRODUCTION, p.addr())?,
        manpower: base_development(m, BASE_MANPOWER, p.addr())?,
    })
}

pub const DISCOVERY: usize = 0x5d8;
pub const WORD_CAPACITY: usize = 0x10;
pub const WORD_COUNT: usize = 0x14;
pub const BIT_COUNT: usize = 0x218;

pub(crate) fn points() -> Vec<Point> {
    let mut points = development_points();
    points.extend(alerts::points());
    points.extend(outliner::points());
    points.extend(development::points());
    points.extend(governance::points());
    points.extend(foreign::points());
    points.extend(internal::points());
    points.extend(mechanics::points());
    points.extend(provinces::points());
    points.extend(units::points());
    points.extend(builders::points());
    points.extend(dialogs::points());
    points.extend(bar::points());
    points.extend([
        Point::keep(0x9dd662, "48 8d 8b d8 05 00 00 8b 90 00 01 00 00 e8 0c 16 05 00", "resize province discovery").uses(&[DISCOVERY]),
        Point::keep(0x9dd674, "48 63 83 ec 05 00 00 33 d2 48 8b 8b e0 05 00 00", "clear discovery words")
            .uses(&[DISCOVERY + WORD_COUNT, Province::DISCOVERED_BY]),
        Point::keep(0xa2ec9a, "8b 59 10 8d 72 ff 8b 69 14", "discovery word capacity and count").uses(&[WORD_CAPACITY, WORD_COUNT]),
        Point::keep(0xa2ed14, "89 77 14 8b 87 18 02 00 00", "discovery bit count").uses(&[BIT_COUNT]),
        REFORMS.point(),
        NOMAD.point(),
        HAS_MERITOCRACY.point(),
        MONARCHY.point(),
        REPUBLIC.point(),
        DEVOTION_REFORM.point(),
        Point::keep(DEVOTION_REFORM.target(), "48 89 5c 24 08 57 48 83 ec 60 48 8b f9", DEVOTION_REFORM.what),
        EXCLUDES_DEVOTION.point(),
        HORDE_UNITY.point(),
        MONARCH_LEGITIMACY.point(),
        Point::keep(0x2e7cc0, "41 8b 86 c4 0d 00 00 41 89 86 c0 0d 00 00", "country sailor limits").uses(&[MAX_SAILORS, SAILORS]),
        Point::keep(0x3d0051, "41 8b 85 7c 22 00 00", "current power projection").uses(&[POWER_PROJECTION]),
        Point::keep(0x36f63b, "f6 80 58 09 00 00 20", "province in the Empire").uses(&[Province::HIDDEN, HRE]),
    ]);
    points
}

/// Strongly typed 1-based province identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProvinceId(u32);

impl ProvinceId {
    pub const fn new(raw: u32) -> Option<Self> {
        if raw == 0 || raw > crate::MAX_PROVINCES as u32 {
            None
        } else {
            Some(Self(raw))
        }
    }

    pub const fn get(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MapUnitKind {
    Army,
    Navy,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MapUnitId {
    pub kind: MapUnitKind,
    pub id: u64,
}
pub mod alerts;
mod bar;
pub mod builders;
pub mod development;
pub mod dialogs;
pub mod foreign;
pub mod governance;
pub mod internal;
pub mod mechanics;
pub mod outliner;
pub mod provinces;
pub mod units;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DomainCommand {
    Development(development::Command),
    Governance(governance::Command),
    Foreign(foreign::Command),
    Internal(internal::Command),
    Mechanic(mechanics::Command),
    Provinces(provinces::Command),
    Units(units::Command),
    Builders(builders::Command),
    Dialogs(dialogs::Command),
}

impl DomainCommand {
    pub fn build<'m>(&self, m: &'m Memory, ctx: &crate::World, session: GameSession, actor: Option<Tag>) -> Option<crate::commands::NativeCommand<'m>> {
        match self {
            Self::Development(command) => development::build_command(m, ctx, session, actor, command),
            Self::Governance(command) => governance::build_command(m, ctx, session, actor, command),
            Self::Foreign(command) => foreign::build_command(m, ctx, session, actor, command),
            Self::Internal(command) => internal::build_command(m, ctx, session, actor, command),
            Self::Mechanic(command) => mechanics::build_command(m, ctx, session, actor, command),
            Self::Provinces(command) => provinces::build_command(m, ctx, session, actor, command),
            Self::Units(command) => units::build_command(m, ctx, session, actor, command),
            Self::Builders(command) => builders::build_command(m, ctx, session, actor, command),
            Self::Dialogs(command) => dialogs::build_command(m, ctx, session, actor, command),
        }
    }
}

use crate::economy::{GameText, SpriteFrame};
pub use bar::{date_text, topbar, EnvoySlotTarget, IntDefine, GOLDEN_ERA_YEARS, MAX_LIBERTY_DESIRE, MIN_LIBERTY_DESIRE};

/// The simulation formats both strings while it owns the objects named in the order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfirmPrompt {
    pub title: GameText,
    pub body: GameText,
}

impl ConfirmPrompt {
    pub fn bytes(&self) -> usize {
        self.title.byte_len() + self.body.byte_len()
    }
}

/// Both parts of a tooltip travel in the same publication.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tip {
    pub main: GameText,
    pub delayed: GameText,
}

impl Tip {
    pub fn is_empty(&self) -> bool {
        self.main.is_empty() && self.delayed.is_empty()
    }

    pub fn new(main: GameText, delayed: GameText) -> Self {
        Self { main, delayed }
    }

    pub fn bytes(&self) -> usize {
        self.main.byte_len() + self.delayed.byte_len()
    }
}

impl From<GameText> for Tip {
    fn from(main: GameText) -> Self {
        Self::new(main, GameText::empty())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublishedTopbar {
    pub player_nation_text: GameText,
    pub player_shield_glow: bool,
    pub net_balance_negative: bool,
    pub adm_power_cap: i32,
    pub dip_power_cap: i32,
    pub mil_power_cap: i32,
    pub liberty_desire_milli: Option<i32>,
    pub age_title: GameText,
    pub ages_enabled: bool,
    pub age_icon_frame: SpriteFrame,
    pub in_golden_age: bool,
    pub government_reforms: mechanics::ReformStatus,
    pub score: i32,
    pub score_all_ranks_green: bool,
    pub score_rank_text: GameText,
    pub colonist_targets: Box<[EnvoySlotTarget]>,
    pub merchant_targets: Box<[EnvoySlotTarget]>,
    pub missionary_targets: Box<[EnvoySlotTarget]>,
    pub diplomat_targets: Box<[EnvoySlotTarget]>,
    pub treasury_milli: i64,
    pub manpower: i32,
    pub max_manpower: i32,
    pub sailors: i32,
    pub max_sailors: i32,
    pub stability: i32,
    pub corruption_milli: i32,
    pub prestige_milli: i32,
    pub legitimacy_equivalent_milli: i32,
    pub legitimacy_kind: Option<LegitimacyKind>,
    pub power_projection_milli: i32,
    pub adm_power: i32,
    pub dip_power: i32,
    pub mil_power: i32,
    pub merchants: EnvoyCount,
    pub colonists: EnvoyCount,
    pub diplomats: EnvoyCount,
    pub missionaries: EnvoyCount,
}

fn read_topbar(m: &Memory, c: Country, legitimacy_kind: Option<LegitimacyKind>) -> GResult<PublishedTopbar> {
    let shown = |getter: GameFunction<2>| -> GResult<i32> {
        let mut value = 0i32;
        let out = std::ptr::from_mut(&mut value) as usize;
        if getter.call(m, [c.addr(), out])? != out {
            return Err("unexpected legitimacy result".to_string().into());
        }
        Ok(value)
    };
    let legitimacy_equivalent_milli = match legitimacy_kind {
        Some(LegitimacyKind::Legitimacy) => shown(MONARCH_LEGITIMACY.target())?,
        Some(LegitimacyKind::HordeUnity) => shown(HORDE_UNITY.target())?,
        Some(LegitimacyKind::RepublicanTradition) => c.republican_tradition(m)?,
        Some(LegitimacyKind::Devotion) => c.devotion(m)?,
        Some(LegitimacyKind::Meritocracy) => c.meritocracy(m)?,
        None => 0,
    };
    let count = |kind| envoys::published_count(m, c, kind);
    Ok(PublishedTopbar {
        treasury_milli: c.treasury(m)?.into(),
        manpower: c.manpower(m)?,
        max_manpower: c.max_manpower(m)?,
        sailors: m.i32(c.addr() + SAILORS)? / 1000,
        max_sailors: m.i32(c.addr() + MAX_SAILORS)? / 1000,
        stability: c.stability(m)? / 1000,
        corruption_milli: c.corruption(m)?,
        prestige_milli: c.prestige(m)?,
        legitimacy_kind,
        legitimacy_equivalent_milli,
        power_projection_milli: m.i32(c.addr() + POWER_PROJECTION)?,
        adm_power: c.power(m)?,
        dip_power: c.power_dip(m)?,
        mil_power: c.power_mil(m)?,
        merchants: count(Kind::Merchant)?,
        colonists: count(Kind::Colonist)?,
        diplomats: count(Kind::Diplomat)?,
        missionaries: count(Kind::Missionary)?,
        ..Default::default()
    })
}
fn legitimacy_kind(m: &Memory, c: Country) -> GResult<Option<LegitimacyKind>> {
    let reforms = REFORMS.target().call(m, [c.addr()])?;
    top_bar_kind(|function| Ok(function.call(m, [reforms])? & 0xff != 0))
}

fn top_bar_kind(mut is: impl FnMut(GameFunction<1>) -> GResult<bool>) -> GResult<Option<LegitimacyKind>> {
    Ok(if is(NOMAD.target())? {
        Some(LegitimacyKind::HordeUnity)
    } else if is(HAS_MERITOCRACY.target())? {
        Some(LegitimacyKind::Meritocracy)
    } else if is(DEVOTION_REFORM.target())? && !is(EXCLUDES_DEVOTION.target())? {
        Some(LegitimacyKind::Devotion)
    } else if is(REPUBLIC.target())? {
        Some(LegitimacyKind::RepublicanTradition)
    } else if is(MONARCHY.target())? {
        Some(LegitimacyKind::Legitimacy)
    } else {
        None
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ProvinceVisibility {
    #[default]
    TerraIncognita,
    Fogged,
    Visible,
}

pub fn discovered(m: &Memory, p: Province, viewer: Tag) -> GResult<bool> {
    if p.fogged(m)? & Province::UNDISCOVERED_BIT == 0 {
        return Ok(true);
    }
    let index = usize::try_from(viewer.index()).map_err(|_| "invalid viewer".to_string())?;
    let base = p.discovered_by(m)?;
    let bitmap = p.addr() + DISCOVERY;
    let capacity = m.i32(bitmap + WORD_CAPACITY)?;
    let words = m.i32(bitmap + WORD_COUNT)?;
    let bits = m.u32(bitmap + BIT_COUNT)? as usize;
    if base == 0 || words < 0 || words > capacity || bits.div_ceil(32) != words as usize || index >= bits {
        return Err("invalid province discovery bitmap".to_string().into());
    }
    let word = base.checked_add(index / 32 * 4).ok_or_else(|| "discovery word overflow".to_string())?;
    Ok(m.u32(word)? & (1 << (index % 32)) != 0)
}

pub fn visibility(m: &Memory, p: Province, actor: Option<Tag>) -> GResult<ProvinceVisibility> {
    let Some(viewer) = actor else { return Ok(ProvinceVisibility::Visible) };
    Ok(if !discovered(m, p, viewer)? {
        ProvinceVisibility::TerraIncognita
    } else if p.fogged(m)? & Province::FOGGED_BIT != 0 && p.hidden(m)? & Province::HIDDEN_BIT != 0 {
        ProvinceVisibility::Fogged
    } else {
        ProvinceVisibility::Visible
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CultureId(pub u32);

pub fn culture_token(m: &Memory, p: Province) -> GResult<Option<CultureId>> {
    let Some(culture) = p.culture(m)? else { return Ok(None) };
    if m.call(m.vslot(culture.addr(), Province::VALID)?, &[culture.addr()])? as u8 == 0 {
        return Ok(None);
    }
    Ok(Some(CultureId(culture.token(m)?)))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProvinceStateFlags(u8);
impl ProvinceStateFlags {
    pub const CAPITAL: u8 = 1;
    pub const ACTOR_CORE: u8 = 2;
    pub const HRE: u8 = 4;
    pub const PORT: u8 = 8;
    pub const UNDER_SIEGE: u8 = 16;
    pub const OCCUPIED: u8 = 32;
    pub const HAS_WINTER: u8 = 64;
    pub const NON_SELECTABLE: u8 = 128;
    pub const fn contains(self, flags: u8) -> bool {
        self.0 & flags == flags
    }
    pub const fn bits(self) -> u8 {
        self.0
    }
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits)
    }
    pub fn read(m: &Memory, p: Province, actor: Option<Tag>, capital: bool, occupied: bool) -> GResult<Self> {
        let mut flags = 0;
        if capital {
            flags |= Self::CAPITAL
        }
        if let Some(actor) = actor {
            let (begin, end) = p.cores().bounds(m)?;
            for i in 0..containers::span(begin, end, 8, TAGS)? {
                if Tag(m.u64(begin + 8 * i)?) == actor {
                    flags |= Self::ACTOR_CORE;
                    break;
                }
            }
        }
        if p.hidden(m)? & HRE as u8 != 0 {
            flags |= Self::HRE
        }
        if p.port(m)? != 0 {
            flags |= Self::PORT
        }
        if p.active_siege(m)? != 0 {
            flags |= Self::UNDER_SIEGE
        }
        if occupied {
            flags |= Self::OCCUPIED
        }
        if p.winter_severity(m)? > 0 {
            flags |= Self::HAS_WINTER
        }
        if let Some(geom) = p.geometry(m)? {
            if geom.terrain(m)? & ProvinceGeometry::LAND == 0 || geom.climate(m)? & ProvinceGeometry::IMPASSABLE != 0 {
                flags |= Self::NON_SELECTABLE
            }
        }
        Ok(Self(flags))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RelationFlags(u32);
impl RelationFlags {
    pub const ALLY: u32 = 1;
    pub const SUBJECT: u32 = 2;
    pub const OVERLORD: u32 = 4;
    pub const RIVAL: u32 = 8;
    pub const AT_WAR: u32 = 16;
    pub const fn bits(self) -> u32 {
        self.0
    }
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }
}

const TAGS: usize = 32768;

/// The no-tooltip opinion path uses the last signed value without posting corrections.
pub fn opinion(m: &Memory, c: Country, other: Tag) -> GResult<i16> {
    let base = c.opinion_cache(m)?;
    let n = containers::span(base, c.opinion_cache_end(m)?, 2, TAGS)?;
    let i = other.index() as usize;
    Ok(if i < n { m.u16(base + i * 2)? as i16 } else { 0 })
}

pub struct Relations {
    target: Tag,
    overlord: Tag,
    allies: Vec<Tag>,
    rivals: Vec<Tag>,
    enemies: Vec<i32>,
}
impl Relations {
    pub fn read(m: &Memory, c: Country) -> GResult<Self> {
        let allies = c.allies().read(m, TAGS)?;
        let rivals = containers::chain(m, c.rivals(m)?, Country::RIVAL_NEXT, TAGS)?
            .into_iter()
            .map(|node| m.u64(node + Country::RIVAL_TAG).map(Tag))
            .collect::<Result<_, _>>()?;
        let n = c.hostile_count(m)? as usize;
        if n > TAGS {
            return Err("invalid hostility count".to_string().into());
        }
        let base = c.hostile(m)?;
        let enemies = (0..n).map(|i| m.i32(base + i * Country::HOSTILE_SIZE)).collect::<Result<_, _>>()?;
        Ok(Self { target: c.tag(m)?, overlord: c.overlord(m)?, allies, rivals, enemies })
    }
    pub fn flags(&self, other: Tag, other_overlord: Tag) -> RelationFlags {
        let mut flags = 0;
        if self.allies.contains(&other) {
            flags |= RelationFlags::ALLY
        }
        if self.rivals.contains(&other) {
            flags |= RelationFlags::RIVAL
        }
        if self.overlord == other {
            flags |= RelationFlags::OVERLORD
        }
        if other_overlord == self.target {
            flags |= RelationFlags::SUBJECT
        }
        if self.enemies.contains(&i32::from(other.index())) {
            flags |= RelationFlags::AT_WAR
        }
        RelationFlags(flags)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};
    const FRA: Tag = Tag(0x0100_0001_0041_5246);
    const HAB: Tag = Tag(0x0100_0002_0042_4148);

    #[test]
    fn province_summary_packs_positive_winter_severity_in_the_existing_byte() {
        assert_eq!(size_of::<ProvinceStateFlags>(), 1);
        let image = Image::new();
        let province = Object::new(Province::SIZE);
        let p = Province::from_addr(province.at()).unwrap();
        for severity in [-1i32, 0, 1, 3] {
            province.set(Province::WINTER_SEVERITY, &severity.to_le_bytes());
            let flags = ProvinceStateFlags::read(image.memory(), p, None, true, true).unwrap();
            assert_eq!(flags.contains(ProvinceStateFlags::HAS_WINTER), severity > 0);
            assert!(!flags.contains(ProvinceStateFlags::NON_SELECTABLE));
            assert!(flags.contains(ProvinceStateFlags::CAPITAL | ProvinceStateFlags::OCCUPIED));
        }
        let geom = Object::new(ProvinceGeometry::CLIMATE + 8);
        province.set(Province::GEOMETRY, &(geom.at() as u64).to_le_bytes());
        assert!(ProvinceStateFlags::read(image.memory(), p, None, false, false).unwrap().contains(ProvinceStateFlags::NON_SELECTABLE));
        geom.set(ProvinceGeometry::TERRAIN, &[ProvinceGeometry::LAND]);
        assert!(!ProvinceStateFlags::read(image.memory(), p, None, false, false).unwrap().contains(ProvinceStateFlags::NON_SELECTABLE));
        geom.set(ProvinceGeometry::CLIMATE, &[ProvinceGeometry::IMPASSABLE]);
        assert!(ProvinceStateFlags::read(image.memory(), p, None, false, false).unwrap().contains(ProvinceStateFlags::NON_SELECTABLE));
    }

    #[test]
    fn discovery_precedes_fog_and_observe_mode_without_a_country_sees_all() {
        let image = Image::new();
        let m = image.memory();
        let p = Object::new(Province::SIZE)
            .u8(Province::FOGGED, 0x30)
            .u8(Province::HIDDEN, 0x22)
            .i32(DISCOVERY + WORD_CAPACITY, 1)
            .i32(DISCOVERY + WORD_COUNT, 1)
            .u32(DISCOVERY + BIT_COUNT, 3)
            .points_to(Province::DISCOVERED_BY, Object::new(4).i32(0, 2))
            .vector(Province::CORES, &[FRA.0])
            .u64(Province::PORT, 1)
            .u64(Province::ACTIVE_SIEGE, 1);
        let p_ref = Province::from_addr(p.at()).unwrap();
        assert_eq!(visibility(m, p_ref, Some(HAB)).unwrap(), ProvinceVisibility::TerraIncognita);
        assert_eq!(visibility(m, p_ref, Some(FRA)).unwrap(), ProvinceVisibility::Fogged);
        p.set(DISCOVERY + WORD_CAPACITY, &0i32.to_le_bytes());
        assert!(discovered(m, p_ref, FRA).is_err());
        p.set(DISCOVERY + WORD_CAPACITY, &1i32.to_le_bytes());
        p.set(Province::DISCOVERED_BY, &0u64.to_le_bytes());
        assert!(discovered(m, p_ref, HAB).is_err());
        assert_eq!(visibility(m, p_ref, None).unwrap(), ProvinceVisibility::Visible);
        assert_eq!(ProvinceStateFlags::read(m, p_ref, Some(FRA), true, true).unwrap().bits(), 63);
        assert_eq!(ProvinceStateFlags::read(m, p_ref, None, false, false).unwrap().bits(), 28);
    }

    #[test]
    fn overlapping_reforms_follow_top_bar_priority() {
        use LegitimacyKind::*;
        let order = [
            (NOMAD.target(), HordeUnity),
            (HAS_MERITOCRACY.target(), Meritocracy),
            (DEVOTION_REFORM.target(), Devotion),
            (REPUBLIC.target(), RepublicanTradition),
            (MONARCHY.target(), Legitimacy),
        ];
        for (i, (_, kind)) in order.iter().enumerate() {
            assert_eq!(top_bar_kind(|f| Ok(order[i..].iter().any(|(p, _)| *p == f))).unwrap(), Some(*kind));
        }
        assert_eq!(top_bar_kind(|_| Ok(false)).unwrap(), None);
        let mut calls = Vec::new();
        let kind = top_bar_kind(|f| {
            calls.push(f);
            Ok(f == DEVOTION_REFORM.target())
        })
        .unwrap();
        assert_eq!(kind, Some(Devotion));
        assert_eq!(calls, [NOMAD.target(), HAS_MERITOCRACY.target(), DEVOTION_REFORM.target(), HAS_MERITOCRACY.target()]);
    }

    #[test]
    fn top_bar_keeps_the_government_kind_and_converts_only_whole_values() {
        let image = Image::new();
        let free = Object::new(32);
        let away = Object::new(32).u8(envoys::AWAY, 1);
        let pool = Object::new(64).vector(envoys::ENVOYS, &[free.at() as u64, away.at() as u64]);
        let pools = Object::new(32).u64(Kind::Diplomat as usize, pool.at() as u64);
        let c = Object::new(0x2400)
            .i32(Country::MERITOCRACY, 70200)
            .i32(Country::STABILITY, -2000)
            .i32(Country::MANPOWER, 12001)
            .i32(SAILORS, 230000)
            .i32(MAX_SAILORS, 440000)
            .i32(POWER_PROJECTION, 52650)
            .points_to(envoys::POOLS, pools);
        let top = read_topbar(image.memory(), Country::from_addr(c.at()).unwrap(), Some(LegitimacyKind::Meritocracy)).unwrap();
        assert_eq!(top.legitimacy_kind, Some(LegitimacyKind::Meritocracy));
        assert_eq!(top.legitimacy_equivalent_milli, 70200);
        assert_eq!(top.stability, -2);
        assert_eq!(top.manpower, 12001);
        assert_eq!(top.sailors, 230);
        assert_eq!(top.max_sailors, 440);
        assert_eq!(top.power_projection_milli, 52650);
        assert_eq!(top.diplomats, EnvoyCount { free: 1, total: 2 });
    }

    #[test]
    fn opinions_use_the_other_countrys_index_and_preserve_the_sign() {
        let image = Image::new();
        let m = image.memory();
        let fra = Object::new(Country::OPINION_CACHE_END + 8).vector(Country::OPINION_CACHE, &[u64::from(-137i16 as u16) << 32]);
        let hab = Object::new(Country::OPINION_CACHE_END + 8).vector(Country::OPINION_CACHE, &[87 << 16]);
        let france = Country::from_addr(fra.at()).unwrap();
        let austria = Country::from_addr(hab.at()).unwrap();
        assert_eq!(opinion(m, france, HAB).unwrap(), -137);
        assert_eq!(opinion(m, austria, FRA).unwrap(), 87);
        assert_eq!(opinion(m, france, Tag(0x0100_0004_0042_4148)).unwrap(), 0);
    }

    #[test]
    fn subjects_and_rivals_are_directional() {
        let r = Relations { target: FRA, overlord: Tag(0), allies: vec![], rivals: vec![HAB], enemies: vec![2] };
        assert_eq!(r.flags(HAB, Tag(0)).bits(), RelationFlags::RIVAL | RelationFlags::AT_WAR);
        assert_eq!(r.flags(Tag(1), FRA).bits(), RelationFlags::SUBJECT);
    }
}
