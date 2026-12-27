//! Land recruitment and the template picker share a header. Keep both
//! choices in one publication so changing the picker never opens the editor.
use super::*;
use crate::commands::movement::ArmyArray as PointerArray;
use crate::domain::development::unit_text;
use crate::economy::{
    localized,
    Value::{Integer, Text},
};
use eu4_harmony_core_native::{
    layout::PtrCArray,
    objects::{campaign::classes, UnitType},
    points::GameFunction,
};
use std::ffi::CStr;

pub(super) const FORCE_LIMIT: GameFunction<3> = GameFunction::at(0x34a660);
static PRODUCTION: CheckedCall<5> = CheckedCall::direct(0x121fcc7, "e8 d4 e5 15 ff", "Regiments in production by class");
pub(super) static COUNT: CheckedCall<2> = CheckedCall::direct(0x121fcf9, "e8 32 2d b5 ff", "Regiments by class");
static COST: CheckedCall<7> = CheckedCall::direct(0x11cf03c, "e8 ef 92 17 ff", "Regular regiment base cost");
const UNIT_HELP: GameFunction<3> = GameFunction::at(0x11cda40);
const QUEUED: usize = 0x1c0;
const CATEGORY_END: u8 = 0x17;
const MARINES: u8 = 7;
const SPECIAL_QUEUED: usize = 0x10d4;
const SPECIAL_ACTIVE: usize = 0x1c7c;
const SPECIAL_COMMAND: usize = 0x1c39920;
const SPECIAL_MEMBERS: usize = 0x1c38610;
static UNLOCKED: CheckedCall<3> = CheckedCall::direct(0x12203d9, "e8 f2 f7 1d ff", "Special unit category available to this country");
static TYPES: CheckedCall<3> = CheckedCall::direct(0x1220404, "e8 57 be 1d ff", "Valid unit types for the category");
static CATEGORY_NAME: CheckedCall<2> = CheckedCall::direct(0x11cf4c0, "e8 0b 39 91 ff", "Localized special regiment category");
static SPECIAL_COST: CheckedCall<4> = CheckedCall::direct(0x11ceff4, "e8 37 36 23 ff", "Special regiment cost with resource icons");
static SPECIAL_LIMIT: CheckedCall<3> = CheckedCall::direct(0x11cf2fa, "e8 f1 d0 22 ff", "Special regiment limit");
static COLORED_AMOUNT: CheckedCall<2> = CheckedCall::direct(0x11cf310, "e8 cb e4 2e 00", "Colored special regiment count");
static SAILORS: CheckedCall<3> = CheckedCall::direct(0x11cef53, "e8 b8 9c 91 ff", "Marine sailor requirement");
static CAN_RECRUIT: CheckedCall<6> = CheckedCall::direct(0x11c1e8b, "e8 d0 fa 23 ff", "Check a special regiment order");
static MAP_CHECK: CheckedCall<10> = CheckedCall::direct(0x122bfa6, "e8 c5 a5 11 ff", "Special regiment map recruitment check");
static TIMED: CheckedCall<1> = CheckedCall::direct(0x122c2ed, "e8 ee 64 8b ff", "Category uses provincial training time");
static TRAINING_TIME: CheckedCall<5> = CheckedCall::direct(0x122c659, "e8 62 c9 11 ff", "Regiment training time in province");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(FORCE_LIMIT, "48 8b c4 48 89 58 08 55 56 57 41 56 41 57 48 83 ec 60", "Localized army or navy force limit with queued units"),
        PRODUCTION.point(),
        COUNT.point(),
        COST.point(),
        UNLOCKED.point(),
        TYPES.point(),
        CATEGORY_NAME.point(),
        SPECIAL_COST.point(),
        SPECIAL_LIMIT.point(),
        COLORED_AMOUNT.point(),
        SAILORS.point(),
        CAN_RECRUIT.point(),
        MAP_CHECK.point(),
        TIMED.point(),
        TRAINING_TIME.point(),
        Point::keep(0x122052d, "41 83 ff 17", "End of the category loop").uses(&[CATEGORY_END as usize]),
        Point::keep(0x12203c1, "48 8d 1d 80 7f a1 00", "Special unit type pointer array").uses(&[classes::POINTER_ARRAY]),
        Point::keep(0x11cf4d2, "ff 50 50", "Localized combat class in a special regiment name").uses(&[UnitType::KIND_NAME]),
        Point::keep(0x11ceee6, "41 83 7e 30 07", "Only marines display sailors on land rows").uses(&[MARINES as usize]),
        Point::keep(0x11cef3e, "8b 40 54", "Marine sailor cost").uses(&[UnitType::MANPOWER_COST]),
        Point::keep(0x11cf2e8, "0f b7 9c 51 d4 10 00 00 03 9c 91 7c 1c 00 00", "Queued and active special regiments by category")
            .uses(&[SPECIAL_QUEUED, SPECIAL_ACTIVE]),
        Point::keep(
            0x11c1ee9,
            "c7 43 44 b9 39 00 00 48 c7 43 48 ff ff 00 00 c7 43 50 01 00 00 00 89 6b 54 89 73 58 89 43 5c 48 89 7b 60 48 8d 05 0d 7a a7 00",
            "Hire one special regiment with province, kind, category and country",
        )
        .uses(&[SPECIAL_COMMAND]),
        Point::keep(0x2287578, "b9 39 00 00 68 69 72 65 5f 73 70 65 63 69 61 6c 5f 72 65 67 69 6d 65 6e 74 00", "hire_special_regiment command token"),
        Point::method(SPECIAL_COMMAND, 0x40, 0xc2fb0, "Check the special regiment command"),
        Point::method(SPECIAL_COMMAND, 0x10, 0xc2f00, "Write the special regiment command"),
        Point::keep(0xc2f15, "48 8d 05 f4 56 b7 01", "Special regiment command members class").uses(&[SPECIAL_MEMBERS]),
        Point::keep(0xc2f29, "ba a9 2a 00 00 48 8d 43 50", "Special regiment members block"),
        Point::method(SPECIAL_MEMBERS, 0x10, 0xc7f50, "Write special regiment command members"),
        Point::keep(0xc7f61, "ba e6 00 00 00 48 8b cf 48 8b 43 10", "Special regiment country under the dummy key"),
        Point::keep(
            0xc7f85,
            "e8 06 fe 63 01 48 8d 53 0c 48 8b cf e8 5a 40 00 00 48 8d 53 08 48 8b cf e8 4e 40 00 00 48 8d 53 04 48 8b cf e8 42 40 00 00 48 8b d3",
            "Write the country, category, kind, province and count in order",
        ),
        Point::keep(UNIT_HELP, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "Recruitment row help"),
        Point::keep(0x11ce389, "48 8b 46 08 44 39 68 38 75 0e 48 8b 40 08 48 8b 08 44 8b b9 c0 01 00 00", "Land tool queue for recruitment warning")
            .uses(&[8, 0x38, QUEUED]),
        Point::keep(0x11cdab2, "8b 56 18 85 d2", "Recruitment category").uses(&[0x18]),
        Point::keep(0x11ce016, "48 8b 46 10 8b 50 10", "Recruitment row unit type and kind").uses(&[0x10, UnitType::KIND]),
        Point::keep(0x11ce639, "49 83 c6 20", "Delayed unit description").uses(&[game_string::OBJECT]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LandUnit {
    pub kind: u8,
    pub category: u8,
    pub name: GameText,
    pub cost: GameText,
    pub amount: GameText,
    pub sailors: GameText,
    pub pips: [i32; 6],
    pub tooltip: GameText,
    pub delayed: GameText,
}

impl LandUnit {
    pub fn query(&self) -> Query {
        if self.category == 0 {
            Query::Recruit(self.kind)
        } else {
            Query::SpecialLand { kind: self.kind, category: self.category }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LandMenu {
    pub title: GameText,
    pub limit: GameText,
    pub production: GameText,
    pub template_title: GameText,
    pub create: GameText,
    pub tabs: [GameText; 3],
    pub stats: [GameText; 3],
    pub classes: [GameText; 3],
    pub units: Box<[LandUnit]>,
    pub templates: Box<[Template]>,
    pub destinations: Box<[Row]>,
}

impl LandMenu {
    pub(super) fn variable_bytes(&self) -> usize {
        size_of_val(self)
            + size_of_val(&*self.units)
            + size_of_val(&*self.templates)
            + rows_bytes(&self.destinations)
            + [&self.title, &self.limit, &self.production, &self.template_title, &self.create]
                .into_iter()
                .chain(&self.tabs)
                .chain(&self.stats)
                .chain(&self.classes)
                .map(GameText::byte_len)
                .sum::<usize>()
            + self
                .units
                .iter()
                .map(|u| u.name.byte_len() + u.cost.byte_len() + u.amount.byte_len() + u.sailors.byte_len() + u.tooltip.byte_len() + u.delayed.byte_len())
                .sum::<usize>()
            + self.templates.iter().map(|t| t.name.byte_len()).sum::<usize>()
    }
}

fn lookup(m: &Memory, key: &CStr) -> GResult<GameText> {
    text(game_string::localized(m, key.as_ptr() as usize)?)
}

pub(super) fn unlocked(m: &Memory, c: Country, category: u8) -> GResult<bool> {
    Ok((2..CATEGORY_END).contains(&category) && UNLOCKED.target().call(m, [c.addr(), category.into(), 0])? as u8 != 0)
}

// The same definition can appear under several categories. The native
// category helper checks validity, and the caller selects regiments or ships.
pub(super) fn special_types_for(m: &Memory, c: Country, navy: bool, mut append: impl FnMut(UnitType, u8, u8) -> GResult<()>) -> GResult<()> {
    for category in 2..CATEGORY_END {
        if !unlocked(m, c, category)? {
            continue;
        }
        let mut types = PointerArray::new(m);
        let at = &raw mut types as usize;
        TYPES.target().call(m, [c.addr(), category.into(), at])?;
        for u in PtrCArray::<UnitType>::from_addr(at).unwrap().read(m, 7)? {
            let kind = u.kind(m)?;
            let matches = if navy { (3..=6).contains(&kind) } else { (0..=2).contains(&kind) };
            if matches {
                append(u, kind as u8, category)?;
            }
        }
    }
    Ok(())
}

fn special_types(m: &Memory, c: Country, append: impl FnMut(UnitType, u8, u8) -> GResult<()>) -> GResult<()> {
    special_types_for(m, c, false, append)
}

// State buttons and the macro builder post the same command. The members
// writer walks the stored fields backwards, starting with the country.
pub(crate) fn recruit_special(actor: Tag, province: ProvinceId, kind: u8, category: u8, count: i32) -> String {
    let fields = Block::new().tag("dummy", actor.letters()).word("dummy", category).word("dummy", kind).word("dummy", province.get()).word("dummy", count);
    commands::write("hire_special_regiment", Block::new().block("members", fields))
}

pub(super) fn can_recruit_special_any(m: &Memory, c: Country, p: Province, kind: u8, category: u8, count: i32, out: usize) -> GResult<bool> {
    if kind > 6 || !(2..CATEGORY_END).contains(&category) || count < 1 {
        return Ok(false);
    }
    Ok(CAN_RECRUIT.target().call(m, [c.addr(), category.into(), kind.into(), p.addr(), count as usize, out])? as u8 != 0)
}

pub(crate) fn can_recruit_special(m: &Memory, c: Country, p: Province, kind: u8, category: u8, count: i32, out: usize) -> GResult<bool> {
    if kind > 2 {
        return Ok(false);
    }
    can_recruit_special_any(m, c, p, kind, category, count, out)
}

pub(super) fn map_allowed(m: &Memory, c: Country, p: Province, u: UnitType, category: u8) -> GResult<bool> {
    Ok(MAP_CHECK.target().call(m, [c.addr(), p.addr(), u.addr(), category.into(), 0, 1, 0, 0, 0, 0])? as u8 != 0)
}

pub(super) fn marker(m: &Memory, c: Country, p: Province, kind: u8, category: u8, choice: &mut Choice) -> GResult<GameText> {
    let timed = TIMED.target().call(m, [category.into()])? as u8 != 0;
    choice.label = if timed { price(m, c, kind, category, Some(p))? } else { special_cost(m, c, kind, category)? };
    let days = if timed { TRAINING_TIME.target().call(m, [c.addr(), kind.into(), p.addr(), 0, 0])? as i32 } else { 0 };
    let mut duration = ledger::integer(m, days)?;
    duration.push(b' ');
    duration.extend(lookup(m, c"DAYS")?.as_bytes());
    duration.extend(b"\xa3time");
    text(duration)
}

pub(super) fn special_cost(m: &Memory, c: Country, kind: u8, category: u8) -> GResult<GameText> {
    text(game_string::written(m, |out| SPECIAL_COST.target().call(m, [c.addr(), out, category.into(), kind.into()]))?.1)
}

pub(super) fn price(m: &Memory, c: Country, kind: u8, category: u8, province: Option<Province>) -> GResult<GameText> {
    let mut price = 0i32;
    COST.target().call(m, [c.addr(), &raw mut price as usize, category.into(), kind.into(), province.map_or(0, |p| p.addr()), 0, 0])?;
    let mut cost = ledger::decimal(m, price, 1)?;
    cost.push(0xa4);
    text(cost)
}

pub(super) fn amount(m: &Memory, c: Country, category: u8) -> GResult<GameText> {
    let index = usize::from(category);
    let queued = m.u16(c.addr() + SPECIAL_QUEUED + index * 2)?;
    let active = m.i32(c.addr() + SPECIAL_ACTIVE + index * 4)?;
    let limit = SPECIAL_LIMIT.target().call(m, [c.addr(), index, 0])? as i32;
    let colored = |value: i32| {
        let fixed = value.wrapping_mul(1000);
        game_string::written(m, |out| COLORED_AMOUNT.target().call(m, [out, &raw const fixed as usize])).map(|(_, s)| s)
    };
    let mut label = colored(active.wrapping_add(i32::from(queued)))?;
    label.extend(b" / ");
    label.extend(colored(limit)?);
    text(label)
}

pub(super) fn unit_row_labels(m: &Memory, c: Country, u: UnitType, kind: u8, category: u8) -> GResult<(GameText, GameText, GameText)> {
    if category == 0 {
        Ok((unit_text(m, u, UnitType::DISPLAY_NAME)?, price(m, c, kind, 0, None)?, GameText::empty()))
    } else {
        let category_name = game_string::written(m, |out| CATEGORY_NAME.target().call(m, [out, category.into()]))?.1;
        let class = unit_text(m, u, UnitType::KIND_NAME)?;
        let name = localized(m, c"BUILD_SPECIAL_UNIT_TOOLTIP", [(c"CATEGORY", Text(&category_name)), (c"TYPE", Text(class.as_bytes()))])?;
        Ok((name, special_cost(m, c, kind, category)?, amount(m, c, category)?))
    }
}

pub(super) fn unit_help(m: &Memory, u: UnitType, category: u8, tab: Tab, queued: i32) -> GResult<(Vec<u8>, Vec<u8>)> {
    let mut tool = [0usize; QUEUED / 8 + 1];
    tool[QUEUED / 8] = queued as usize;
    let tools = [tool.as_ptr() as usize, tool.as_ptr() as usize];
    let mut owner = [0usize; 8];
    owner[1] = tools.as_ptr() as usize;
    owner[7] = tab as usize;
    let row = [0usize, owner.as_ptr() as usize, u.addr(), category.into()];
    let mut strings = [game_string::empty(), game_string::empty()];
    let out = strings.as_mut_ptr() as usize;
    let result = UNIT_HELP.call(m, [row.as_ptr() as usize, 0, out]);
    let main = game_string::read(m, out);
    let delayed = game_string::read(m, out + game_string::OBJECT);
    let drop_main = game_string::destroy_checked(m, out);
    game_string::destroy_checked(m, out + game_string::OBJECT)?;
    drop_main?;
    result?;
    Ok((main?, delayed?))
}

// The row help interface reads only the owner, unit type and
// category. Supply the land tool's queue through a private owner, so the
// simulation never follows a pointer to the displayed window.
fn unit(m: &Memory, c: Country, u: UnitType, kind: u8, category: u8, queued: i32) -> GResult<LandUnit> {
    let (main, delayed) = unit_help(m, u, category, Tab::Land, queued)?;
    let (name, cost, amount) = unit_row_labels(m, c, u, kind, category)?;
    let sailors = if category == MARINES {
        let men = u.manpower_cost(m)?;
        text(game_string::written(m, |out| SAILORS.target().call(m, [out, &raw const men as usize, 1000]))?.1)?
    } else {
        GameText::empty()
    };
    Ok(LandUnit {
        kind,
        category,
        name,
        cost,
        amount,
        sailors,
        tooltip: text(main)?,
        delayed: text(delayed)?,
        pips: [u.fire_offensive(m)?, u.fire_defensive(m)?, u.shock_offensive(m)?, u.shock_defensive(m)?, u.morale_offensive(m)?, u.morale_defensive(m)?],
    })
}

pub(super) fn capture(m: &Memory, c: Country) -> GResult<LandMenu> {
    let mut infantry = 0i32;
    let mut cavalry = 0i32;
    let mut artillery = 0i32;
    let queued = PRODUCTION
        .target()
        .call(m, [c.addr(), &raw mut infantry as usize, &raw mut cavalry as usize, &raw mut artillery as usize, Tag::NONE.0 as usize])? as i32;
    let total = [b"\xa7Y".as_slice(), &ledger::integer(m, queued)?, b"\xa7!"].concat();
    let production = localized(
        m,
        c"MACRO_LAND_UNIT_PRODUCTION",
        [(c"VAL", Text(&total)), (c"INF", Integer(infantry)), (c"CAV", Integer(cavalry)), (c"ART", Integer(artillery))],
    )?;
    // The country helper performs the same count, modifier and queue
    // queries as the tab, then calls the common colored limit formatter.
    let limit = game_string::written(m, |out| FORCE_LIMIT.call(m, [c.addr(), out, 1]))?.1;
    let count = |kind| ledger::integer(m, COUNT.target().call(m, [c.addr() + Country::UNITS, kind])? as i32);
    let limit = with_composition(limit, [count(0)?, count(1)?, count(2)?])?;
    let mut units = Vec::new();
    for kind in 0..3 {
        let Some(u) = province::selected(m, c, kind)? else { continue };
        if m.call(m.vslot(u.addr(), UnitType::VALID)?, &[u.addr()])? as u8 != 0 {
            units.push(unit(m, c, u, kind, 0, queued)?);
        }
    }
    special_types(m, c, |u, kind, category| {
        units.push(unit(m, c, u, kind, category, queued)?);
        Ok(())
    })?;
    Ok(LandMenu {
        title: lookup(m, c"MACRO_LAND_UNITS")?,
        limit,
        production,
        template_title: lookup(m, c"MACRO_LAND_TEMPLATE")?,
        create: lookup(m, c"MACRO_ADD_LAND_TEMPLATE")?,
        tabs: [lookup(m, c"MACRO_LAND_UNITS_TAB")?, lookup(m, c"MACRO_RECRUIT_MERC_TAB")?, lookup(m, c"MACRO_LAND_TEMPLATES_TAB")?],
        stats: [lookup(m, c"FIRE")?, lookup(m, c"SHOCK")?, lookup(m, c"MORALE")?],
        classes: [lookup(m, c"INFANTRY")?, lookup(m, c"CAVALRY")?, lookup(m, c"ARTILLERY")?],
        units: units.into_boxed_slice(),
        templates: templates::all(m, c)?.into_iter().filter(|t| !t.plan.fleet).collect(),
        destinations: Box::new([]),
    })
}

fn with_composition(mut limit: Vec<u8>, [infantry, cavalry, artillery]: [Vec<u8>; 3]) -> GResult<GameText> {
    limit.extend(b" ( ");
    limit.extend(infantry);
    limit.extend(b"\xa3infantry_icon_small\xa3/ ");
    limit.extend(cavalry);
    limit.extend(b"\xa3cavalry_icon_small\xa3/ ");
    limit.extend(artillery);
    limit.extend(b"\xa3artillery_icon_small\xa3)");
    text(limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn land_limit_preserves_the_localized_prefix_and_single_byte_sprite_markers() {
        let prefix = b"\xa7G27/37\xa7!";
        let label = with_composition(prefix.to_vec(), [b"20".to_vec(), b"7".to_vec(), b"0".to_vec()]).unwrap();
        assert_eq!(label.as_bytes(), b"\xa7G27/37\xa7! ( 20\xa3infantry_icon_small\xa3/ 7\xa3cavalry_icon_small\xa3/ 0\xa3artillery_icon_small\xa3)");
    }

    #[test]
    fn unlocked_land_categories_preserve_class_order_and_exclude_ships() {
        use eu4_harmony_core_native::{
            game_heap,
            test_image::{Image, Object},
        };
        extern "C" fn unlocked(_: usize, category: usize, out: usize) -> usize {
            usize::from(matches!(category, 2 | 8 | 15 | 22) && out == 0)
        }
        extern "C" fn types(country: usize, category: usize, array: &mut [usize; 3]) {
            let (first, count) = match category {
                8 => (0, 3),
                15 => (3, 1),
                _ => (0, 2),
            };
            array[1] = country + first * size_of::<usize>();
            array[2] = count | (count << 32);
        }
        extern "C" fn release(_: usize, _: usize) {}
        let image = Image::new();
        image
            .function(UNLOCKED.target().rva(), unlocked as *const ())
            .function(TYPES.target().rva(), types as *const ())
            .function(game_heap::DELETE.rva(), release as *const ());
        let units = [0, 1, 2, 5].map(|kind| Object::new(UnitType::KIND + 4).i32(UnitType::KIND, kind));
        let definitions = units.each_ref().map(Object::at);
        let country = Country::from_addr(definitions.as_ptr() as usize).unwrap();
        let mut rows = vec![];
        special_types(image.memory(), country, |_, kind, category| {
            rows.push((category, kind));
            Ok(())
        })
        .unwrap();
        assert_eq!(rows, [(2, 0), (2, 1), (8, 0), (8, 1), (8, 2), (22, 0), (22, 1)]);
    }

    #[test]
    fn special_recruitment_checks_the_selected_type_and_posts_one_regiment() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        extern "C" fn destroy(_: usize) {}
        extern "C" fn on_map(_: usize, _: usize, _: usize, category: usize, _: usize, single: usize) -> usize {
            usize::from(category == 8 && single == 1)
        }
        extern "C" fn allowed(_: usize, category: usize, kind: usize, _: usize, count: usize, _: usize) -> usize {
            usize::from((category, kind, count) == (8, 2, 1))
        }
        let image = Image::new();
        image
            .function(game_string::DESTROY_AT.rva(), destroy as *const ())
            .function(MAP_CHECK.target().rva(), on_map as *const ())
            .function(CAN_RECRUIT.target().rva(), allowed as *const ());
        let m = image.memory();
        let unit =
            Object::new(UnitType::NAME + game_string::OBJECT).u64(0, m.at(classes::UNIT_TYPE) as u64).i32(UnitType::KIND, 2).string(UnitType::NAME, "cannon");
        let country = Object::new(Country::UNIT_TYPES + 24).points_to(Country::UNIT_TYPES + 16, unit);
        let c = Country::from_addr(country.at()).unwrap();
        let actor = Tag(0x415246);
        let p = Province::from_addr(1).unwrap();
        let order = |category, key: &str| {
            let action = Action::SpecialLand { kind: 2, category, unit: text(key).unwrap() };
            let cmd = Command { owner: actor, actor, province: ProvinceId::new(183), action };
            province::choice(m, c, p, cmd).unwrap().order
        };
        let guard = order(8, "cannon").unwrap();
        assert_eq!(guard.written().unwrap(), r#"hire_special_regiment={ members={ dummy="FRA" dummy=8 dummy=2 dummy=183 dummy=1 } }"#);
        assert_eq!(guard.bytes(), "cannon".len());
        assert_eq!(order(8, "obsolete"), None);
        assert_eq!(order(2, "cannon"), None);
        assert!(!can_recruit_special(m, c, p, 2, 8, 2, 0).unwrap());
        assert!(!can_recruit_special(m, c, p, 1, 8, 1, 0).unwrap());
    }
}
