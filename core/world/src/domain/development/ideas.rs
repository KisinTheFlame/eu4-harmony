use crate::Country;
use crate::GResult;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
use eu4_harmony_core_native::{containers, game_string, objects::IdeaGroup};
use eu4_harmony_remote::choices::PowerKind;
/// The idea groups' database, made on first use by its getter: the groups
/// at `+0x20` and the ideas at `+0x38`, `std::vector`s of pointers.
pub const DATABASE: usize = 0x242bce0;
pub const GROUPS: usize = 0x20;
pub const IDEAS: usize = 0x38;
/// An idea group: its key, its ideas (a `std::vector` of pointers), the
/// conditions for taking it (`trigger`) and for buying its ideas
/// (`can_buy_idea`), its category (0 administrative, 1 diplomatic, 2
/// military) and its index; whether it is free is
/// [`IdeaGroup::FREE`].
pub mod group {
    pub const KEY: usize = 0x10;
    pub const IDEAS: usize = 0x30;
    pub const TRIGGER: usize = 0x48;
    pub const CAN_BUY: usize = 0xc0;
    pub const CATEGORY: usize = 0x570;
    pub const INDEX: usize = 0x5b4;
}
/// An idea's key (an idea is of class `0x1cbaa30`).
pub const IDEA_KEY: usize = 0x158;
/// `(country) -> bool`: whether the country has an idea group slot free.
pub const SLOT_FREE: GameFunction<1> = GameFunction::at(0x32e2d0);
/// `(group, tag) -> bool`, whether the country may take the group, its
/// `trigger`: what every group's vtable holds at `+0x10`.
pub const GROUP_ALLOWED: GameFunction<2> = GameFunction::at(0x84f1c0);
/// The spending's kind for buying an idea.
pub const BUY_IDEA: i32 = 0;
pub const MOST: usize = 10_000;

pub(super) fn points() -> Vec<Point> {
    vec![
        // The getter that makes the database and keeps it in the global.
        Point::keep(0x85075ausize, "48 8b 05 7f b5 bd 01 48 85 c0", "idea groups database").uses(&[DATABASE]),
        // The buy check finds the idea in the database's ideas and its
        // group, then whether the group is free.
        Point::keep(0x94f2fbusize, "8b 4e 18 48 8b 40 38 48 8b 0c c8 48 8b 81 98 01 00 00 80 b8 68 05 00 00 00", "buy idea check")
            .uses(&[IDEAS, IdeaGroup::FREE]),
        // The country's groups taken, the first left out when free, and the
        // slots the technology gives.
        // The national ideas take no slot.
        Point::keep(
            SLOT_FREE,
            "48 8b 81 38 14 00 00 48 8b 91 40 14 00 00 48 2b d0 48 c1 fa 04 85 d2 7e 0e 48 8b 00 80 b8 68 05 00 00 00",
            "idea group slot free",
        )
        .uses(&[Country::IDEA_GROUPS, Country::IDEA_GROUPS + 8, IdeaGroup::FREE]),
        // The take command's check: not free, allowed, not taken, a slot.
        Point::keep(0x2a7e79usize, "48 8b 49 58 80 b9 68 05 00 00 00 75 55 48 8b 01 48 8b 53 50 ff 50 10", "take idea group check"),
        Point::keep(0x2a7eb6usize, "48 63 90 b4 05 00 00 48 8b 81 a0 10 00 00", "idea group taken flag").uses(&[group::INDEX, Country::ENTRY_BYTES]),
        // Whether the country has an idea: the group's ideas by the count
        // bought.
        Point::keep(0x332723usize, "48 8b 14 24 4c 8b 4a 30", "ideas of a group").uses(&[group::IDEAS]),
        // The group's reader: `trigger`, `can_buy_idea` and the category.
        Point::keep(0x851489usize, "45 89 75 5c 4d 8b 45 50", "idea group trigger"),
        Point::keep(0x851580usize, "45 89 b5 d4 00 00 00 49 8d 9d c0 00 00 00", "idea group can buy").uses(&[group::CAN_BUY]),
        Point::keep(0x851cdfusize, "45 89 b5 70 05 00 00", "idea group category").uses(&[group::CATEGORY]),
        // The group's constructor makes an idea and its key.
        Point::keep(0x84e65cusize, "48 8d 8b 58 01 00 00", "idea key").uses(&[IDEA_KEY]),
        Point::keep(GROUP_ALLOWED, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55", "idea group allowed"),
        // The spend check compares the country's points of the skill with
        // the cost.
    ]
}

/// An idea group of the database.
pub struct Group {
    pub handle: IdeaGroup,
    pub key: String,
    pub category: u32,
    pub ideas: Vec<usize>,
}

pub fn database(m: &Memory) -> GResult<usize> {
    match m.ptr(m.at(DATABASE))? {
        0 => Err("the idea groups are not read yet".to_string().into()),
        database => Ok(database),
    }
}

/// The key of the database's placeholder group, which the ideas view does
/// not show.
pub const NONE: &str = "none";

pub fn groups(m: &Memory) -> GResult<Vec<Group>> {
    containers::pointers(m, database(m)? + GROUPS, containers::MOST)?
        .into_iter()
        .map(|at| {
            let handle = IdeaGroup::from_addr(at).ok_or_else(|| "null idea group".to_string())?;
            Ok(Group {
                handle,
                key: game_string::key(m, at + group::KEY)?,
                category: m.u32(at + group::CATEGORY)?,
                ideas: containers::pointers(m, at + group::IDEAS, containers::MOST)?,
            })
        })
        .filter(|g: &GResult<Group>| g.as_ref().map_or(true, |g| g.key != NONE))
        .collect()
}

/// The player's idea groups taken, in the order taken, with the count of
/// ideas bought in each.
pub fn taken(m: &Memory, country: Country) -> GResult<Vec<(Option<IdeaGroup>, u32)>> {
    country.idea_groups().read(m, MOST)?.into_iter().map(|entry| Ok((entry.group(m)?, entry.count(m)?.max(0) as u32))).collect()
}

/// The kind of monarch power a group's ideas are bought with.
pub fn power_of(category: u32) -> PowerKind {
    match category {
        1 => PowerKind::Dip,
        2 => PowerKind::Mil,
        _ => PowerKind::Adm,
    }
}

/// The index of `idea` in the database's ideas, which the spend command
/// names it by.
pub fn idea_index(m: &Memory, idea: usize) -> GResult<u32> {
    let ideas = containers::pointers(m, database(m)? + IDEAS, containers::MOST)?;
    match ideas.iter().position(|&i| i == idea) {
        Some(i) => Ok(i as u32),
        None => Err("an idea not in the database".to_string().into()),
    }
}
