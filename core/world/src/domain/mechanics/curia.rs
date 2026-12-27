use crate::Country;
use crate::{
    commands::{write, Block},
    GResult, Tag,
};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
use eu4_harmony_core_native::{
    containers,
    objects::{
        campaign::functions::PAPACY_CURIA as CURIA,
        country::{Curia, StaticModifiers},
        ModifierSet, Religion,
    },
};
use eu4_harmony_core_native::{game_string, objects::map};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PapacyState {
    pub emperor: bool,
    pub papal_state: bool,
    pub crusade: Option<Tag>,
    pub tithe_frame: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Side {
    Conciliatory = 1,
    Harsh = 2,
}

/// Sort on native values before the display rounds the election odds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CardinalValues {
    pub count: i32,
    pub chance: i32,
    pub influence: i32,
    pub invested: i32,
}

/// The papacy's actions, the game's own array of pointers (its data at
/// `+0x18`, its count at `+0x24`), which the papal action command names
/// one by its place in.
pub const PAPACY_ACTIONS: usize = 0x10;
/// A papal action: its key, a `std::string`; its place among the
/// papacy's actions, i32; its `allow` and `potential`, content triggers.
pub const ACTION_KEY: usize = 0x10;
pub const ACTION_INDEX: usize = 0x30;
pub const ACTION_ALLOW: usize = 0x38;
pub const ACTION_POTENTIAL: usize = 0xb0;
/// `(action, i32 out, tag) -> i32 out`: what the action costs the country
/// in papal influence, and from the curia's treasury, in thousandths, its
/// modifiers counted.
pub const ACTION_COST: GameFunction<3> = GameFunction::at(0xa80960);
pub const ACTION_TREASURY_COST: GameFunction<3> = GameFunction::at(0xa80a50);
/// The curia: whether it is active, a byte, which the papal action
/// command's check asks; its treasury, i32 thousandths of a ducat; the
/// golden bull enacted, a pointer, null for none.
pub const CURIA_ACTIVE: usize = Curia::ACTIVE;
pub const CURIA_TREASURY: usize = Curia::TREASURY;
pub const CURIA_BULL: usize = Curia::BULL;
pub(in crate::domain) const DESIRE: usize = Curia::DESIRE;
pub(in crate::domain) const CONTROLLER_MODIFIER: usize = StaticModifiers::CONTROLLER_MODIFIER;
pub(in crate::domain) const HAS_BENEFITS: usize = ModifierSet::HAS_BENEFITS;
/// `(curia, tag, text) -> bool`: whether the country may call the
/// ecumenical council, buy indulgence or invest papal influence in the
/// curia now, writing the papacy view's lines into the `std::string` text
/// when it is not null; the commands' checks ask them with none. Neither
/// of the first two reads its first argument.
pub const MAY_CALL_COUNCIL: GameFunction<3> = GameFunction::at(0xdbc020);
pub const MAY_BUY_INDULGENCE: GameFunction<3> = GameFunction::at(0xdbdca0);
pub const MAY_INVEST: GameFunction<3> = GameFunction::at(0xdb7c80);
/// `(curia, i32 out) -> i32 out`: what calling the council costs, and
/// `(curia, i32 out, tag) -> i32 out`: what indulgence costs the country,
/// thousandths of a ducat; and what investing costs it, thousandths of
/// papal influence.
pub const COUNCIL_PRICE: GameFunction<2> = GameFunction::at(0xdbc3a0);
pub const INDULGENCE_PRICE: GameFunction<3> = GameFunction::at(0xdbdb80);
pub const INVEST_COST: GameFunction<3> = GameFunction::at(0xdb8080);
/// How much the view's button invests, the command's `index`, a define.
pub const INVEST_AMOUNT: usize = 0x233dadc;
/// The golden bulls, a `std::map` by their keys whose node holds the bull
/// itself from [`BULL`].
pub const GOLDEN_BULLS: usize = 0x2358050;
pub const BULL: usize = 0x40;
/// `(curia, bull, tag, text) -> bool`: whether the country may enact the
/// golden bull now, as the curia controller, writing the view's lines.
pub const MAY_PICK_BULL: GameFunction<4> = GameFunction::at(0xdbf750);
/// What a golden bull costs from the curia's treasury: the value at `+0xe4`
/// of the world's `+0x2420` times a define, in thousandths.
pub const WORLD_CURIA_BASE: usize = eu4_harmony_core_native::objects::World::AGE;
pub const CURIA_BASE_VALUE: usize = 0xe4;
pub const BULL_COST_FACTOR: usize = 0x233e598;

