use super::*;
pub const UNIT_KINDS: usize = 7;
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

#[derive(Clone, Copy)]
pub enum Unit {
    Integer,
    Whole,
    Decimal,
    Percentage,
    Tactics,
}

// The history and the research items use different keys and precision.
// Keep the spelling of the game's keys, including RADEEFF and manuever.
pub const FIELDS: &[(Effect, Unit, &str, &str)] = &[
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
    pub fn applies(self, raw: i32) -> bool {
        raw > 0 || self == Self::DevelopmentCostModifier && raw < 0
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    pub buildings: GameText,
    pub enable: GameText,
    pub abilities: Vec<unlocks::Ability>,
    pub units: [Tip; UNIT_KINDS],
    pub effects: [GameText; FIELDS.len()],
}

impl History {
    pub fn effect(&self, effect: Effect) -> &GameText {
        let index = FIELDS.iter().position(|item| item.0 == effect).expect("technology effect");
        &self.effects[index]
    }

    pub fn variable_bytes(&self) -> usize {
        bytes(&[&self.buildings, &self.enable])
            + self.units.iter().map(Tip::bytes).sum::<usize>()
            + self.effects.iter().map(GameText::byte_len).sum::<usize>()
            + sum(&self.abilities, |ability| bytes(&[&ability.name, &ability.sprite]))
    }
}
