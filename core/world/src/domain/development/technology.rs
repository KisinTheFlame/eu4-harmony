use crate::Country;
use crate::GResult;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
use eu4_harmony_core_native::{containers, objects::Technology};
use eu4_harmony_remote::choices::PowerKind;
/// The technology categories: `+0x18` and `+0x20` a vector of pointers.
pub const CATEGORIES: usize = 0x242be50;
pub const CATEGORY_LIST: usize = 0x18;
/// A category's index, its levels (a vector of pointers, one a level, the
/// first the level a country starts at) and its kind of monarch power.
pub const INDEX: usize = 0x50;
pub const CATEGORY_LEVELS: usize = 0x60;
pub const CATEGORY_LEVELS_END: usize = 0x68;
pub const KIND: usize = 0x78;
/// How many months until a country has `cost` points of a kind, at its
/// monthly gain: `(country, &cost in thousandths, kind)`; 0 or less when it
/// gains none.
pub const MONTHS_UNTIL: GameFunction<3> = GameFunction::at(0x380910);
/// The most categories and levels believed.
pub const MOST: usize = 1000;

pub(super) fn points() -> Vec<Point> {
    vec![
        // The technology view reads the player's level in its category and
        // the category's number of levels.
        Point::keep(
            0x10093bcusize,
            "49 8b 87 40 24 00 00 49 89 86 50 01 00 00 4d 8b 86 40 01 00 00 45 8b 48 50 48 8b 80 28 01 00 00 42 8b 0c 88 49 8b 40 68 49 2b 40 60",
            "technology view's level",
        )
        .uses(&[Country::TECHNOLOGY, INDEX, Technology::LEVELS, CATEGORY_LEVELS_END, CATEGORY_LEVELS]),
        Point::keep(0x9bdb3usize, "48 8b 1d 96 00 39 02 48 8b 43 20 48 2b 43 18", "technology categories").uses(&[CATEGORIES, CATEGORY_LIST]),
        Point::keep(MONTHS_UNTIL, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 20 57 48 83 ec 20 8b 1a 48 8b", "months until points"),
    ]
}

/// One technology of the player's: its category, its level and its last.
pub struct Category {
    pub(super) address: usize,
    pub kind: PowerKind,
    pub index: i32,
    pub level: i32,
    pub last: i32,
}

pub fn categories(m: &Memory, country: Country) -> GResult<Vec<Category>> {
    let database = m.ptr(m.at(CATEGORIES))?;
    if database == 0 {
        return Err("no technology categories".to_string().into());
    }
    let begin = m.ptr(database + CATEGORY_LIST)?;
    let count = containers::span(begin, m.ptr(database + CATEGORY_LIST + 8)?, 8, MOST)?;
    let Some(technology) = country.technology(m)? else {
        return Err("no country technology".to_string().into());
    };
    let (level_of, end) = technology.levels().bounds(m)?;
    let known = containers::span(level_of, end, 4, MOST)?;
    let mut found = Vec::new();
    for i in 0..count {
        let category = m.ptr(begin + i * 8)?;
        let kind = match m.i32(category + KIND)? {
            0 => PowerKind::Adm,
            1 => PowerKind::Dip,
            2 => PowerKind::Mil,
            _ => continue,
        };
        let index = m.i32(category + INDEX)?;
        if index < 0 || index as usize >= known {
            return Err(format!("technology category {index} has no level").into());
        }
        let last = containers::span(m.ptr(category + CATEGORY_LEVELS)?, m.ptr(category + CATEGORY_LEVELS_END)?, 8, MOST)? as i32 - 1;
        found.push(Category { address: category, kind, index, level: m.i32(level_of + index as usize * 4)?, last });
    }
    Ok(found)
}