pub(super) fn points() -> Vec<Point> {
    vec![
        // The council command's check: the religion's papacy, then its curia.
        Point::keep(0xc2d7eusize, "48 8b 89 78 05 00 00", "religion's papacy").uses(&[Religion::PAPACY]),
        Point::keep(CURIA, "40 53 48 83 ec 20 48 8b 59 60 48 8b cb 48 8b 03 ff 50 40 84 c0 74", "papacy's curia"),
        // The papal action command's execute: the action by its place, the
        // papal influence it takes, the treasury it adds to; its check, the
        // curia active.
        Point::keep(0xaab1e0usize, "48 8b 40 18", "papacy's actions").uses(&[PAPACY_ACTIONS + containers::ARRAY_DATA]),
        // The AI walks them: their data and count.
        Point::keep(0xacddfusize, "48 8b 4f 18 48 89 4c 24 20 48 63 47 24", "papacy's actions' count")
            .uses(&[PAPACY_ACTIONS + containers::ARRAY_DATA, PAPACY_ACTIONS + containers::ARRAY_COUNT]),
        Point::keep(0xaab3e3usize, "41 8b 97 50 0f 00 00", "papal influence").uses(&[Country::PAPAL_INFLUENCE]),
        Point::keep(0xaab470usize, "01 b8 00 01 00 00", "curia treasury").uses(&[CURIA_TREASURY]),
        Point::keep(0xaaba3ausize, "80 78 20 00", "curia active").uses(&[CURIA_ACTIVE]),
        // The view's tooltip: the action's key; its button: the action's
        // place; the action's lines: its allow; the execute: its potential.
        Point::keep(0x12c7ce7usize, "48 83 c2 10", "papal action key").uses(&[ACTION_KEY]),
        Point::keep(0x12c7759usize, "8b 50 30", "papal action index").uses(&[ACTION_INDEX]),
        Point::keep(0xa806d6usize, "48 83 c1 38", "papal action allow").uses(&[ACTION_ALLOW]),
        Point::keep(0xaab35busize, "48 8b 9e b8 00 00 00", "papal action potential").uses(&[ACTION_POTENTIAL + 8]),
        Point::keep(ACTION_COST, "48 89 5c 24 18 57 48 83 ec 20 48 8b da 48 8b f9 48 8b 05 59 cf 8b 01 49 c1 e8 20 4d 0f bf c8 48", "papal action cost"),
        Point::keep(
            ACTION_TREASURY_COST,
            "48 89 5c 24 18 55 56 57 48 83 ec 20 48 8b f2 48 8b e9 4c 8b 0d 67 ce 8b 01 49 c1 e8 20 49 0f bf",
            "papal action curia cost",
        ),
        Point::keep(
            MAY_CALL_COUNCIL,
            "48 89 5c 24 08 48 89 74 24 10 55 57 41 55 41 56 41 57 48 8d 6c 24 c9 48 81 ec 90 00 00 00 4d 8b f8 48 8b da",
            "may call ecumenical council",
        ),
        Point::keep(
            MAY_BUY_INDULGENCE,
            "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 48 89 4c 24 08 55 41 54 41 55 41 56 41 57 48 8d 6c 24 c9 48 81",
            "may buy indulgence",
        ),
        Point::keep(
            MAY_INVEST,
            "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55 41 56 41 57 48 8b ec 48 83 ec 60 4d 8b f0 48 8b da 48 8b f1",
            "may invest papal influence",
        ),
        Point::keep(COUNCIL_PRICE, "4c 8b d2 48 8b 41 18 48 8b 48 58 48 c1 e9 20 4c 0f bf c1", "ecumenical council price"),
        Point::keep(INDULGENCE_PRICE, "48 89 5c 24 08 4c 8b d2 49 c1 e8 20 4d 0f bf c8", "indulgence price"),
        Point::keep(INVEST_COST, "48 8b 41 18 4c 8b d2 49 c1 e8 20 4d 0f bf c8 4c 63 58 6c 44 89 1a", "papal investment cost"),
        // The view's invest button: the amount it invests.
        Point::keep(0x12cc040usize, "8b 15 96 1a 07 01", "papal investment amount").uses(&[INVEST_AMOUNT]),
        // The golden bull command's check: the bulls by their keys, the
        // bull in its node; the bull's check: the bull enacted, the cost
        // against the treasury.
        Point::keep(0x478034usize, "4c 8b 25 15 00 ee 01", "golden bulls").uses(&[GOLDEN_BULLS]),
        Point::keep(0x47812dusize, "49 8d 56 40", "golden bull in its node").uses(&[BULL]),
        Point::keep(
            MAY_PICK_BULL,
            "48 89 5c 24 18 48 89 54 24 10 48 89 4c 24 08 55 56 57 41 54 41 55 41 56 41 57 48 8d 6c 24 d9 48 81 ec a0 00 00 00",
            "may pick golden bull",
        ),
        Point::keep(0xdbf7c1usize, "49 39 9d f8 00 00 00", "golden bull enacted").uses(&[CURIA_BULL]),
        Point::keep(0xdbfc58usize, "48 8b 88 20 24 00 00 48 63 91 e4 00 00 00 48 63 05 2b e9 57 01", "golden bull cost").uses(&[
            WORLD_CURIA_BASE,
            CURIA_BASE_VALUE,
            BULL_COST_FACTOR,
        ]),
    ]
}

