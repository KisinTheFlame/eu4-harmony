use crate::commands::{write, Block};
use crate::{Ctx, GResult, Tag};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
use eu4_harmony_core_native::{
    containers,
    objects::{army_rva::FIND_ID, campaign::functions, Country},
};
use eu4_harmony_remote::choices::PowerKind;

/// The country's advisors, one pointer for each kind of monarch power, by
/// its index; a seat with none holds the game's empty advisor, whose
/// [`REAL`] method answers no.
pub const SEATS: usize = Country::ADVISOR_SEATS;
/// The world's advisor pools, an array of pointers by the country's tag
/// index; a pool's list of the advisors offered, from [`POOL_FIRST`], is of
/// nodes holding the advisor (filled in as found) and its ID at
/// [`NODE_ID`], the next node at [`NODE_NEXT`].
pub const POOLS: usize = 0x1c30;
pub const POOL_FIRST: usize = 0x10;
pub const NODE_ID: usize = 0x8;
pub const NODE_NEXT: usize = 0x18;
/// An advisor's fields: its ID (type at `+0x10`, number at `+0x14`), name,
/// skill, type, discount (what its salary is worked out from), culture and
/// religion; the method that says whether it is an advisor at all.
pub mod advisor {
    pub const ID: usize = 0x10;
    pub const NUMBER: usize = 0x14;
    pub const NAME: usize = 0x20;
    pub const SKILL: usize = 0x40;
    pub const TYPE: usize = 0x2a0;
    pub const DISCOUNT: usize = 0x2c0;
    pub const CULTURE: usize = 0x2c8;
    pub const RELIGION: usize = 0x2d0;
    pub const REAL: usize = 0x50;
    /// The type every advisor's ID has.
    pub const ID_TYPE: u32 = 51;
}
/// An advisor type's kind of monarch power, by its index, and its key.
pub mod kind {
    pub const POWER: usize = 0xfc;
    pub const KEY: usize = 0x120;
}
/// `(advisor, out, tag by value) -> out`: what hiring the advisor costs, in
/// thousandths of a ducat, as the court view's hire button checks it and
/// the hire command pays it.
pub const HIRE_COST: GameFunction<3> = GameFunction::at(0x1ac4c0);
/// `(out, tag by value, skill, power, culture, religion, &discount, text or
/// null)`: the advisor's monthly salary in thousandths of a ducat.
pub const SALARY: GameFunction<8> = GameFunction::at(0x1ac650);
/// `(advisor, out, tag by value) -> out`: what promoting the advisor costs.
pub const PROMOTE_COST: GameFunction<3> = GameFunction::at(0x1ad2d0);
/// `(advisor, tag by value, reasons or null) -> bool`: whether the country
/// may promote the advisor now, writing the court view's reasons why not.
pub const MAY_PROMOTE: GameFunction<3> = GameFunction::at(0x1ad440);
/// `(advisor, reasons or null) -> bool`: whether the advisor may be fired
/// now, writing the court view's reasons why not.
pub const MAY_FIRE: GameFunction<2> = GameFunction::at(0x1aebb0);
/// The kinds of monarch power, by the game's index.
pub const POWERS: [PowerKind; 3] = [PowerKind::Adm, PowerKind::Dip, PowerKind::Mil];
/// The most advisors a pool's list is read for.
pub const MOST: usize = 1_000;

