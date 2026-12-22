//! Technology totals and the changes granted by the next level share the
//! same native record layout. The two levels use different units per field.
use super::*;
use crate::domain::CheckedCall;
// The target also serves as the construction progress getter.
static GROWTH: CheckedCall<2> = CheckedCall::direct(0x100f290, "e8 5b 0d 24 ff", "Read colonial growth from a technology level");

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
    fn format(self, raw: i32) -> GResult<GameText> {
        let value = f64::from(raw) / 1000.;
        text(match self {
            Self::Integer => raw.to_string(),
            Self::Whole => format!("{value:.0}"),
            Self::Decimal => format!("{value:.2}"),
            Self::Percentage => format!("{:.0}%", value * 100.),
            Self::Tactics => format!("{value:.1}"),
        })
    }
}
pub(super) fn benefits(m: &Memory, record: usize, changes_only: bool) -> GResult<Vec<Benefit>> {
    let mut result = Vec::new();
    for (effect, unit, key) in [
        (Effect::AllowedIdeaGroups, Unit::Integer, "CV_ALLOWED_IDEA_GROUPS"),
        (Effect::GoverningCapacity, Unit::Whole, "MODIFIER_GOVERNING_CAPACITY"),
        (Effect::ProductionEfficiency, Unit::Percentage, "PRODUCTION_EFFICIENCY"),
        (Effect::AdministrativeEfficiency, Unit::Percentage, "MODIFIER_ADMINISTRATIVE_EFFICIENCY"),
        (Effect::DevelopmentCostModifier, Unit::Percentage, "DEVELOPMENT_COST"),
        (Effect::AcceptedCultures, Unit::Integer, "MODIFIER_ACCEPTED_CULTURES"),
        (Effect::NavalMorale, Unit::Decimal, "MODIFIER_NAVAL_MORALE"),
        (Effect::TradeEfficiency, Unit::Percentage, "TRADE_EFFICIENCY"),
        (Effect::TradeRange, Unit::Whole, "MODIFIER_TRADE_RANGE"),
        (Effect::Range, Unit::Whole, "MODIFIER_COLONIAL_RANGE"),
        (Effect::ColonialGrowth, Unit::Whole, "MODIFIER_COLONIAL_GROWTH"),
        (Effect::Maintenance, Unit::Percentage, "naval_maintenance"),
        (Effect::LandMorale, Unit::Decimal, "MODIFIER_LAND_MORALE"),
        (Effect::SupplyLimit, Unit::Percentage, "SUPPLY_LIMIT"),
        (Effect::MilitaryTactics, Unit::Tactics, "MODIFIER_MILITARY_TACTICS"),
        (Effect::Combatwidth, Unit::Whole, "COMBAT_WIDTH"),
        (Effect::Engagement, Unit::Whole, "ENGAGEMENT_WIDTH"),
        (Effect::Maneuver, Unit::Percentage, "LEADER_MANEUVER"),
        (Effect::InfFire, Unit::Decimal, "MODIFIER_INFANTRY_FIRE"),
        (Effect::InfShock, Unit::Decimal, "MODIFIER_INFANTRY_SHOCK"),
        (Effect::CavFire, Unit::Decimal, "MODIFIER_CAVALRY_FIRE"),
        (Effect::CavShock, Unit::Decimal, "MODIFIER_CAVALRY_SHOCK"),
        (Effect::ArtFire, Unit::Decimal, "MODIFIER_ARTILLERY_FIRE"),
        (Effect::ArtShock, Unit::Decimal, "MODIFIER_ARTILLERY_SHOCK"),
    ] {
        let raw = if effect == Effect::ColonialGrowth {
            let mut out = 0i32;
            GROWTH.target().call(m, [record, std::ptr::from_mut(&mut out) as usize])?;
            out
        } else {
            m.i32(record + effect as usize)?
        };
        if changes_only && (raw == 0 || raw < 0 && effect != Effect::DevelopmentCostModifier) {
            continue;
        }
        let name = loc(m, key)?;
        let value = unit.format(raw)?;
        let tooltip = lines(&[&name, &value])?;
        result.push(Benefit { effect, value, tooltip });
    }
    Ok(result)
}