/// The player's papacy and its curia, while its religion has a papacy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PapacyContext {
    pub papacy: usize,
    pub curia: usize,
}

pub fn papacy(m: &Memory, country: Country) -> GResult<Option<PapacyContext>> {
    let Some(religion) = country.state_religion(m)? else {
        return Ok(None);
    };
    match religion.papacy(m)? {
        0 => Ok(None),
        papacy => Ok(Some(PapacyContext { papacy, curia: CURIA.call(m, [papacy])? })),
    }
}

/// The golden bulls, by their keys.
pub fn bulls(m: &Memory) -> GResult<Vec<(String, usize)>> {
    let head = m.ptr(m.at(GOLDEN_BULLS))?;
    if head == 0 {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for node in containers::map(m, head, containers::MOST)? {
        out.push((game_string::key(m, node + map::VALUE)?, node + BULL));
    }
    out.sort();
    Ok(out)
}

/// The commands the view's buttons post.
pub fn papal_action_text(country: Tag, index: i32) -> String {
    write("papacy_action_command", Block::new().tag("country", country.letters()).word("id", index))
}

pub fn members_text(command: &str, country: Tag) -> String {
    write(command, Block::new().block("members", Block::new().tag("dummy", country.letters())))
}

pub fn invest_text(country: Tag, amount: i32) -> String {
    write("invest_papal_influence_command", Block::new().tag("country", country.letters()).word("index", amount))
}

pub fn bull_text(country: Tag, bull: &str) -> String {
    write("pick_golden_bull", Block::new().block("members", Block::new().tag("dummy", country.letters()).quoted("dummy", bull)))
}

pub(super) fn appoint_text(country: Tag) -> String {
    let members = Block::new().tag("dummy", country.letters()).tag("dummy", country.letters()).word("dummy", "no");
    write("appoint_cardinal", Block::new().block("members", members))
}

pub(super) fn council_text(country: Tag, side: Side, concession: Option<usize>) -> String {
    let members = Block::new().word("dummy", side as u8);
    let (command, members) = match concession {
        Some(index) => ("set_council_concession", members.word("dummy", index)),
        None => ("set_council_position", members),
    };
    write(command, Block::new().block("members", members.tag("dummy", country.letters())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_self_appointment_and_council_commands_preserve_native_member_order() {
        let pope = Tag(0x0100_0001_0050_4150);
        assert_eq!(appoint_text(pope), r#"appoint_cardinal={ members={ dummy="PAP" dummy="PAP" dummy=no } }"#);
        assert_eq!(council_text(pope, Side::Harsh, None), r#"set_council_position={ members={ dummy=2 dummy="PAP" } }"#);
        assert_eq!(council_text(pope, Side::Conciliatory, Some(0)), r#"set_council_concession={ members={ dummy=1 dummy=0 dummy="PAP" } }"#);
    }
}