pub fn points() -> Vec<Point> {
    vec![
        // The AI's spending reads the country's seats and each advisor's
        // power.
        Point::keep(0x11ad2eusize, "48 8d ba e0 14 00 00", "country advisors").uses(&[SEATS]),
        Point::keep(0x11ad56usize, "48 8b 86 a0 02 00 00 48 63 90 fc 00 00 00", "advisor type and power").uses(&[advisor::TYPE, kind::POWER]),
        // The pool trigger finds the country's pool; the pool's lookup walks it.
        Point::keep(0xbec432usize, "48 8b 82 30 1c 00 00", "advisor pools").uses(&[POOLS]),
        Point::keep(0x1b58fausize, "48 8b 59 10", "advisor pool list").uses(&[POOL_FIRST]),
        Point::keep(0x1b5913usize, "48 8b 5b 18 49 8d 4b 08", "advisor pool node").uses(&[NODE_NEXT, NODE_ID]),
        // The hire cost reads the salary's arguments.
        Point::keep(0x1ac4e1usize, "44 8b 81 c0 02 00 00", "advisor discount").uses(&[advisor::DISCOUNT]),
        Point::keep(0x1ac50fusize, "4c 8b 83 c8 02 00 00", "advisor culture").uses(&[advisor::CULTURE]),
        Point::keep(0x1ac4f3usize, "4c 8b 83 d0 02 00 00", "advisor religion").uses(&[advisor::RELIGION]),
        Point::keep(0x1ac51ausize, "44 8b 43 40", "advisor skill").uses(&[advisor::SKILL]),
        // The advisor type's constructor copies its key.
        Point::keep(0x1af93fusize, "48 8d 8b 20 01 00 00", "advisor type key").uses(&[kind::KEY]),
        Point::keep(HIRE_COST, "4c 8b dc 49 89 5b 10 57 48 83 ec 40 4c 8b 89 a0 02 00 00", "advisor hire cost"),
        Point::keep(SALARY, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57 48 8d ac 24 08 ff ff", "advisor salary"),
        Point::keep(PROMOTE_COST, "4c 8b dc 53 48 83 ec 40 4c 8b 89 a0 02 00 00 49 8b c0 44 8b 81 c0 02 00", "advisor promotion cost"),
        Point::keep(MAY_PROMOTE, "48 89 5c 24 08 48 89 74 24 18 48 89 54 24 10 55 57 41 56 48 8b ec 48 81", "may promote an advisor"),
        Point::keep(MAY_FIRE, "48 89 5c 24 10 48 89 7c 24 18 55 48 8d 6c 24 a9 48 81 ec a0 00 00 00", "may fire an advisor"),
    ]
}

/// Whether the object at `advisor` is an advisor, not the game's empty one.
pub fn real(m: &Memory, advisor: usize) -> GResult<bool> {
    Ok(advisor != 0 && m.vslot(advisor, advisor::REAL)? == m.at(functions::YES))
}

/// The advisor's kind of monarch power.
pub fn power(m: &Memory, advisor: usize) -> GResult<PowerKind> {
    let index = m.i32(m.ptr(advisor + advisor::TYPE)? + kind::POWER)?;
    POWERS.get(index as usize).copied().ok_or_else(|| format!("an advisor of the power {index}").into())
}

/// The game's index of a kind of monarch power.
pub fn seat(power: PowerKind) -> usize {
    POWERS.iter().position(|p| *p == power).unwrap_or(0)
}

/// A cost the game writes into an i32 of the framework's: `(advisor, out,
/// tag)`.
pub fn cost(m: &Memory, function: GameFunction<3>, advisor: usize, tag: Tag) -> GResult<i32> {
    let mut out = 0i32;
    function.call(m, [advisor, &mut out as *mut i32 as usize, tag.0 as usize])?;
    Ok(out)
}

/// The player's advisors, in the order of their seats.
pub fn seated(m: &Memory, ctx: &Ctx) -> GResult<Vec<usize>> {
    let mut found = Vec::new();
    for power in POWERS {
        let advisor = m.ptr(ctx.country.addr() + SEATS + seat(power) * 8)?;
        if real(m, advisor)? {
            found.push(advisor);
        }
    }
    Ok(found)
}

/// The advisors the player's pool offers, those not seated.
pub fn pool(m: &Memory, ctx: &Ctx) -> GResult<Vec<usize>> {
    let pools = m.ptr(ctx.world.addr() + POOLS)?;
    let index = ctx.player.index();
    if pools == 0 || index < 0 {
        return Ok(Vec::new());
    }
    let pool = m.ptr(pools + index as usize * 8)?;
    if pool == 0 {
        return Ok(Vec::new());
    }
    let seats = seated(m, ctx)?;
    let mut found = Vec::new();
    for node in containers::chain(m, m.ptr(pool + POOL_FIRST)?, NODE_NEXT, MOST)? {
        let advisor = FIND_ID.call(m, [node + NODE_ID])?;
        if real(m, advisor)? && !seats.contains(&advisor) {
            found.push(advisor);
        }
    }
    Ok(found)
}

/// An advisor's ID as the game writes it.
pub fn id_block(number: u32) -> Block {
    Block::new().word("id", number).word("type", advisor::ID_TYPE)
}

/// Hiring into the seat of a power, or, with no advisor, emptying it.
pub fn change_text(country: Tag, power: PowerKind, advisor: Option<u32>) -> String {
    let block = Block::new().tag("country", country.letters()).word("index", seat(power));
    write(
        "change_advisor",
        match advisor {
            Some(n) => block.block("advisor", id_block(n)),
            None => block,
        },
    )
}

pub fn promote_text(country: Tag, advisor: u32) -> String {
    write("promote_advisor", Block::new().block("members", Block::new().tag("dummy", country.letters()).block("dummy", id_block(advisor))))
}
