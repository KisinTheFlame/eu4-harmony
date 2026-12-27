//! The religion page's isolationism and incident descriptions. Only possible
//! incidents ask the country's script conditions, each with a fresh scope.
use super::*;
use crate::{
    conditions::Scope,
    domain::CheckedCall,
    economy::{
        localized as fill,
        Value::{Integer, Text},
        MAX_GAME_TEXT_BYTES,
    },
    Country,
};
use eu4_harmony_core_native::{containers, objects::Religion as Faith};

static USES_ISOLATIONISM: CheckedCall<1> = CheckedCall::direct(0xfe9233, "e8 28 5c a9 ff", "Check the faith and Mandate of Heaven for isolationism");
static LEVEL_TITLE: CheckedCall<2> = CheckedCall::direct(0x13aa5bf, "e8 bc 52 45 ff", "Isolationism level title");
static LEVEL_DESCRIPTION: CheckedCall<2> = CheckedCall::direct(0x13a9ffe, "e8 6d 59 45 ff", "Isolationism level description with its modifiers");
static INCIDENT_TITLE: CheckedCall<2> = CheckedCall::direct(0x13a96a0, "e8 bb 32 45 ff", "Incident title");
static INCIDENT_DESCRIPTION: CheckedCall<2> = CheckedCall::direct(0x13a96d3, "e8 78 33 45 ff", "Incident description");
const LEVEL_DATABASE: usize = 0x242bcc8;
const RECORDS: usize = 0x48;
const COUNT: usize = 0x54;
const LAST: usize = 0x5c;
const STRIDE: usize = 0x1b0;
const VALUE: usize = 0x34;
const POSSIBLE: usize = 0xfd8;
const ACTIVE: usize = 0xff0;
const PAST: usize = 0x1008;
const FRAME: usize = 0x34;
const TRIGGER: usize = 0xb8;

