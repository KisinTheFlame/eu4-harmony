use crate::commands::{write, Block};
use crate::{Country, GResult, Tag};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
use eu4_harmony_core_native::{containers, game_string};

/// The country's rank and reform progress.
pub const RANK: usize = Country::GOVERNMENT_RANK;
pub const REFORM_PROGRESS: usize = 0x9a68;
/// The government: its type, and its reform stack, a `std::deque` of reform
/// pointers, two to a block: the block map, its size, the first element's
/// place and the count.
pub const TYPE: usize = 0x10;
pub const STACK: usize = 0x38;
pub const STACK_MAP: usize = 0x20;
pub const STACK_MAP_SIZE: usize = 0x28;
pub const STACK_FIRST: usize = 0x30;
pub const STACK_COUNT: usize = 0x38;
/// The government type: its key, and its tiers, a game array of tiers, each
/// with its key and its reforms, a game array of reforms.
pub const TYPE_KEY: usize = 0x40;
pub const TIERS: usize = 0x60;
pub const TIER_KEY: usize = 0x10;
pub const TIER_REFORMS: usize = 0x30;
/// A reform: its key, its conditions for being offered (`potential`) and
/// for being adopted (`trigger`).
pub const REFORM_KEY: usize = 0x10;
pub const POTENTIAL: usize = 0x1b0;
pub const TRIGGER: usize = 0x228;
/// `(country, key) -> bool`, whether the country may enact the reform with
/// that key in its next tier; `(country, key, free) -> bool`, whether it may
/// change a tier's reform to it, paying reform progress unless `free`.
pub const CAN_SELECT: GameFunction<2> = GameFunction::at(0x40a9d0);
pub const CAN_CHANGE: GameFunction<3> = GameFunction::at(0x40ade0);
/// `(government, out, tier)`: the reform progress enacting a reform in that
/// tier costs, in thousandths; the define of what changing one costs.
pub const SELECT_COST: GameFunction<3> = GameFunction::at(0x79ead0);
pub const CHANGE_COST: usize = 0x233e4cc;
/// `(country, reasons) -> bool`: whether the country may raise its rank,
/// writing why not into the `std::string` reasons.
pub const CAN_RAISE: GameFunction<2> = GameFunction::at(0x3167b0);
pub const MOST: usize = 1_000;
/// The spending that strengthens the government, paid in military points.
pub const STRENGTHEN: i32 = 35;
/// `(country, text) -> bool`: whether the country may strengthen its
/// government now, the spend_power check's own for the kind, writing the
/// button's tooltip: its reasons when not.
pub const CAN_STRENGTHEN: GameFunction<2> = GameFunction::at(0x3f78e0);

