use crate::{
    commands::{write, Block},
    GResult, Tag,
};
use crate::{Country, NativeWorld};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::PtrVec;
use eu4_harmony_core_native::objects::{Age as NativeAge, AgeAbility};
use eu4_harmony_core_native::points::{GameFunction, Point};

/// The ages' database: its getter, which makes it on first use.
pub const AGES: GameFunction<0> = GameFunction::at(0x8db70);
/// `(country, ability, reasons) -> bool`: whether the country may take the
/// ability, writing why not into the `std::string` reasons, as the
/// command's check asks it; no for one it has taken, without a reason.
pub const CAN_TAKE: GameFunction<3> = GameFunction::at(0x3f8d30);
pub use eu4_harmony_core_native::objects::gui::MANDATE_OF_HEAVEN;
/// What an ability costs in splendor, a define, i32 thousandths.
pub const ABILITY_COST: usize = 0x233e4e4;
pub const MOST: usize = 1_000;
/// `(country, text) -> bool`: whether the country may enact its golden era
/// now, writing the ages view's button's tooltip into the `std::string`
/// text: why not, or what it brings.
pub const MAY_ENACT_GOLDEN_ERA: GameFunction<2> = GameFunction::at(0x3f9f00);
/// How many years a golden era lasts, a define, i32.
pub use crate::domain::GOLDEN_ERA_YEARS;
/// The hours of a year, as the game reckons a golden era's end.
pub const YEAR: i32 = 8760;
/// A country's golden era started after this date once it has had one.
pub const NO_GOLDEN_ERA: i32 = 0x29c77f8;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(AGES, "48 89 5c 24 10 57 48 83 ec 20 48 8b 05 5f de 39 02", "ages database"),
        Point::keep(CAN_TAKE, "48 89 5c 24 08 48 89 74 24 10 55 57", "age ability check"),
        Point::keep(0x3f8d61usize, "44 38 25 c4 71 f4 01", "Mandate of Heaven switch in age ability check").uses(&[MANDATE_OF_HEAVEN]),
        // The check: the abilities taken, then the splendor against the cost.
        Point::keep(0x3f8da7usize, "49 8b 4e 38 49 8b 46 30", "age abilities taken").uses(&[Country::AGE_ABILITIES]),
        Point::keep(0x3f8fe5usize, "8b 05 f9 54 f4 01 41 39 46 48", "age ability cost").uses(&[ABILITY_COST, Country::SPLENDOR]),
        // The world's save writer writes the age's key.
        Point::keep(0x750a43usize, "49 8b 9e 20 24 00 00 48 83 c3 10", "the age").uses(&[NativeWorld::AGE, NativeAge::KEY]),
        // The age's reader makes each ability: its index and its age.
        Point::keep(0x8c65ausize, "89 4f 10 4c 89 6f 18", "age ability index and age").uses(&[AgeAbility::INDEX, AgeAbility::AGE]),
        // The country's save writer writes each ability taken by its key.
        Point::keep(0x2dca08usize, "48 8d 8f 98 00 00 00", "age ability key").uses(&[AgeAbility::KEY]),
        // The command's reader takes the ability by its index.
        Point::keep(0x2bdb2cusize, "48 8b 43 60 48 8b 5c 24 30 48 8b 0c c8", "age abilities by index").uses(&[AgeAbility::DATABASE_LIST]),
        Point::keep(MAY_ENACT_GOLDEN_ERA, "48 89 5c 24 10 55 56 57 41 56 41 57 48 8d ac 24 70 ff ff ff 48 81 ec 90 01 00 00", "may enact golden era"),
        // The tooltip: when the golden era started, the years it lasts and
        // the months it is lengthened by.
        Point::keep(0x3f9f2busize, "8b 89 88 27 00 00 81 f9 f8 77 9c 02", "golden era start").uses(&[Country::GOLDEN_ERA_START]),
        Point::keep(0x3f9f3dusize, "69 05 89 43 f4 01 38 22 00 00", "golden era years").uses(const { &[GOLDEN_ERA_YEARS.rva()] }),
        Point::keep(0x3f9f4fusize, "8b 96 8c 27 00 00", "golden era months").uses(&[Country::GOLDEN_ERA_MONTHS]),
    ]
}

/// All age abilities in the database, in order.
pub fn all_abilities(m: &Memory) -> GResult<Vec<AgeAbility>> {
    let db = AGES.call(m, [])?;
    if db == 0 {
        return Err("ages database is null".to_string().into());
    }
    let Some(list) = db.checked_add(AgeAbility::DATABASE_LIST).and_then(PtrVec::<AgeAbility>::from_addr) else {
        return Err("ages database address overflow".to_string().into());
    };
    Ok(list.read(m, MOST)?)
}

pub fn taken(m: &Memory, country: Country) -> GResult<Vec<AgeAbility>> {
    Ok(country.age_abilities().read(m, MOST)?)
}

/// The command taking an ability, by its index, as the view's button sends
/// it.
pub fn command(player: Tag, index: i32) -> String {
    write("age_ability_command", Block::new().tag("country", player.letters()).word("which", index))
}

/// The command enacting the golden era: the country alone.
pub fn golden_era_command(player: Tag) -> String {
    write("enact_golden_age", Block::new().tag("country", player.letters()))
}
