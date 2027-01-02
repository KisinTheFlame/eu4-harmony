//! The ledger constructor pairs one enumerator and one value provider per
//! table. Identify the installed pair instead of assuming a page number.
use super::*;
pub use eu4_harmony_core_domain::builders::catalog::Table;
use eu4_harmony_core_native::points::GameFunction;

pub(super) struct Source {
    pub table: Table,
    pub rows: GameFunction<1>,
    pub value: GameFunction<5>,
}
const TABLES: &[Source] = &[
    Source { table: Table::Countries, rows: GameFunction::at(0x1198a90), value: GameFunction::at(0x1198bd0) },
    Source { table: Table::Government, rows: GameFunction::at(0x1198a90), value: GameFunction::at(0x119a230) },
    Source { table: Table::Scores, rows: GameFunction::at(0x119ad20), value: GameFunction::at(0x119ae90) },
    Source { table: Table::TeamScores, rows: GameFunction::at(0x119abf0), value: GameFunction::at(0x119b780) },
    Source { table: Table::AgeScores, rows: GameFunction::at(0x119ad20), value: GameFunction::at(0x119b450) },
    Source { table: Table::ScoreGraph, rows: GameFunction::at(0x1197360), value: GameFunction::at(0x11abb70) },
    Source { table: Table::Technology, rows: GameFunction::at(0x119cbd0), value: GameFunction::at(0x119cce0) },
    Source { table: Table::Religions, rows: GameFunction::at(0x1198040), value: GameFunction::at(0x11981c0) },
    Source { table: Table::Regions, rows: GameFunction::at(0x1196440), value: GameFunction::at(0x1196500) },
    Source { table: Table::Provinces, rows: GameFunction::at(0x1193f90), value: GameFunction::at(0x1194070) },
    Source { table: Table::GlobalProvinces, rows: GameFunction::at(0x11956c0), value: GameFunction::at(0x1195aa0) },
    Source { table: Table::ColoniesAvailable, rows: GameFunction::at(0x1196ce0), value: GameFunction::at(0x1196df0) },
    Source { table: Table::SizeGraph, rows: GameFunction::at(0x1197360), value: GameFunction::at(0x1197680) },
    Source { table: Table::Colonies, rows: GameFunction::at(0x11a5c60), value: GameFunction::at(0x11a5d50) },
    Source { table: Table::Advisors, rows: GameFunction::at(0x119d050), value: GameFunction::at(0x119d220) },
    Source { table: Table::Leaders, rows: GameFunction::at(0x119d7a0), value: GameFunction::at(0x119d8e0) },
    Source { table: Table::Rulers, rows: GameFunction::at(0x1198a90), value: GameFunction::at(0x119f270) },
    Source { table: Table::Emperors, rows: GameFunction::at(0x119e740), value: GameFunction::at(0x119e890) },
    Source { table: Table::PreviousRulers, rows: GameFunction::at(0x11a4750), value: GameFunction::at(0x11a4860) },
    Source { table: Table::Projects, rows: GameFunction::at(0x11a5150), value: GameFunction::at(0x11a5350) },
    Source { table: Table::Land, rows: GameFunction::at(0x1198a90), value: GameFunction::at(0x119fc70) },
    Source { table: Table::Armies, rows: GameFunction::at(0x1198a90), value: GameFunction::at(0x11a05a0) },
    Source { table: Table::Naval, rows: GameFunction::at(0x1198a90), value: GameFunction::at(0x11a0100) },
    Source { table: Table::Navies, rows: GameFunction::at(0x1198a90), value: GameFunction::at(0x11a2b40) },
    Source { table: Table::ArmyLosses, rows: GameFunction::at(0x1198a90), value: GameFunction::at(0x11a1210) },
    Source { table: Table::NavalLosses, rows: GameFunction::at(0x1198a90), value: GameFunction::at(0x11a3720) },
    Source { table: Table::NationalArmies, rows: GameFunction::at(0x11a69d0), value: GameFunction::at(0x11a6a90) },
    Source { table: Table::NationalNavies, rows: GameFunction::at(0x11a7300), value: GameFunction::at(0x11a73c0) },
    Source { table: Table::Regiments, rows: GameFunction::at(0x11a7d10), value: GameFunction::at(0x11a7e00) },
    Source { table: Table::Ships, rows: GameFunction::at(0x11a8d50), value: GameFunction::at(0x11a8e40) },
    Source { table: Table::Income, rows: GameFunction::at(0x1198a90), value: GameFunction::at(0x119c980) },
    Source { table: Table::IncomeOverview, rows: GameFunction::at(0x11a9e60), value: GameFunction::at(0x11a9ec0) },
    Source { table: Table::IncomeGraph, rows: GameFunction::at(0x1197360), value: GameFunction::at(0x11aa750) },
    Source { table: Table::InflationGraph, rows: GameFunction::at(0x1197360), value: GameFunction::at(0x11ab110) },
    Source { table: Table::TechnologyOverview, rows: GameFunction::at(0x11ad6f0), value: GameFunction::at(0x11ad750) },
    Source { table: Table::Expenses, rows: GameFunction::at(0x11add50), value: GameFunction::at(0x11addb0) },
    Source { table: Table::Loans, rows: GameFunction::at(0x11ae640), value: GameFunction::at(0x11ae790) },
    Source { table: Table::TradeNodes, rows: GameFunction::at(0x11afa10), value: GameFunction::at(0x11afb80) },
    Source { table: Table::TradeGoods, rows: GameFunction::at(0x11b0970), value: GameFunction::at(0x11b0ae0) },
    Source { table: Table::StrategicGoods, rows: GameFunction::at(0x11b0970), value: GameFunction::at(0x11b10c0) },
    Source { table: Table::Locations, rows: GameFunction::at(0x11b0360), value: GameFunction::at(0x11b0430) },
    Source { table: Table::TradeCountries, rows: GameFunction::at(0x1198a90), value: GameFunction::at(0x11a1ef0) },
    Source { table: Table::TradeCenters, rows: GameFunction::at(0x11af130), value: GameFunction::at(0x11af280) },
    Source { table: Table::Friendly, rows: GameFunction::at(0x11b21b0), value: GameFunction::at(0x11b2360) },
    Source { table: Table::Hostile, rows: GameFunction::at(0x11b2720), value: GameFunction::at(0x11b28f0) },
    Source { table: Table::Coalitions, rows: GameFunction::at(0x11b2bf0), value: GameFunction::at(0x11b2d20) },
    Source { table: Table::Claims, rows: GameFunction::at(0x11b3b50), value: GameFunction::at(0x11b3c70) },
    Source { table: Table::Wars, rows: GameFunction::at(0x11b3fe0), value: GameFunction::at(0x11b4090) },
    Source { table: Table::GreatPowers, rows: GameFunction::at(0x119c470), value: GameFunction::at(0x119c630) },
];
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1198a90usize, "48 89 6c 24 18 56 57 41 56 48 83 ec 20 48 8b 35", "Ledger Countries rows"),
        Point::keep(0x1198bd0usize, "48 8b c4 48 89 58 08 55 56 57 41 54 41 55 41 56", "Ledger Countries column values"),
        Point::keep(0x119a230usize, "41 83 f8 08 0f 87 d8 02 00 00 48 89 5c 24 08 55", "Ledger Government column values"),
        Point::keep(0x119ad20usize, "48 89 5c 24 18 48 89 6c 24 20 56 48 83 ec 20 48", "Ledger Scores rows"),
        Point::keep(0x119ae90usize, "41 83 f8 08 0f 87 19 03 00 00 48 89 5c 24 08 55", "Ledger Scores column values"),
        Point::keep(0x119abf0usize, "41 54 41 56 41 57 48 81 ec 30 04 00 00 4c 8b f9", "Ledger TeamScores rows"),
        Point::keep(0x119b780usize, "48 8b c4 48 89 58 08 4c 89 48 20 44 89 40 18 55", "Ledger TeamScores column values"),
        Point::keep(0x119b450usize, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 41", "Ledger AgeScores column values"),
        Point::keep(0x1197360usize, "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20 57", "Ledger ScoreGraph rows"),
        Point::keep(0x11abb70usize, "44 89 44 24 18 48 89 4c 24 08 53 57 41 56 48 81", "Ledger ScoreGraph column values"),
        Point::keep(0x119cbd0usize, "48 89 5c 24 18 55 56 41 56 48 83 ec 20 48 8b 35", "Ledger Technology rows"),
        Point::keep(0x119cce0usize, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55", "Ledger Technology column values"),
        Point::keep(0x1198040usize, "48 89 5c 24 08 48 89 6c 24 20 56 57 41 56 48 83", "Ledger Religions rows"),
        Point::keep(0x11981c0usize, "48 89 5c 24 08 55 56 57 41 54 41 55 41 56 41 57", "Ledger Religions column values"),
        Point::keep(0x1196440usize, "48 89 5c 24 08 48 89 74 24 18 57 48 83 ec 20 48", "Ledger Regions rows"),
        Point::keep(0x1196500usize, "48 89 5c 24 08 55 56 57 41 54 41 55 41 56 41 57", "Ledger Regions column values"),
        Point::keep(0x1193f90usize, "48 89 5c 24 18 56 48 83 ec 20 48 8b 81 80 00 00", "Ledger Provinces rows"),
        Point::keep(0x1194070usize, "48 89 5c 24 08 55 56 57 41 54 41 55 41 56 41 57", "Ledger Provinces column values"),
        Point::keep(0x11956c0usize, "48 89 5c 24 20 55 56 57 41 54 41 55 41 56 41 57", "Ledger GlobalProvinces rows"),
        Point::keep(0x1195aa0usize, "48 89 5c 24 08 55 56 57 41 54 41 55 41 56 41 57", "Ledger GlobalProvinces column values"),
        Point::keep(0x1196ce0usize, "48 89 74 24 20 57 48 83 ec 20 48 8b 15 87 91 1a", "Ledger ColoniesAvailable rows"),
        Point::keep(0x1196df0usize, "48 89 5c 24 08 48 89 74 24 20 55 57 41 56 48 8d", "Ledger ColoniesAvailable column values"),
        Point::keep(0x1197680usize, "44 89 44 24 18 48 89 4c 24 08 53 57 41 56 48 81", "Ledger SizeGraph column values"),
        Point::keep(0x11a5c60usize, "48 89 5c 24 08 48 89 6c 24 18 48 89 74 24 20 57", "Ledger Colonies rows"),
        Point::keep(0x11a5d50usize, "48 89 5c 24 08 48 89 74 24 20 55 57 41 56 48 8d", "Ledger Colonies column values"),
        Point::keep(0x119d050usize, "40 53 56 57 41 54 41 57 48 83 ec 30 48 8b f1 48", "Ledger Advisors rows"),
        Point::keep(0x119d220usize, "48 89 5c 24 08 48 89 74 24 20 55 57 41 56 48 8d", "Ledger Advisors column values"),
        Point::keep(0x119d7a0usize, "48 89 6c 24 20 57 41 56 41 57 48 83 ec 20 48 8b", "Ledger Leaders rows"),
        Point::keep(0x119d8e0usize, "41 83 f8 08 0f 87 c5 0d 00 00 48 89 5c 24 08 55", "Ledger Leaders column values"),
        Point::keep(0x119f270usize, "41 83 f8 0a 0f 87 89 09 00 00 48 89 5c 24 08 48", "Ledger Rulers column values"),
        Point::keep(0x119e740usize, "40 53 56 57 48 83 ec 20 48 8b 05 29 17 1a 01 48", "Ledger Emperors rows"),
        Point::keep(0x119e890usize, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 20 55", "Ledger Emperors column values"),
        Point::keep(0x11a4750usize, "48 89 5c 24 08 48 89 6c 24 18 48 89 74 24 20 57", "Ledger PreviousRulers rows"),
        Point::keep(0x11a4860usize, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 20 55", "Ledger PreviousRulers column values"),
        Point::keep(0x11a5150usize, "48 89 5c 24 18 48 89 6c 24 20 56 48 83 ec 20 48", "Ledger Projects rows"),
        Point::keep(0x11a5350usize, "48 89 5c 24 08 44 89 44 24 18 48 89 54 24 10 55", "Ledger Projects column values"),
        Point::keep(0x119fc70usize, "41 83 f8 07 0f 87 5c 04 00 00 48 89 5c 24 08 55", "Ledger Land column values"),
        Point::keep(0x11a05a0usize, "41 83 f8 08 0f 87 e2 0b 00 00 48 89 5c 24 08 55", "Ledger Armies column values"),
        Point::keep(0x11a0100usize, "41 83 f8 07 0f 87 6b 04 00 00 48 89 5c 24 08 48", "Ledger Naval column values"),
        Point::keep(0x11a2b40usize, "41 83 f8 08 0f 87 4d 0b 00 00 48 89 5c 24 08 48", "Ledger Navies column values"),
        Point::keep(0x11a1210usize, "41 83 f8 07 0f 87 41 0c 00 00 48 89 5c 24 08 48", "Ledger ArmyLosses column values"),
        Point::keep(0x11a3720usize, "41 83 f8 09 0f 87 7e 0f 00 00 48 89 5c 24 08 48", "Ledger NavalLosses column values"),
        Point::keep(0x11a69d0usize, "48 89 5c 24 18 56 48 83 ec 20 48 8b 05 97 94 19", "Ledger NationalArmies rows"),
        Point::keep(0x11a6a90usize, "41 83 f8 05 0f 87 5a 07 00 00 48 89 5c 24 08 48", "Ledger NationalArmies column values"),
        Point::keep(0x11a7300usize, "48 89 5c 24 18 56 48 83 ec 20 48 8b 05 67 8b 19", "Ledger NationalNavies rows"),
        Point::keep(0x11a73c0usize, "41 83 f8 06 0f 87 d7 08 00 00 48 89 5c 24 08 48", "Ledger NationalNavies column values"),
        Point::keep(0x11a7d10usize, "48 89 6c 24 20 57 48 83 ec 20 48 8b 05 57 81 19", "Ledger Regiments rows"),
        Point::keep(0x11a7e00usize, "41 83 f8 0a 0f 87 e7 0d 00 00 48 89 5c 24 08 48", "Ledger Regiments column values"),
        Point::keep(0x11a8d50usize, "48 89 6c 24 20 57 48 83 ec 20 48 8b 05 17 71 19", "Ledger Ships rows"),
        Point::keep(0x11a8e40usize, "41 83 f8 08 0f 87 91 0f 00 00 48 89 5c 24 08 48", "Ledger Ships column values"),
        Point::keep(0x119c980usize, "48 89 5c 24 18 56 48 81 ec b0 00 00 00 49 8b d9", "Ledger Income column values"),
        Point::keep(0x11a9e60usize, "48 89 5c 24 08 48 89 74 24 18 57 48 83 ec 20 48", "Ledger IncomeOverview rows"),
        Point::keep(0x11a9ec0usize, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 20 55", "Ledger IncomeOverview column values"),
        Point::keep(0x11aa750usize, "44 89 44 24 18 48 89 4c 24 08 53 57 41 56 48 81", "Ledger IncomeGraph column values"),
        Point::keep(0x11ab110usize, "44 89 44 24 18 48 89 4c 24 08 53 57 41 56 48 81", "Ledger InflationGraph column values"),
        Point::keep(0x11ad6f0usize, "48 89 5c 24 08 48 89 74 24 18 57 48 83 ec 20 48", "Ledger TechnologyOverview rows"),
        Point::keep(0x11ad750usize, "48 89 5c 24 08 55 48 8b ec 48 83 ec 40 49 8b d9", "Ledger TechnologyOverview column values"),
        Point::keep(0x11add50usize, "48 89 5c 24 08 48 89 74 24 18 57 48 83 ec 20 48", "Ledger Expenses rows"),
        Point::keep(0x11addb0usize, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 20 55", "Ledger Expenses column values"),
        Point::keep(0x11ae640usize, "48 89 5c 24 10 48 89 6c 24 18 56 57 41 56 48 83", "Ledger Loans rows"),
        Point::keep(0x11ae790usize, "41 83 f8 05 0f 87 3a 09 00 00 48 89 5c 24 08 48", "Ledger Loans column values"),
        Point::keep(0x11afa10usize, "48 89 5c 24 20 55 41 56 41 57 48 83 ec 20 48 8b", "Ledger TradeNodes rows"),
        Point::keep(0x11afb80usize, "48 89 5c 24 08 48 89 74 24 18 55 57 41 57 48 8d", "Ledger TradeNodes column values"),
        Point::keep(0x11b0970usize, "40 55 56 48 83 ec 28 48 8b f1 bd 01 00 00 00 e8", "Ledger TradeGoods rows"),
        Point::keep(0x11b0ae0usize, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 20 55", "Ledger TradeGoods column values"),
        Point::keep(0x11b10c0usize, "41 83 f8 05 0f 87 80 10 00 00 48 89 5c 24 08 4c", "Ledger StrategicGoods column values"),
        Point::keep(0x11b0360usize, "40 55 56 57 48 83 ec 20 48 8b 3d 09 fb 18 01 bd", "Ledger Locations rows"),
        Point::keep(0x11b0430usize, "48 89 5c 24 08 48 89 74 24 20 55 57 41 56 48 8b", "Ledger Locations column values"),
        Point::keep(0x11a1ef0usize, "41 83 f8 09 0f 87 ff 0b 00 00 48 89 5c 24 08 48", "Ledger TradeCountries column values"),
        Point::keep(0x11af130usize, "40 53 55 56 48 83 ec 20 48 8b 1d 39 0d 19 01 bd", "Ledger TradeCenters rows"),
        Point::keep(0x11af280usize, "41 83 f8 07 0f 87 49 07 00 00 48 89 5c 24 08 55", "Ledger TradeCenters column values"),
        Point::keep(0x11b21b0usize, "48 89 5c 24 20 55 41 56 41 57 48 83 ec 20 4c 8b", "Ledger Friendly rows"),
        Point::keep(0x11b2360usize, "48 89 5c 24 08 57 48 83 ec 40 49 8b d9 4c 8b d2", "Ledger Friendly column values"),
        Point::keep(0x11b2720usize, "40 53 41 55 41 56 41 57 48 83 ec 28 4c 8b 05 45", "Ledger Hostile rows"),
        Point::keep(0x11b28f0usize, "48 89 5c 24 08 57 48 83 ec 40 49 8b d9 4d 63 c8", "Ledger Hostile column values"),
        Point::keep(0x11b2bf0usize, "48 89 5c 24 08 48 89 6c 24 18 48 89 74 24 20 57", "Ledger Coalitions rows"),
        Point::keep(0x11b2d20usize, "48 89 5c 24 08 55 56 57 41 54 41 55 41 56 41 57", "Ledger Coalitions column values"),
        Point::keep(0x11b3b50usize, "48 89 6c 24 20 56 41 56 41 57 48 83 ec 20 4c 8b", "Ledger Claims rows"),
        Point::keep(0x11b3c70usize, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 40 49", "Ledger Claims column values"),
        Point::keep(0x11b3fe0usize, "48 89 5c 24 08 48 89 74 24 18 57 48 83 ec 20 48", "Ledger Wars rows"),
        Point::keep(0x11b4090usize, "48 89 74 24 10 57 48 83 ec 30 49 8b f1 48 8b fa", "Ledger Wars column values"),
        Point::keep(0x119c470usize, "48 89 5c 24 18 55 57 41 56 48 83 ec 20 4c 8b 0d", "Ledger GreatPowers rows"),
        Point::keep(0x119c630usize, "41 83 f8 05 0f 87 18 03 00 00 48 89 5c 24 08 48", "Ledger GreatPowers column values"),
    ]
}
pub trait IdentifyTable: Sized {
    fn identify(rows: usize, value: usize) -> Option<Self>;
}
impl IdentifyTable for Table {
    fn identify(rows: usize, value: usize) -> Option<Self> {
        if rows == 0 && value == ledger::PIE.rva() {
            return Some(Self::Pie);
        }
        TABLES.iter().find(|s| s.rows.rva() == rows && s.value.rva() == value).map(|s| s.table)
    }
}
pub(super) trait TableSource {
    fn source(self) -> &'static Source;
}
impl TableSource for Table {
    fn source(self) -> &'static Source {
        &TABLES[self as usize]
    }
}

#[cfg(test)]
#[test]
fn every_registered_pair_selects_its_own_page() {
    for s in TABLES {
        assert_eq!(Table::identify(s.rows.rva(), s.value.rva()), Some(s.table));
        assert_eq!(s.table.source().table, s.table);
    }
    assert_eq!(Table::identify(0, 0), None);
}
