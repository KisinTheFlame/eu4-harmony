use super::*;
use eu4_harmony_core_native::containers;
const DATABASE: usize = 0x242bb10;
const ORDER: usize = 0x10;
const KEY: usize = 0x18;
const CONDITIONS: usize = 0x40;
const ACTIVE: usize = 0xc98;
const PROGRESS: usize = 0xcb0;
const VISIBLE: usize = 0xcc8;
const INDEX: usize = 0x10;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x47cf2a, "48 8b 05 df eb fa 01 48 85 c0", "Disaster database").uses(&[DATABASE]),
        Point::keep(0xf86d96, "e8 85 61 4f ff 4c 8b 78 10 48 8b 40 18", "Ordered disaster definitions").uses(&[ORDER]),
        Point::keep(0xf86db9, "49 8b 3f 48 8b 5f 40 48 63 47 4c", "Disaster potential triggers").uses(&[CONDITIONS]),
        Point::keep(0xf86dd0, "48 8b 0b 48 8b 01 48 8d 54 24 40 ff 50 30", "Evaluate disaster potential with a country scope"),
        Point::keep(0xf86e01, "49 8b 86 a0 0c 00 00 49 8b 8e 98 0c 00 00", "Active disasters remain visible").uses(&[ACTIVE]),
        Point::keep(0xf896e9, "8b 51 10 49 8b 88 b0 0c 00 00 8b 0c 91", "Indexed disaster progress").uses(&[INDEX, PROGRESS]),
        Point::keep(0xf7d606, "48 03 83 c8 0c 00 00", "Disaster progress visibility").uses(&[VISIBLE]),
        Point::keep(0xf7cfc5, "49 8d 56 18 48 c7 45 d8 0f 00 00 00 48 c7 45 d0 0d 00 00 00 f2 0f 10 0d 7f 73 dc 00", "Disaster sprite prefix and key")
            .uses(&[KEY]),
    ]
}

pub(super) fn capture(m: &Memory, ctx: &Ctx) -> GResult<Box<[Entry]>> {
    let db = m.ptr(m.at(DATABASE))?;
    if db == 0 {
        return Ok(Box::default());
    }
    let country = ctx.country.addr();
    let active = containers::pointers(m, country + ACTIVE, containers::MOST)?;
    let progress = m.ptr(country + PROGRESS)?;
    let visible = m.ptr(country + VISIBLE)?;
    if progress == 0 || visible == 0 {
        return Ok(Box::default());
    }
    let mut rows = Vec::new();
    for at in containers::pointers(m, db + ORDER, containers::MOST)? {
        let running = active.contains(&at);
        if !running && !recruitment::holds(m, ctx.player, at + CONDITIONS)? {
            continue;
        }
        let id = containers::bounded(m.i32(at + INDEX)?, containers::MOST)?;
        let key = game_string::key(m, at + KEY)?;
        let value = (m.i32(progress + id * 4)? / 1000).clamp(0, 100);
        let frame = if running {
            -2
        } else if m.u8(visible + id)? == 0 {
            -3
        } else {
            value
        };
        let choice = Choice::new(localized(m, &key)?, number(format!("{value}%"))?, None)?;
        rows.push(Entry { id: id as u64, frame, choice, values: Box::new([number(format!("GFX_disaster_{key}"))?]) });
    }
    Ok(rows.into_boxed_slice())
}
