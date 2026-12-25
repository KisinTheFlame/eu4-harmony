use super::*;
use eu4_harmony_core_native::containers;

const STATES: usize = crate::Country::STATES;
const TERRITORIES: usize = 0x98a0;
const STATE_RECORD: usize = 0x10;
const AREA: usize = 0x10;
const NAME: usize = 0x68;
const TERRITORY_SIZE: usize = 0x10;
static COPY_STATES: CheckedCall<2> = CheckedCall::direct(0xf8b1ec, "e8 af 38 23 ff", "Copy the state list for the stability page");
static SORT_STATES: CheckedCall<2> = CheckedCall::direct(0xf8b204, "e8 f7 4f 00 00", "Order states by owned development");
static RELEASE_STATES: CheckedCall<1> = CheckedCall::direct(0xf8b319, "e8 a2 37 10 ff", "Release the ordered state list");
static COPY_AREAS: CheckedCall<2> = CheckedCall::direct(0xf8b351, "e8 4a 98 33 ff", "Copy the country area list");
static SORT_AREAS: CheckedCall<2> = CheckedCall::direct(0xf8b369, "e8 f2 50 00 00", "Order areas by owned development");
static RELEASE_AREAS: CheckedCall<1> = CheckedCall::direct(0xf8b485, "e8 86 4b 13 ff", "Release the ordered area list");
static IS_STATE: CheckedCall<2> = CheckedCall::direct(0xf8b399, "e8 32 69 46 ff", "Exclude states from territory totals");
static TOTALS: CheckedCall<5> = CheckedCall::direct(0xf8b267, "e8 74 60 46 ff", "Area development, owned province count and capacity");
static COST: CheckedCall<4> = CheckedCall::direct(0xf8b279, "e8 92 62 46 ff", "Area maintenance");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf8b1e1, "49 8d 96 b0 24 00 00", "Country states").uses(&[STATES]),
        Point::keep(0xf8b346, "49 8d 96 a0 98 00 00", "Country areas").uses(&[TERRITORIES]),
        Point::keep(0xf8b230, "48 8b 04 fe 48 8b 48 10 48 8b 59 10", "Area of a state").uses(&[STATE_RECORD, AREA]),
        Point::keep(0xf8b293, "4c 8d 4b 68", "Area name").uses(&[NAME]),
        Point::keep(0xf8b46c, "48 83 c7 10", "Country area record stride").uses(&[TERRITORY_SIZE]),
        COPY_STATES.point(),
        SORT_STATES.point(),
        RELEASE_STATES.point(),
        COPY_AREAS.point(),
        SORT_AREAS.point(),
        RELEASE_AREAS.point(),
        IS_STATE.point(),
        TOTALS.point(),
        COST.point(),
    ]
}

pub(super) fn count(m: &Memory, ctx: &Ctx, states: bool) -> GResult<i32> {
    let (offset, stride) = if states { (STATES, size_of::<usize>()) } else { (TERRITORIES, TERRITORY_SIZE) };
    let source = ctx.country.addr() + offset;
    Ok(containers::span(m.ptr(source)?, m.ptr(source + size_of::<usize>())?, stride, containers::MOST)? as i32)
}

// The two sorts change their input, so give them the same private vector
// the game creates on hover and release it on every read or formatting error.
pub(super) fn capture(m: &Memory, ctx: &Ctx, states: bool) -> GResult<Tip> {
    let (offset, stride, copy, sort, release, key) = if states {
        (STATES, size_of::<usize>(), &COPY_STATES, &SORT_STATES, &RELEASE_STATES, c"STATE_ENTRY_IRO")
    } else {
        (TERRITORIES, TERRITORY_SIZE, &COPY_AREAS, &SORT_AREAS, &RELEASE_AREAS, c"TERRITORIES_ENTRY_IRO")
    };
    let country = ctx.country.addr();
    let mut vector = [0usize; 3];
    let at = vector.as_mut_ptr() as usize;
    let source = country + offset;
    copy.target().call(m, [at, source])?;
    let result = (|| -> GResult<Tip> {
        let count = containers::span(vector[0], vector[1], stride, containers::MOST)?;
        sort.target().call(m, [at, (&raw const country) as usize])?;
        let mut lines = Vec::new();
        for i in 0..count {
            let item = m.ptr(vector[0] + i * stride)?;
            let area = if states { m.ptr(m.ptr(item + STATE_RECORD)? + AREA)? } else { item };
            if !states && IS_STATE.target().call(m, [country, area])? as u8 != 0 {
                continue;
            }
            let mut development = 0i32;
            let mut provinces = 0i32;
            let mut capacity = 0i32;
            let mut cost = 0i32;
            TOTALS.target().call(m, [country, area, (&raw mut development) as usize, (&raw mut provinces) as usize, (&raw mut capacity) as usize])?;
            COST.target().call(m, [country, (&raw mut cost) as usize, area, 0])?;
            let name = game_string::read(m, area + NAME)?;
            let line = format_text(
                m,
                key,
                [
                    (c"NAME", Text(&name)),
                    (c"DEV", Integer(development / 1000)),
                    (c"PROV", Integer(provinces)),
                    (c"COST", Fixed(cost)),
                    (c"CAP", Fixed(capacity)),
                ],
            )?;
            lines.extend(line.as_bytes());
            lines.push(b'\n');
        }
        Ok(text(lines)?.into())
    })();
    release.target().call(m, [at])?;
    result
}