pub(super) fn points() -> Vec<Point> {
    vec![
        USES_ISOLATIONISM.point(),
        Point::keep(0xa7ee66, "80 3d bf 10 8c 01 00", "Mandate of Heaven for isolationism"),
        Point::keep(0xa7eeac, "80 bf 19 01 00 00 00", "State religion uses isolationism"),
        Point::keep(0x13aa58f, "49 63 af d4 0f 00 00", "Current isolationism level").uses(&[Country::ISOLATIONISM]),
        Point::keep(0x7fcb4a, "48 8b 05 77 f1 c2 01", "Isolationism level database").uses(&[LEVEL_DATABASE]),
        Point::keep(0x13a9be8, "48 63 40 5c 8b 51 54", "Last isolationism level index and record count").uses(&[LAST, COUNT]),
        Point::keep(0x13aa5ad, "48 69 cd b0 01 00 00 48 03 48 48", "Isolationism level record address").uses(&[STRIDE, RECORDS]),
        Point::keep(0x13aa0c4, "41 8b 7c 24 34", "Isolationism level value in its heading").uses(&[VALUE]),
        LEVEL_TITLE.point(),
        LEVEL_DESCRIPTION.point(),
        Point::keep(0x7ffb47, "49 8d 4e 38", "Isolationism level modifier set"),
        Point::keep(0x7ffb6b, "ff 50 50", "Describe isolationism level modifiers"),
        Point::keep(0x13aa763, "49 8d 97 d8 0f 00 00", "Possible incidents").uses(&[POSSIBLE]),
        Point::keep(0x13aa776, "49 8d 97 f0 0f 00 00", "Active incidents").uses(&[ACTIVE]),
        Point::keep(0x13aa789, "49 8d 97 08 10 00 00", "Past incidents").uses(&[PAST]),
        Point::keep(0x13a95ec, "8b 50 34", "Incident icon frame").uses(&[FRAME]),
        Point::keep(0x13a97e6, "48 81 c1 b8 00 00 00", "Possible incident conditions").uses(&[TRIGGER]),
        INCIDENT_TITLE.point(),
        INCIDENT_DESCRIPTION.point(),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shinto {
    pub isolationism: Isolationism,
    pub possible: Box<[Incident]>,
    pub active: Box<[Incident]>,
    pub past: Box<[Incident]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Isolationism {
    pub frame: i32,
    pub value: GameText,
    pub mechanic: Tip,
    pub current: Tip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Incident {
    pub frame: i32,
    pub tip: Tip,
}

impl Shinto {
    pub(super) fn bytes(&self) -> usize {
        let levels = &self.isolationism;
        size_of::<Self>()
            + levels.value.byte_len()
            + levels.mechanic.bytes()
            + levels.current.bytes()
            + [&self.possible, &self.active, &self.past]
                .into_iter()
                .map(|rows| std::mem::size_of_val(&**rows) + rows.iter().map(|row| row.tip.bytes()).sum::<usize>())
                .sum::<usize>()
    }
}

fn formatted(m: &Memory, formatter: &CheckedCall<2>, record: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| formatter.target().call(m, [record, out]))?.1)
}

struct Level {
    title: GameText,
    value: i32,
    description: GameText,
}

fn isolationism(m: &Memory, index: i32) -> GResult<Isolationism> {
    let database = m.ptr(m.at(LEVEL_DATABASE))?;
    let mut levels = Vec::new();
    let mut list = Vec::new();
    let mut last = -1;
    if database != 0 {
        let records = m.ptr(database + RECORDS)?;
        let count = containers::bounded(m.i32(database + COUNT)?, 4096)?;
        last = m.i32(database + LAST)?;
        if records == 0 && count != 0 {
            return Err("missing isolationism records".to_owned().into());
        }
        for i in 0..count {
            let at = records + i * STRIDE;
            let title = formatted(m, &LEVEL_TITLE, at)?;
            let value = m.i32(at + VALUE)?;
            let description = formatted(m, &LEVEL_DESCRIPTION, at)?;
            let heading = fill(m, c"ISOLATIONISM_LEVEL_TITLE", [(c"ISOLATIONLEVELTITLE", Text(title.as_bytes())), (c"ISOLATIONLEVEL", Integer(value))])?;
            if !list.is_empty() {
                list.push(b'\n');
            }
            list.extend_from_slice(heading.as_bytes());
            list.push(b'\n');
            list.extend_from_slice(description.as_bytes());
            if list.len() > MAX_GAME_TEXT_BYTES {
                return Err("isolationism level list exceeds capacity".to_owned().into());
            }
            levels.push(Level { title, value, description });
        }
    }

    // The label uses the database's designated last record. The country's
    // current number is an index, even when the record's script value differs.
    let mechanic = match (levels.first(), levels.get(last as usize)) {
        (Some(first), Some(last)) => fill(
            m,
            c"ISOLATIONISM_MECHANIC_DESCRIPTION",
            [
                (c"FIRSTISOLATIONLEVELNAME", Text(first.title.as_bytes())),
                (c"FIRSTISOLATIONLEVELVALUE", Text(first.value.to_string().as_bytes())),
                (c"LASTISOLATIONLEVELNAME", Text(last.title.as_bytes())),
                (c"LASTISOLATIONLEVELVALUE", Text(last.value.to_string().as_bytes())),
            ],
        )?
        .into(),
        _ => Tip::default(),
    };
    let current = levels.get(index as usize);
    let decimal = number(index)?;
    let main = fill(
        m,
        c"YOUR_CURRENT_ISOLATIONISM_INSTANT",
        [
            (c"ISOLATIONLEVELTITLE", Text(current.map_or(&[], |l| l.title.as_bytes()))),
            (c"ISOLATIONLEVEL", Text(decimal.as_bytes())),
            (c"ISOLATIONLEVELDESCRIPTION", Text(current.map_or(&[], |l| l.description.as_bytes()))),
        ],
    )?;
    let delayed = fill(m, c"ISOLATIONISM_LEVELS_LIST", [(c"ISOLATIONISMDESCRIPTIONLIST", Text(&list))])?;
    Ok(Isolationism { frame: index.wrapping_add(1), value: current.map_or(decimal, |l| l.title.clone()), mechanic, current: Tip::new(main, delayed) })
}

fn incidents(m: &Memory, vector: usize, conditions_for: Option<Tag>) -> GResult<Box<[Incident]>> {
    let mut rows = Vec::new();
    for at in containers::pointers(m, vector, 4096)? {
        if at == 0 {
            return Err("missing incident".to_owned().into());
        }
        let frame = m.i32(at + FRAME)?;
        let main = formatted(m, &INCIDENT_TITLE, at)?;
        let mut delayed = formatted(m, &INCIDENT_DESCRIPTION, at)?.into_bytes();
        if let Some(country) = conditions_for {
            if !delayed.is_empty() {
                delayed.push(b'\n');
            }
            delayed.extend(Scope::new(m, country, 0)?.formatted_lines(at + TRIGGER)?);
        }
        rows.push(Incident { frame, tip: Tip::new(main, text(delayed)?) });
    }
    Ok(rows.into())
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, faith: Faith) -> GResult<Option<Box<Shinto>>> {
    if USES_ISOLATIONISM.target().call(m, [faith.addr()])? as u8 == 0 {
        return Ok(None);
    }
    let country = ctx.country.addr();
    Ok(Some(Box::new(Shinto {
        isolationism: isolationism(m, ctx.country.isolationism(m)?)?,
        possible: incidents(m, country + POSSIBLE, Some(ctx.player))?,
        active: incidents(m, country + ACTIVE, None)?,
        past: incidents(m, country + PAST, None)?,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{conditions, CountryTable, NativeWorld};
    use eu4_harmony_core_native::test_image::{Image, Object};

    extern "C" fn unused(_: usize) -> usize {
        0
    }
    extern "C" fn enabled(faith: usize) -> usize {
        unsafe { *(faith as *const u8) as usize }
    }
    extern "C" fn title(at: usize, out: usize) -> usize {
        unsafe { game_string::set_inline(out as *mut u8, &[*(at as *const u8)]) };
        out
    }
    extern "C" fn description(at: usize, out: usize) -> usize {
        unsafe { game_string::set_inline(out as *mut u8, &[(at as *const u8).read().to_ascii_lowercase()]) };
        out
    }
    extern "C" fn scope(out: usize, country: usize, _: usize, _: usize) -> usize {
        unsafe { *(out as *mut u8) = country as u8 };
        out
    }
    extern "C" fn conditions(trigger: usize, out: usize, scope: usize, _: usize, _: usize, _: usize) -> usize {
        unsafe { game_string::set_inline(out as *mut u8, &[*(trigger as *const u8), *(scope as *const u8)]) };
        out
    }
    // Echo the substitutions so a test sees both which records were used
    // and whether the level list kept its numeric values.
    extern "C" fn substitutions(out: usize, _: usize, args: usize, count: usize) -> usize {
        let mut result = Vec::new();
        for i in 0..count {
            let arg = args + i * game_string::VALUE;
            if count == 2 && i == 1 {
                let n = unsafe { *((arg + game_string::VALUE - 8) as *const i32) };
                result.extend(n.to_string().bytes());
            } else {
                result.extend_from_slice(unsafe { game_string::raw_bytes(arg + game_string::VALUE_TEXT) }.unwrap_or_default());
            }
        }
        unsafe { game_string::set_inline(out as *mut u8, &result) };
        out
    }

    fn image() -> Image {
        let image = Image::new();
        image
            .function(game_string::DESTROY_AT.rva(), unused as *const ())
            .function(game_string::VALUE_NEW.rva(), unused as *const ())
            .function(game_string::VALUE_DESTROY.rva(), unused as *const ())
            .function(game_string::LOCALIZE_AT.rva(), substitutions as *const ())
            .function(USES_ISOLATIONISM.target().rva(), enabled as *const ())
            .function(LEVEL_TITLE.target().rva(), title as *const ())
            .function(LEVEL_DESCRIPTION.target().rva(), description as *const ())
            .function(INCIDENT_TITLE.target().rva(), title as *const ())
            .function(INCIDENT_DESCRIPTION.target().rva(), description as *const ())
            .function(conditions::SCOPE.rva(), scope as *const ())
            .function(conditions::SCOPE_DESTROY.rva(), unused as *const ())
            .function(conditions::LINES.rva(), conditions as *const ());
        image
    }

    #[test]
    fn isolationism_distinguishes_index_record_value_and_last_index() {
        let image = image();
        let records = Object::new(3 * STRIDE).u8(0, b'A').i32(VALUE, 3).u8(STRIDE, b'B').i32(STRIDE + VALUE, 6).u8(2 * STRIDE, b'C').i32(2 * STRIDE + VALUE, 8);
        let database = Object::new(LAST + 4).points_to(RECORDS, records).i32(COUNT, 3).i32(LAST, 1);
        let m = image.u64(LEVEL_DATABASE, database.at() as u64).memory();
        let level = isolationism(m, 2).unwrap();
        assert_eq!(level.mechanic.main.as_bytes(), b"A3B6");
        assert_eq!(level.frame, 3);
        assert_eq!(level.value.as_bytes(), b"C");
        assert_eq!(level.current.main.as_bytes(), b"C2c");
        assert_eq!(level.current.delayed.as_bytes(), b"A3\na\nB6\nb\nC8\nc");
        for invalid in [-1, 3] {
            let fallback = isolationism(m, invalid).unwrap();
            assert_eq!(fallback.value, number(invalid).unwrap());
            assert_eq!(fallback.current.main, fallback.value);
            assert_eq!(fallback.current.delayed, level.current.delayed);
        }
    }

    #[test]
    fn only_possible_incidents_append_their_country_conditions_in_vector_order() {
        let image = image();
        let m = image.u64(LEVEL_DATABASE, 0).memory();
        let a = Object::new(TRIGGER + 1).u8(0, b'A').i32(FRAME, 9).u8(TRIGGER, b'+');
        let b = Object::new(TRIGGER + 1).u8(0, b'B').i32(FRAME, 4).u8(TRIGGER, b'-');
        let country = Object::new(PAST + 24).vector(POSSIBLE, &[b.at() as u64, a.at() as u64]).vector(ACTIVE, &[a.at() as u64]).vector(PAST, &[b.at() as u64]);
        let ctx = Ctx {
            world: NativeWorld::from_addr(1).unwrap(),
            countries: CountryTable::from_addr(1).unwrap(),
            country: Country::from_addr(country.at()).unwrap(),
            player: Tag(u64::from(b'X')),
            date: 0,
        };
        let religion = Object::new(1);
        let faith = Faith::from_addr(religion.at()).unwrap();
        assert!(capture(m, &ctx, faith).unwrap().is_none());
        religion.set(0, &[1]);
        let page = capture(m, &ctx, faith).unwrap().unwrap();
        assert_eq!(page.possible[0].frame, 4);
        assert_eq!(page.possible[0].tip.main.as_bytes(), b"B");
        assert_eq!(page.possible[0].tip.delayed.as_bytes(), b"b\n-X");
        assert_eq!(page.possible[1].frame, 9);
        assert_eq!(page.possible[1].tip.delayed.as_bytes(), b"a\n+X");
        assert_eq!(page.active[0].tip.delayed.as_bytes(), b"a");
        assert_eq!(page.past[0].tip.delayed.as_bytes(), b"b");
        assert_eq!(page.bytes(), size_of::<Shinto>() + 4 * size_of::<Incident>() + 16);
    }
}
