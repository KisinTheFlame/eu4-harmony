//! Technology totals and the changes granted by the next level share the
//! same native record layout. The two levels use different units per field.
use super::*;
use crate::domain::CheckedCall;
use eu4_harmony_core_native::points::GameFunction;
// The target also serves as the construction progress getter.
static GROWTH: CheckedCall<2> = CheckedCall::direct(0x100f290, "e8 5b 0d 24 ff", "Read colonial growth from a technology level");
static DECIMAL: CheckedCall<4> = CheckedCall::direct(0x100bca5, "e8 96 7f 6f 00", "Technology increase with fixed precision");
const NUMBER: GameFunction<2> = GameFunction::at(0x1703b40);
const DEVELOPMENT: GameFunction<4> = GameFunction::at(0x14be1a0);
const INCREASE: GameFunction<6> = GameFunction::at(0x10196e0);
const UNLOCK: GameFunction<6> = GameFunction::at(0x1019490);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Effect {
    AllowedIdeaGroups = 0x18,
    GoverningCapacity = 0x1c,
    ProductionEfficiency = 0x24,
    AdministrativeEfficiency = 0x6c,
    DevelopmentCostModifier = 0x70,
    AcceptedCultures = 0x74,
    NavalMorale = 0x2c,
    TradeEfficiency = 0x20,
    TradeRange = 0x54,
    Range = 0x50,
    ColonialGrowth = 0x30,
    Maintenance = 0x5c,
    LandMorale = 0x28,
    SupplyLimit = 0x8c,
    MilitaryTactics = 0x58,
    Combatwidth = 0x60,
    Engagement = 0x64,
    Maneuver = 0x68,
    InfFire = 0x38,
    InfShock = 0x44,
    CavFire = 0x3c,
    CavShock = 0x48,
    ArtFire = 0x40,
    ArtShock = 0x4c,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Benefit {
    pub effect: Effect,
    pub value: GameText,
    pub tooltip: GameText,
}

pub(super) fn points() -> Vec<Point> {
    vec![
        DECIMAL.point(),
        CAPACITY.point(),
        COST_CHANGE.point(),
        Point::keep(NUMBER, "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20 48", "Technology amount without trailing zeros"),
        Point::keep(DEVELOPMENT, "48 89 5c 24 18 48 89 4c 24 08 55 56 57 41 54 41", "Technology development cost percentage"),
        Point::keep(INCREASE, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 48", "Technology numeric history line"),
        Point::keep(UNLOCK, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 48", "Technology unlock history line"),
        Point::keep(0xb70120usize, "8b 41 18", "Technology allowed idea groups").uses(&[Effect::AllowedIdeaGroups as usize]),
        Point::keep(0x2c5940usize, "8b 41 1c 89 02 48 8b c2", "Technology governing capacity").uses(&[Effect::GoverningCapacity as usize]),
        Point::keep(0x2c5950usize, "8b 41 24 89 02 48 8b c2", "Technology production efficiency").uses(&[Effect::ProductionEfficiency as usize]),
        Point::keep(0xb701a0usize, "8b 41 6c 89 02 48 8b c2", "Technology administrative efficiency").uses(&[Effect::AdministrativeEfficiency as usize]),
        Point::keep(0xb701b0usize, "8b 41 70 89 02 48 8b c2", "Technology development cost modifier").uses(&[Effect::DevelopmentCostModifier as usize]),
        Point::keep(0xb701c0usize, "8b 41 74", "Technology accepted cultures").uses(&[Effect::AcceptedCultures as usize]),
        Point::keep(0xb70130usize, "8b 41 2c 89 02 48 8b c2", "Technology naval morale").uses(&[Effect::NavalMorale as usize]),
        Point::keep(0x129280usize, "8b 41 20 89 02 48 8b c2", "Technology trade efficiency").uses(&[Effect::TradeEfficiency as usize]),
        Point::keep(0xb72e40usize, "8b 41 54 89 02 48 8b c2", "Technology trade range").uses(&[Effect::TradeRange as usize]),
        Point::keep(0xb70180usize, "8b 41 50 89 02 48 8b c2", "Technology range").uses(&[Effect::Range as usize]),
        GROWTH.point(),
        Point::keep(0x129260usize, "8b 41 5c 89 02 48 8b c2", "Technology maintenance").uses(&[Effect::Maintenance as usize]),
        Point::keep(0x9a910usize, "8b 41 28 89 02 48 8b c2", "Technology land morale").uses(&[Effect::LandMorale as usize]),
        Point::keep(0xb70170usize, "8b 81 8c 00 00 00 89 02 48 8b c2", "Technology supply limit").uses(&[Effect::SupplyLimit as usize]),
        Point::keep(0xb70190usize, "8b 41 58 89 02 48 8b c2", "Technology military tactics").uses(&[Effect::MilitaryTactics as usize]),
        Point::keep(0x8025c0usize, "8b 41 60 89 02 48 8b c2", "Technology combatwidth").uses(&[Effect::Combatwidth as usize]),
        Point::keep(0xb701d0usize, "8b 41 64 89 02 48 8b c2", "Technology engagement").uses(&[Effect::Engagement as usize]),
        Point::keep(0xb701e0usize, "8b 41 68 89 02 48 8b c2", "Technology maneuver").uses(&[Effect::Maneuver as usize]),
        Point::keep(0xb70140usize, "8b 41 38 89 02 48 8b c2", "Technology inf fire").uses(&[Effect::InfFire as usize]),
        Point::keep(0x2c6cd0usize, "8b 41 44 89 02 48 8b c2", "Technology inf shock").uses(&[Effect::InfShock as usize]),
        Point::keep(0xb70150usize, "8b 41 3c 89 02 48 8b c2", "Technology cav fire").uses(&[Effect::CavFire as usize]),
        Point::keep(0x2c6570usize, "8b 41 48 89 02 48 8b c2", "Technology cav shock").uses(&[Effect::CavShock as usize]),
        Point::keep(0x72ffd0usize, "8b 41 40 89 02 48 8b c2", "Technology art fire").uses(&[Effect::ArtFire as usize]),
        Point::keep(0xb70160usize, "8b 41 4c 89 02 48 8b c2", "Technology art shock").uses(&[Effect::ArtShock as usize]),
    ]
}

#[derive(Clone, Copy)]
enum Unit {
    Integer,
    Whole,
    Decimal,
    Percentage,
    Tactics,
}
impl Unit {
    fn format(self, m: &Memory, raw: i32) -> GResult<GameText> {
        match self {
            Self::Integer => text(raw.to_string()),
            Self::Whole => decimal(m, raw, 0),
            Self::Decimal => decimal(m, raw, 2),
            Self::Percentage => text([decimal(m, raw.wrapping_mul(100), 0)?.as_bytes(), b"%"].concat()),
            Self::Tactics => decimal(m, raw, 1),
        }
    }
}
// The history and the research items use different keys and precision.
// Keep the spelling of the game's keys, including RADEEFF and manuever.
const FIELDS: &[(Effect, Unit, &str, &str)] = &[
    (Effect::AllowedIdeaGroups, Unit::Integer, "CV_ALLOWED_IDEA_GROUPS", "NUMIDEAS"),
    (Effect::GoverningCapacity, Unit::Whole, "MAX_STATE_TITLE_TECH", "MAXSTATES"),
    (Effect::ProductionEfficiency, Unit::Percentage, "PRODUCTION_EFFICIENCY", "PRODEFF"),
    (Effect::AdministrativeEfficiency, Unit::Percentage, "ADMINISTRATIVE_EFFICIENCY", "ADMEFF"),
    (Effect::DevelopmentCostModifier, Unit::Percentage, "MODIFIER_DEVELOPMENT_COST_MODIFIER", "DEVEFF"),
    (Effect::AcceptedCultures, Unit::Integer, "TACCEPTED_CULTURES", "ACCP_CULT"),
    (Effect::NavalMorale, Unit::Decimal, "LEDGER_NAVAL_MORALE", "NAVALMORALE"),
    (Effect::TradeEfficiency, Unit::Percentage, "TRADE_EFFICIENCY", "TRADEEFF"),
    (Effect::TradeRange, Unit::Whole, "MODIFIER_TRADE_RANGE", "TRADERANGE"),
    (Effect::Range, Unit::Whole, "MODIFIER_COLONIAL_RANGE", "COLONIALRANGE"),
    (Effect::ColonialGrowth, Unit::Whole, "MODIFIER_COLONIAL_GROWTH", "COLONIALGROWTH"),
    (Effect::Maintenance, Unit::Percentage, "naval_maintenance", "NAVALMAIN"),
    (Effect::LandMorale, Unit::Decimal, "LEDGER_LAND_MORALE", "LANDMORALE"),
    (Effect::SupplyLimit, Unit::Percentage, "SUPPLY_LIMIT", "SUPPLYLIMIT"),
    (Effect::MilitaryTactics, Unit::Tactics, "MILITARY_TACTICS", "MILTACTICS"),
    (Effect::Combatwidth, Unit::Whole, "COMBAT_WIDTH", "COMBATWIDTH"),
    (Effect::Engagement, Unit::Whole, "ENGAGEMENT_WIDTH", "ENGAGEMENT"),
    (Effect::Maneuver, Unit::Percentage, "improved_manuever_new", "MANEUVER"),
    (Effect::InfFire, Unit::Decimal, "LEDGER_INFANTRY_FIRE", "LANDMORALE"),
    (Effect::InfShock, Unit::Decimal, "LEDGER_INFANTRY_SHOCK", "LANDMORALE"),
    (Effect::CavFire, Unit::Decimal, "LEDGER_CAVALRY_FIRE", "LANDMORALE"),
    (Effect::CavShock, Unit::Decimal, "LEDGER_CAVALRY_SHOCK", "LANDMORALE"),
    (Effect::ArtFire, Unit::Decimal, "LEDGER_ARTILLERY_FIRE", "LANDMORALE"),
    (Effect::ArtShock, Unit::Decimal, "LEDGER_ARTILLERY_SHOCK", "LANDMORALE"),
];

impl Effect {
    fn total(self, raw: i32, value: GameText) -> GResult<GameText> {
        use Effect::*;
        let prefix: &[u8] = match self {
            Maintenance if raw > 0 => b"\xa7R+",
            LandMorale | NavalMorale | SupplyLimit | Maneuver if raw > 0 => b"\xa7G+",
            LandMorale | NavalMorale | SupplyLimit | Maneuver | Maintenance | Combatwidth | Engagement | InfFire | InfShock | CavFire | CavShock | ArtFire
            | ArtShock => b"+",
            _ => return Ok(value),
        };
        let reset: &[u8] = if prefix == b"+" { b"" } else { b"\xa7!" };
        text([prefix, value.as_bytes(), reset].concat())
    }

    fn raw(self, m: &Memory, record: usize) -> GResult<i32> {
        if self == Self::ColonialGrowth {
            let mut out = 0i32;
            GROWTH.target().call(m, [record, std::ptr::from_mut(&mut out) as usize])?;
            return Ok(out);
        }
        Ok(m.i32(record + self as usize)?)
    }
    fn applies(self, raw: i32) -> bool {
        raw > 0 || self == Self::DevelopmentCostModifier && raw < 0
    }
    fn increase(self, m: &Memory, unit: Unit, raw: i32) -> GResult<GameText> {
        match self {
            Self::DevelopmentCostModifier => percentage(m, DEVELOPMENT, raw),
            Self::Combatwidth | Self::Engagement => decimal(m, raw, 0),
            _ => match unit {
                Unit::Integer => text(raw.to_string()),
                Unit::Whole => number(m, raw),
                Unit::Decimal | Unit::Tactics => decimal(m, raw, 2),
                Unit::Percentage => decimal(m, raw.wrapping_mul(100), 0),
            },
        }
    }
}

fn decimal(m: &Memory, raw: i32, places: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| DECIMAL.target().call(m, [out, std::ptr::from_ref(&raw) as usize, places, 0]))?.1)
}

fn percentage(m: &Memory, formatter: GameFunction<4>, raw: i32) -> GResult<GameText> {
    let amount = raw.wrapping_mul(100);
    text(game_string::written(m, |out| formatter.call(m, [out, std::ptr::from_ref(&amount) as usize, 0, 0]))?.1)
}

pub(in crate::domain) fn number(m: &Memory, raw: i32) -> GResult<GameText> {
    text(game_string::written(m, |out| NUMBER.call(m, [out, std::ptr::from_ref(&raw) as usize]))?.1)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    pub buildings: GameText,
    pub enable: GameText,
    pub abilities: Vec<unlocks::Ability>,
    pub units: [Tip; Country::UNIT_KINDS],
    effects: [GameText; FIELDS.len()],
}
impl History {
    pub fn effect(&self, effect: Effect) -> &GameText {
        let index = FIELDS.iter().position(|item| item.0 == effect).expect("technology effect");
        &self.effects[index]
    }

    pub(super) fn variable_bytes(&self) -> usize {
        bytes(&[&self.buildings, &self.enable])
            + self.units.iter().map(Tip::bytes).sum::<usize>()
            + self.effects.iter().map(GameText::byte_len).sum::<usize>()
            + sum(&self.abilities, |ability| bytes(&[&ability.name, &ability.sprite]))
    }
}

fn key(suffix: &str, researched: bool) -> GResult<CString> {
    let prefix = if researched { "CV_RESEARCHED" } else { "CV_NOTRESEARCHED" };
    let suffix = if !researched && suffix == "TRADEEFF" { "RADEEFF" } else { suffix };
    let tail = if suffix == "MANEUVER" { "_NEW" } else { "" };
    CString::new(format!("{prefix}_{suffix}_TOOLTIP{tail}")).map_err(|_| "invalid technology history key".to_string().into())
}

// Both native formatters move their string argument and substitute LEVEL as
// an integer. Pass an owned game string so a long name can be moved safely.
fn entry(m: &Memory, level: i32, researched: bool, suffix: &str, value: &GameText) -> GResult<GameText> {
    let key = key(suffix, researched)?;
    let (formatter, field) = if suffix == "GOV_FORM" { (UNLOCK, c"NAME") } else { (INCREASE, c"NUM") };
    text(game_string::with_string(m, value.as_bytes(), |arg| {
        Ok(game_string::written(m, |out| {
            formatter.call(m, [out, key.as_ptr() as usize, field.as_ptr() as usize, arg, c"LEVEL".as_ptr() as usize, std::ptr::from_ref(&level) as usize])
        })?
        .1)
    })?)
}

const UNIT_KEYS: [&str; Country::UNIT_KINDS] = ["INFANTRY", "CAVALRY", "ARTILLERY", "HEAVY_SHIP", "LIGHT_SHIP", "GALLEY", "TRANSPORT"];

pub(super) fn history(
    m: &Memory,
    c: Country,
    actor: Tag,
    category: &technology::Category,
    definitions: &[Option<eu4_harmony_core_native::objects::Building>],
) -> GResult<History> {
    let levels = m.ptr(category.address + technology::CATEGORY_LEVELS)?;
    let mut history = History { buildings: loc(m, "CV_TECH_BUILDINGS")?, ..Default::default() };
    for (unit, key) in history.units.iter_mut().zip(UNIT_KEYS) {
        *unit = Tip::new(loc(m, &format!("LEDGER_{key}"))?, loc(m, &format!("{key}_DESC"))?);
    }
    for (item, &(effect, _, title, _)) in history.effects.iter_mut().zip(FIELDS) {
        *item = loc(m, title)?;
        if effect == Effect::MilitaryTactics {
            let base = format_text(m, c"TRADE_BASE_VALUE", &[(c"VAL", b"0.5")])?;
            *item = lines(&[item, &base])?;
        }
    }

    for index in 0..=category.last {
        let level = m.ptr(levels + index as usize * 8)?;
        if level == 0 {
            return Err("missing technology history level".to_string().into());
        }
        let researched = index <= category.level;
        let append = |item: &mut GameText, suffix: &str, value: &GameText| -> GResult<()> {
            let line = entry(m, index, researched, suffix, value)?;
            *item = lines(&[item, &line])?;
            Ok(())
        };
        for building in unlocks::buildings(m, level, c, definitions, true)? {
            append(&mut history.buildings, "GOV_FORM", &building.tooltip)?;
        }
        let next = index - 1 == category.level;
        let abilities = unlocks::abilities(m, level, next)?;
        for ability in &abilities {
            append(&mut history.enable, "GOV_FORM", &ability.name)?;
        }
        if next {
            history.abilities = abilities;
        }
        // The primitive restriction only applies to the next-level items.
        for (unit, names) in history.units.iter_mut().zip(unlocks::available_units(m, c, actor, level, false)?) {
            for name in names {
                append(&mut unit.main, "GOV_FORM", &name)?;
            }
        }
        for (item, &(effect, unit, _, suffix)) in history.effects.iter_mut().zip(FIELDS) {
            let raw = effect.raw(m, level)?;
            if effect.applies(raw) {
                append(item, suffix, &effect.increase(m, unit, raw)?)?;
            }
        }
    }
    Ok(history)
}

const COMBAT: [[(Effect, &CStr); 2]; 3] = [
    [(Effect::InfFire, c"INF_FIRE_INCREASE"), (Effect::InfShock, c"INF_SHO_INCREASE")],
    [(Effect::CavFire, c"CAV_FIRE_INCREASE"), (Effect::CavShock, c"CAV_SHO_INCREASE")],
    [(Effect::ArtFire, c"ART_FIRE_INCREASE"), (Effect::ArtShock, c"ART_SHO_INCREASE")],
];

fn changes(m: &Memory, level: usize, items: impl Iterator<Item = (Effect, &'static CStr)>) -> GResult<GameText> {
    let mut result = Vec::new();
    for (effect, key) in items {
        let raw = effect.raw(m, level)?;
        if raw > 0 {
            let value = decimal(m, raw, 2)?;
            result.extend_from_slice(format_text(m, key, &[(c"VALUE", value.as_bytes())])?.as_bytes());
        }
    }
    text(result)
}

pub(super) fn combat_changes(m: &Memory, level: usize, kind: usize) -> GResult<GameText> {
    changes(m, level, COMBAT[kind].into_iter())
}

static CAPACITY: CheckedCall<4> = CheckedCall::direct(0x1005fd6, "e8 a5 ed 23 ff", "Governing capacity for the next technology");
static COST_CHANGE: CheckedCall<4> = CheckedCall::direct(0x10068cf, "e8 9c 74 4b 00", "Development cost for the next technology");

fn next(m: &Memory, level: usize, effect: Effect, raw: i32, title: &str) -> GResult<GameText> {
    use Effect::*;
    let name = loc(m, title)?;
    let tooltip = match effect {
        GoverningCapacity => {
            game_string::written(m, |out| {
                CAPACITY.target().call(m, [out, c"TECH_GOVERNING_CAPACITY".as_ptr() as usize, c"VAL".as_ptr() as usize, std::ptr::from_ref(&raw) as usize])
            })?
            .1
        }
        DevelopmentCostModifier => [name.as_bytes(), b": ", percentage(m, COST_CHANGE.target(), raw)?.as_bytes()].concat(),
        AllowedIdeaGroups => [name.as_bytes(), b": \xa7G", raw.to_string().as_bytes(), b"\xa7!"].concat(),
        AcceptedCultures => [name.as_bytes(), b": \xa7G+", raw.to_string().as_bytes(), b"\xa7!"].concat(),
        ProductionEfficiency | AdministrativeEfficiency | TradeEfficiency => {
            let prefix: &[u8] = if effect == TradeEfficiency { b"\xa7W" } else { b"" };
            [prefix, name.as_bytes(), b": \xa7G+", number(m, raw.wrapping_mul(100))?.as_bytes(), b"%\xa7!"].concat()
        }
        Maintenance | SupplyLimit => {
            let color: &[u8] = if effect == Maintenance { b" \xa7R+" } else { b": \xa7G+" };
            [b"\xa7W", name.as_bytes(), color, decimal(m, raw.wrapping_mul(100), 0)?.as_bytes(), b"%\xa7!"].concat()
        }
        Combatwidth | Engagement => [loc(m, "COMBAT_WIDTH")?.as_bytes(), b": \xa7G+", decimal(m, raw, 0)?.as_bytes(), b"\xa7!"].concat(),
        InfFire | CavFire | ArtFire => changes(m, level, COMBAT.iter().map(|pair| pair[0]))?.into_bytes(),
        InfShock | CavShock | ArtShock => changes(m, level, COMBAT.iter().map(|pair| pair[1]))?.into_bytes(),
        Maneuver => [name.as_bytes(), b": \xa7G+", decimal(m, raw.wrapping_mul(100), 0)?.as_bytes(), b"%\xa7!"].concat(),
        _ => [b"\xa7W", name.as_bytes(), b": \xa7G+", decimal(m, raw, 2)?.as_bytes(), b"\xa7!"].concat(),
    };
    text(tooltip.strip_suffix(b"\n").unwrap_or(&tooltip))
}

pub(super) fn benefits(m: &Memory, record: usize, changes_only: bool) -> GResult<Vec<Benefit>> {
    let mut result = Vec::new();
    for &(effect, unit, title, _) in FIELDS {
        let raw = effect.raw(m, record)?;
        if changes_only && !effect.applies(raw) {
            continue;
        }
        let value = if effect == Effect::GoverningCapacity { number(m, raw)? } else { unit.format(m, raw)? };
        let value = if changes_only { value } else { effect.total(raw, value)? };
        let tooltip = if changes_only { next(m, record, effect, raw, title)? } else { GameText::empty() };
        result.push(Benefit { effect, value, tooltip });
    }
    Ok(result)
}

#[test]
fn cumulative_totals_color_only_positive_morale_supply_maneuver_and_maintenance() {
    use Effect::*;
    let total = |effect: Effect, raw, value: &str| effect.total(raw, text(value).unwrap()).unwrap().into_bytes();
    assert_eq!(total(Maintenance, 100, "10%"), b"\xa7R+10%\xa7!");
    assert_eq!(total(SupplyLimit, 0, "0%"), b"+0%");
    assert_eq!(total(Maneuver, 100, "10%"), b"\xa7G+10%\xa7!");
    assert_eq!(total(LandMorale, 2500, "2.50"), b"\xa7G+2.50\xa7!");
    assert_eq!(total(NavalMorale, 0, "0.00"), b"+0.00");
    assert_eq!(total(InfFire, 350, "0.35"), b"+0.35");
    assert_eq!(total(Combatwidth, 5000, "5"), b"+5");
    assert_eq!(total(TradeEfficiency, 100, "10%"), b"10%");
}

#[test]
fn technology_history_uses_the_game_keys_for_future_levels() {
    assert_eq!(key("TRADEEFF", false).unwrap().as_c_str(), c"CV_NOTRESEARCHED_RADEEFF_TOOLTIP");
    assert_eq!(key("TRADEEFF", true).unwrap().as_c_str(), c"CV_RESEARCHED_TRADEEFF_TOOLTIP");
    assert_eq!(key("MANEUVER", false).unwrap().as_c_str(), c"CV_NOTRESEARCHED_MANEUVER_TOOLTIP_NEW");
    assert!(Effect::DevelopmentCostModifier.applies(-50));
    assert!(!Effect::TradeEfficiency.applies(-50));
    assert!(!Effect::AdministrativeEfficiency.applies(0));
}
