use crate::Ctx;
use crate::{
    commands::{write, Block},
    Country, GResult, Tag,
};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{Religion, ReligionState, ReligionStates, World};
use eu4_harmony_core_native::points::{GameFunction, Point};
/// `(country, _, text) -> bool`: whether the country may claim to be the
/// defender of the faith of its religion, writing why not into the
/// `std::string` text when it is not null, as the religion view's button
/// asks it; the `claimdefender` command's check calls it with none. The
/// second argument is not read.
pub const MAY_CLAIM: GameFunction<3> = GameFunction::at(0x300b40);
/// What claiming it costs, a define in whole ducats, i32.
pub const COST: usize = 0x233e274;

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(MAY_CLAIM, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 88 54 24 10 55 41 54 41 55 41 56 41 57", "may claim defender of the faith"),
        // The check: the cost in thousandths against the treasury.
        Point::keep(0x300e73usize, "69 1d f7 d3 03 02 e8 03 00 00 41 39 9f b0 0b 00 00", "defender of the faith cost").uses(&[COST, Country::TREASURY]),
        // The check: the country's religion, its record among the world's,
        // and whether the record's defender is valid.
        Point::keep(
            0x3012c1usize,
            "49 8b 9f 30 0f 00 00 45 32 f6 48 8b 03 48 8b cb ff 50 40 84 c0 74 23 48 8b 05 99 eb 03 02 48 8b 88 a8 25 00 00 8b 43 70 ff c8 48 98 48 8d 1c 80 48 c1 e3 04 48 03 59 30 eb 07 48 8b 1d be 7a 15 02 80 7b 3b 00",
            "religion's defender",
        )
        .uses(&[Country::STATE_RELIGION, World::RELIGION_STATES, Religion::INDEX, ReligionStates::DATA, ReligionState::DEFENDER + 7]),
        // The claimdefender command's check asks it with no text.
        Point::keep(0xaacbf0usize, "48 8b 41 50 45 33 c0 48 c1 e8 20", "claimdefender command check"),
    ]
}

/// The country that defends the player's religion; none while none does,
/// or the player's religion is none.
pub fn defender_of(m: &Memory, ctx: &Ctx) -> GResult<Option<Tag>> {
    let Some(faith) = ctx.country.state_religion(m)? else {
        return Ok(None);
    };
    let index = faith.index(m)?;
    if index <= 0 {
        return Ok(None);
    }
    let Some(religion_states) = ctx.world.religion_states(m)? else {
        return Ok(None);
    };
    let Some(state) = religion_states.get(m, index as usize - 1)? else {
        return Ok(None);
    };
    let tag = state.defender(m)?;
    Ok(tag.valid().then_some(tag))
}

/// The command claiming it: the country alone.
pub fn command(player: Tag) -> String {
    write("claimdefender", Block::new().tag("country", player.letters()))
}