pub fn points() -> Vec<Point> {
    vec![
        // The select check: the reform's `potential` and `trigger`, then the
        // country's government and its type.
        Point::keep(0x40aab9usize, "48 8b 9f b8 01 00 00", "reform potential"),
        Point::keep(0x40aaefusize, "48 8b 9f 30 02 00 00 48 63 87 3c 02 00 00", "reform trigger"),
        Point::keep(0x40ab2fusize, "49 8b b6 20 14 00 00 48 85 f6 74 06 48 8b 76 10", "country government").uses(&[Country::GOVERNMENT, TYPE]),
        Point::keep(0x40ab97usize, "44 8b c0 48 8d 55 60 49 8b 8e 20 14 00 00 e8", "reform select cost"),
        Point::keep(0x40ac0ausize, "41 39 86 68 9a 00 00", "reform progress").uses(&[REFORM_PROGRESS]),
        Point::keep(0x40af54usize, "8b 05 72 35 f3 01 41 39 86 68 9a 00 00", "reform change cost").uses(&[CHANGE_COST]),
        Point::keep(CAN_SELECT, "48 89 5c 24 08 48 89 74 24 10 55 57 41 54 41 56 41 57", "reform select check"),
        Point::keep(CAN_CHANGE, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55 41 54 41 55 41 56 41 57", "reform change check"),
        // A reform's tier: the type's tiers and each tier's reforms.
        Point::keep(0x79804cusize, "48 63 41 74 45 33 ed 48 8b fa 85 c0 7e 7f 4c 8b 61 68", "government type tiers"),
        Point::keep(0x798070usize, "49 8b 04 24 48 8b 58 38 48 63 40 44", "tier reforms"),
        // The reform stack's writer.
        Point::keep(0x7aba80usize, "4c 8b 61 30 48 8b 41 38", "reform stack").uses(&[STACK_FIRST, STACK_COUNT]),
        Point::keep(0x79ddc6usize, "48 83 c3 40 e8 b1 b4 f6", "government type key"),
        Point::keep(SELECT_COST, "40 53 48 83 ec 20 41 8b c0 48 8b da 45 85 c0 79", "reform tier cost"),
        Point::keep(CAN_RAISE, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 20 55 41 54 41 55 41 56 41 57", "rank check"),
        Point::keep(0x316824usize, "45 8b be 60 28 00 00 41 ff c7", "government rank").uses(&[RANK]),
        Point::keep(
            CAN_STRENGTHEN,
            "48 89 5c 24 08 55 56 57 41 54 41 55 41 56 41 57 48 8d ac 24 10 ff ff ff 48 81 ec f0 01 00 00",
            "may strengthen the government",
        ),
        // The spend_power check's case for the kind asks it, and the check
        // builds the spending it prices from this constant: the kind,
        // military points, no values.
        Point::keep(0x94f424usize, "33 d2 48 8b cf e8 b2 84 aa ff", "strengthening's spend check"),
        Point::keep(0x1dc27e0usize, "23 00 00 00 02 00 00 00 00 00 00 00 ff ff ff ff", "strengthening's spending"),
    ]
}

/// The reforms the player has, in the order the game keeps them.
pub fn adopted(m: &Memory, government: usize) -> GResult<Vec<usize>> {
    let stack = government + STACK;
    let count = m.u64(stack + STACK_COUNT)? as usize;
    // A government awaiting its first reform can have an unallocated deque.
    if count == 0 {
        return Ok(Vec::new());
    }
    let (map, size, first) = (m.ptr(stack + STACK_MAP)?, m.u64(stack + STACK_MAP_SIZE)? as usize, m.u64(stack + STACK_FIRST)? as usize);
    if count > MOST || !size.is_power_of_two() {
        return Err("an unexpected reform stack".to_string().into());
    }
    (0..count)
        .map(|i| {
            let place = first + i;
            Ok(m.ptr(m.ptr(map + ((place >> 1) & (size - 1)) * 8)? + (place & 1) * 8)?)
        })
        .collect()
}

/// The government type's tiers, each with its key and reforms.
pub fn tiers(m: &Memory, government: usize) -> GResult<Vec<(String, Vec<usize>)>> {
    let kind = m.ptr(government + TYPE)?;
    containers::array(m, kind + TIERS, containers::MOST)?
        .into_iter()
        .map(|tier| Ok((game_string::key(m, tier + TIER_KEY)?, containers::array(m, tier + TIER_REFORMS, containers::MOST)?)))
        .collect()
}

/// Enacting a reform in the next tier.
pub fn written_select(country: Tag, reform: &str) -> String {
    let members = Block::new().tag("dummy", country.letters()).quoted("dummy", reform);
    write("select_government_reform", Block::new().block("members", members))
}

/// Changing a reached tier's reform, paying its progress: the tier's index,
/// whose reform it replaces.
pub fn written_change(country: Tag, reform: &str, tier: usize) -> String {
    let members = Block::new().tag("dummy", country.letters()).quoted("dummy", reform).word("dummy", tier).word("dummy", "no");
    write("change_to_government_reform", Block::new().block("members", members))
}

/// Raising the rank by one, with the prestige the button gives.
pub fn written_rank(country: Tag, rank: i32) -> String {
    write("government_rank_command", Block::new().tag("country", country.letters()).word("value", rank).word("prestige", "yes"))
}
