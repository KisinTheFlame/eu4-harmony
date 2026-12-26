//! Land recruitment and the template picker share a header. Keep both
//! choices in one publication so changing the picker never opens the editor.
use super::*;
use crate::domain::development::unit_text;
use crate::economy::{
    localized,
    Value::{Integer, Text},
};
use eu4_harmony_core_native::{objects::UnitType, points::GameFunction};
use std::ffi::CStr;

const FORCE_LIMIT: GameFunction<3> = GameFunction::at(0x34a660);
static PRODUCTION: CheckedCall<5> = CheckedCall::direct(0x121fcc7, "e8 d4 e5 15 ff", "Regiments in production by class");
static COUNT: CheckedCall<2> = CheckedCall::direct(0x121fcf9, "e8 32 2d b5 ff", "Regiments by class");
static COST: CheckedCall<7> = CheckedCall::direct(0x11cf03c, "e8 ef 92 17 ff", "Regular regiment base cost");
const UNIT_HELP: GameFunction<3> = GameFunction::at(0x11cda40);
const QUEUED: usize = 0x1c0;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(FORCE_LIMIT, "48 8b c4 48 89 58 08 55 56 57 41 56 41 57 48 83 ec 60", "Localized army or navy force limit with queued units"),
        PRODUCTION.point(),
        COUNT.point(),
        COST.point(),
        Point::keep(UNIT_HELP, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "Recruitment row help"),
        Point::keep(0x11ce389, "48 8b 46 08 44 39 68 38 75 0e 48 8b 40 08 48 8b 08 44 8b b9 c0 01 00 00", "Land tool queue for recruitment warning")
            .uses(&[8, 0x38, QUEUED]),
        Point::keep(0x11cdab2, "8b 56 18 85 d2", "Regular recruitment category").uses(&[0x18]),
        Point::keep(0x11ce016, "48 8b 46 10 8b 50 10", "Recruitment row unit type and kind").uses(&[0x10, UnitType::KIND]),
        Point::keep(0x11ce639, "49 83 c6 20", "Delayed unit description").uses(&[game_string::OBJECT]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LandUnit {
    pub kind: u8,
    pub name: GameText,
    pub cost: GameText,
    pub pips: [i32; 6],
    pub tooltip: GameText,
    pub delayed: GameText,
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
}

impl LandMenu {
    pub(super) fn variable_bytes(&self) -> usize {
        size_of_val(self)
            + size_of_val(&*self.units)
            + size_of_val(&*self.templates)
            + [&self.title, &self.limit, &self.production, &self.template_title, &self.create]
                .into_iter()
                .chain(&self.tabs)
                .chain(&self.stats)
                .chain(&self.classes)
                .map(GameText::byte_len)
                .sum::<usize>()
            + self.units.iter().map(|u| u.name.byte_len() + u.cost.byte_len() + u.tooltip.byte_len() + u.delayed.byte_len()).sum::<usize>()
            + self.templates.iter().map(|t| t.name.byte_len()).sum::<usize>()
    }
}

fn lookup(m: &Memory, key: &CStr) -> GResult<GameText> {
    text(game_string::localized(m, key.as_ptr() as usize)?)
}

// The regular row help interface reads only the owner, unit type and
// category. Supply the land tool's queue through a private owner, so the
// simulation never follows a pointer to the displayed window.
fn unit(m: &Memory, c: Country, u: UnitType, kind: u8, queued: i32) -> GResult<LandUnit> {
    let mut tool = [0usize; QUEUED / 8 + 1];
    tool[QUEUED / 8] = queued as usize;
    let tools = [tool.as_ptr() as usize];
    let mut owner = [0usize; 8];
    owner[1] = tools.as_ptr() as usize;
    owner[7] = Tab::Land as usize;
    let row = [0usize, owner.as_ptr() as usize, u.addr(), 0];
    let mut strings = [game_string::empty(), game_string::empty()];
    let out = strings.as_mut_ptr() as usize;
    let result = UNIT_HELP.call(m, [row.as_ptr() as usize, 0, out]);
    let main = game_string::read(m, out);
    let delayed = game_string::read(m, out + game_string::OBJECT);
    let drop_main = game_string::destroy_checked(m, out);
    game_string::destroy_checked(m, out + game_string::OBJECT)?;
    drop_main?;
    result?;
    let name = unit_text(m, u, UnitType::DISPLAY_NAME)?;
    let mut price = 0i32;
    COST.target().call(m, [c.addr(), &raw mut price as usize, 0, kind as usize, 0, 0, 0])?;
    let mut cost = ledger::decimal(m, price, 1)?;
    cost.push(0xa4);
    Ok(LandUnit {
        kind,
        name,
        cost: text(cost)?,
        tooltip: text(main?)?,
        delayed: text(delayed?)?,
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
            units.push(unit(m, c, u, kind, queued)?);
        }
    }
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
#[test]
fn land_limit_preserves_the_localized_prefix_and_single_byte_sprite_markers() {
    let prefix = b"\xa7G27/37\xa7!";
    let label = with_composition(prefix.to_vec(), [b"20".to_vec(), b"7".to_vec(), b"0".to_vec()]).unwrap();
    assert_eq!(label.as_bytes(), b"\xa7G27/37\xa7! ( 20\xa3infantry_icon_small\xa3/ 7\xa3cavalry_icon_small\xa3/ 0\xa3artillery_icon_small\xa3)");
}
