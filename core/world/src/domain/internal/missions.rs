use crate::{
    commands::{write, Block},
    Country, GResult, Tag,
};
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
/// The country's missions: a game array of columns from `+0x10`, 0x18-byte
/// items, each a game array of mission series, each series with a game
/// array of its missions.
pub const MISSIONS: usize = 0x99d8;
pub const COLUMNS: usize = 0x10;
pub const COLUMN: usize = 0x18;
pub const SERIES_MISSIONS: usize = 0x120;
/// A mission: its key and its conditions (`trigger`).
pub const KEY: usize = 0x10;
pub const TRIGGER: usize = 0x70;
/// `(country, mission) -> bool`, whether the country has completed it;
/// `(mission, tag) -> bool`, whether it can complete it now.
pub const COMPLETED: GameFunction<2> = GameFunction::at(0x1796c0);
pub const CAN_COMPLETE: GameFunction<2> = GameFunction::at(0x8d4fc0);

pub fn points() -> Vec<Point> {
    vec![
        // The country's writer hands the missions to their own writer, which
        // walks the columns and each column's missions by key.
        Point::keep(0x2e10ceusize, "4d 8d 87 d8 99 00 00", "country missions").uses(&[MISSIONS]),
        Point::keep(0x44554eusize, "4c 8b 71 18 48 8b fa 48 63 41 24", "mission columns"),
        Point::keep(0x445645usize, "49 8b 5e 08 49 63 46 14", "mission column"),
        // The series' reader adds each mission it reads to the series's
        // array.
        Point::keep(0x8d78a9usize, "48 8d b5 20 01 00 00", "series missions").uses(&[SERIES_MISSIONS]),
        Point::keep(COMPLETED, "4c 8b d1 44 0f b6 ca 49 bb b3 01 00 00 00 01 00 00", "mission completed"),
        Point::keep(CAN_COMPLETE, "48 89 5c 24 08", "mission check"),
    ]
}

/// The player's missions, column by column.
pub fn columns(m: &Memory, country: Country) -> GResult<Vec<Vec<usize>>> {
    let missions = country.addr() + MISSIONS + COLUMNS;
    let (data, count) = (m.ptr(missions + containers::ARRAY_DATA)?, containers::bounded(m.i32(missions + containers::ARRAY_COUNT)?, containers::MOST)?);
    (0..count)
        .map(|i| {
            let mut missions = Vec::new();
            for series in containers::array(m, data + i * COLUMN, containers::MOST)? {
                missions.extend(containers::array(m, series + SERIES_MISSIONS, containers::MOST)?);
            }
            Ok(missions)
        })
        .collect()
}

pub fn completed(m: &Memory, country: Country, mission: usize) -> GResult<bool> {
    Ok(COMPLETED.call(m, [country.addr(), mission])? & 0xff != 0)
}

pub fn written(country: Tag, mission: &str) -> String {
    write("complete_mission", Block::new().block("members", Block::new().tag("dummy", country.letters()).quoted("dummy", mission)))
}
