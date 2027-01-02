use crate::{power, Country, GResult, Tag};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
use eu4_harmony_core_native::{containers, objects::Culture};
use eu4_harmony_remote::{choices::PowerKind, cultures::CultureActionKind};

/// The game's cultures, made on first use: `() -> database`, whose vector of
/// cultures by their index runs from [`ALL`] to [`ALL_END`].
pub const DATABASE: GameFunction<0> = GameFunction::at(0x27b4d0);
pub const ALL: usize = 0x28;
pub const ALL_END: usize = 0x30;
/// A culture's fields: its key's token ([`Culture::TOKEN`]), its name in the
/// player language, a `std::string`, and its index in the database, which a
/// spending carries.
pub mod culture {
    pub const NAME: usize = 0x68;
    pub const INDEX: usize = 0x90;
}
/// A country's cultures: the cultures it has promoted to accepted, a list of
/// nodes holding the culture at `+0` and the next node at
/// [`ACCEPTED_NEXT`]; and how many accepted culture slots they take, i32.
pub const ACCEPTED: usize = 0x1230;
pub const ACCEPTED_NEXT: usize = 0x10;
pub const SLOTS_USED: usize = 0x1240;
/// `(country, culture) -> bool`: whether the country accepts the culture:
/// its primary culture, one of the primary culture's group the game accepts
/// with it, or one it promoted.
pub const ACCEPTS: GameFunction<2> = GameFunction::at(0x2fc3e0);
/// `(country, AI's extra slot) -> i32`: how many accepted culture slots the
/// country has; the window passes 0.
pub const SLOTS_MAX: GameFunction<2> = GameFunction::at(0x2faaf0);
/// The buttons' checks, which write the tooltip's reasons, the points among
/// them, and answer whether the country may: `(country, culture, text or
/// null)` to make it the primary culture and to demote it, `(country,
/// culture, text or null, AI's extra slot)` to promote it, which the window
/// passes 0. Each refuses without a reason a culture its button is not
/// shown for.
pub const MAY_SET_PRIMARY: GameFunction<3> = GameFunction::at(0x2fa1f0);
pub const MAY_PROMOTE: GameFunction<4> = GameFunction::at(0x2fae60);
pub const MAY_DEMOTE: GameFunction<3> = GameFunction::at(0x2fb700);

/// The spendings' kinds, as the game names them (`0x94e1d0`):
/// `set_primary_culture`, `add_accepted_culture` and
/// `remove_accepted_culture`, all paid in diplomatic points.
pub const SET_PRIMARY: i32 = 32;
pub const PROMOTE: i32 = 33;
pub const DEMOTE: i32 = 34;

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(DATABASE, "48 89 5c 24 10 57 48 83 ec 20 48 8b 05 b7 05 1b 02", "cultures"),
        Point::keep(ACCEPTS, "48 89 5c 24 08 57 48 83 ec 20 48 8b da 48 8b f9 e8 1b 04 00 00", "accepts culture"),
        Point::keep(SLOTS_MAX, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57 48 8d 6c 24 d9 48 81 ec b0 00 00 00", "accepted culture slots"),
        Point::keep(
            MAY_SET_PRIMARY,
            "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57 48 8d ac 24 a0 fe ff ff 48 81 ec 60 02 00 00",
            "may set the primary culture",
        ),
        Point::keep(MAY_PROMOTE, "44 88 4c 24 20 4c 89 44 24 18 48 89 54 24 10 55 53 56 57 41 54 41 55 41 56 41 57", "may promote a culture"),
        Point::keep(MAY_DEMOTE, "48 89 5c 24 18 48 89 74 24 20 55 57 41 54 41 56 41 57 48 8d ac 24 40 ff ff ff", "may demote a culture"),
        // The spend_power check finds the culture by the spending's first
        // value in the cultures' vector.
        Point::keep(0x94f345usize, "e8 86 c1 92 ff 8b 4e 18 48 8b 40 28", "culture by index").uses(&[ALL]),
        Point::keep(0x94074ausize, "48 8b 58 30 48 2b 58 28", "cultures' count").uses(&[ALL, ALL_END]),
        // Whether the country accepts a culture walks its promoted ones.
        Point::keep(0x2fc414usize, "48 8b 87 30 12 00 00 48 85 c0 74 11 48 39 18 74 09 48 8b 40 10", "accepted cultures").uses(&[ACCEPTED, ACCEPTED_NEXT]),
        // The promote check compares the slots taken with the country's.
        Point::keep(0x2fb2c9usize, "0f b6 cb 41 8b 95 40 12 00 00", "accepted culture slots taken").uses(&[SLOTS_USED]),
        // The window's buttons build their spendings from the culture's
        // index: select, promote and the demote button's enabling.
        Point::keep(0xf2fd2cusize, "c7 45 80 20 00 00 00 c7 45 84 01 00 00 00", "set primary culture's spending"),
        Point::keep(0xf3005cusize, "c7 45 80 21 00 00 00 c7 45 84 01 00 00 00", "promote culture's spending"),
        Point::keep(0xf2ed86usize, "c7 45 d0 22 00 00 00 c7 45 d4 01 00 00 00", "demote culture's spending"),
        Point::keep(0xf2fd54usize, "8b 82 90 00 00 00", "culture's index").uses(&[culture::INDEX]),
        // The demote tooltip names the culture by its name.
        Point::keep(0xf2fc74usize, "49 83 c1 68", "culture's name").uses(&[culture::NAME]),
    ]
}

/// The cultures the country at `country` has promoted, in its list's order.
pub fn promoted(m: &Memory, country: Country) -> GResult<Vec<Culture>> {
    // The game walks it so too (0x2fc414): item at +0, next at
    // ACCEPTED_NEXT, no node left out.
    let nodes = containers::chain(m, m.ptr(country.addr() + ACCEPTED)?, ACCEPTED_NEXT, 10_000)?;
    let mut out = Vec::with_capacity(nodes.len());
    for node in nodes {
        if let Some(culture) = Culture::from_addr(m.ptr(node)?) {
            out.push(culture);
        }
    }
    Ok(out)
}

pub fn accepts(m: &Memory, country: Country, culture: Culture) -> GResult<bool> {
    Ok(ACCEPTS.call(m, [country.addr(), culture.addr()])? & 0xff != 0)
}

pub fn spending(action: CultureActionKind) -> i32 {
    match action {
        CultureActionKind::SetPrimary => SET_PRIMARY,
        CultureActionKind::Promote => PROMOTE,
        CultureActionKind::Demote => DEMOTE,
    }
}

/// The spend_power command a button posts for the culture of index `index`.
pub fn written(tag: Tag, action: CultureActionKind, index: i32) -> String {
    power::written(tag.letters(), spending(action), PowerKind::Dip, index)
}
