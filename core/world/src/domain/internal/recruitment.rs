//! Military orders built from the technology list and the three royal checks.
pub(in crate::domain) mod generals;
use super::*;
use crate::commands::{type_name, write, Block};
use crate::domain::{
    development::{technology, unit_text},
    CheckedCall,
};
use crate::economy::{
    localized as format_text,
    Value::{Integer, Text},
};
use eu4_harmony_core_native::{
    containers,
    objects::{list, UnitType},
    points::GameFunction,
};
const RULER: GameFunction<2> = GameFunction::at(0x307600);
const HEIR: GameFunction<4> = GameFunction::at(0x307910);
const CONSORT: GameFunction<1> = GameFunction::at(0x307810);
const PREFERRED: GameFunction<2> = GameFunction::at(0x341fc0);
static MANPOWER: CheckedCall<2> = CheckedCall::direct(0xfad5b3, "e8 88 65 75 00", "Unit selection manpower cost in whole men");
const KNOWN: usize = 0xd0;
const CHECK: usize = 0x30;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(RULER,"48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 0f","Can make the ruler a general"),
        Point::keep(HEIR,"48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 55","Can make the heir a general"),
        Point::keep(CONSORT,"48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 48","Can make the consort a general"),
        Point::keep(0x307789,"c7 40 44 5a 29 00 00 48 c7 40 48 ff ff 00 00 48 8d 05 81 4e 9b 01 48 89 07 48 89 4f 50 48 89 57 58","Convert the ruler to a general"),
        Point::keep(0x308389,"c7 40 44 5a 29 00 00 48 c7 40 48 ff ff 00 00 48 8d 05 81 42 9b 01 48 89 07 48 89 4f 50 89 57 58 c7 47 5c 01 00 00 00","Convert the heir to a general"),
        Point::keep(0x144aa98,"c7 40 44 5a 29 00 00 48 c7 40 48 ff ff 00 00 48 8d 05 72 1b 87 00 48 89 06 48 89 4e 50 44 89 76 58 c7 46 5c 02 00 00 00","Convert the consort to a general"),
        Point::keep(0xfba890,"48 8b 99 40 24 00 00 48 8b 9b d0 00 00 00","Units unlocked by technology").uses(&[crate::Country::TECHNOLOGY,KNOWN]),
        Point::keep(0xfba757,"8b b1 50 24 00 00","Current military unit group").uses(&[crate::Country::UNIT_GROUP]),
        Point::keep(0xfba8b1,"4c 8b 33 48 8b 5b 08 41 8b 85 88 0a 00 00 41 39 46 10 0f 85 e8 03 00 00 41 8b 46 14 3d 65 01 00 00 74 08 3b c6 0f 85 d5 03 00 00 41 83 be 94 00 00 00 00","Filter units by kind, group and trigger").uses(&[list::PREVIOUS,UnitType::KIND,UnitType::GROUP,UnitType::ALL_GROUPS as usize,UnitType::CONDITION_COUNT]),
        Point::keep(0xfba9e9,"49 8b be 88 00 00 00 49 63 86 94 00 00 00","Unit selection triggers").uses(&[UnitType::CONDITIONS,UnitType::CONDITION_COUNT]),
        Point::keep(0xfbaa00,"48 8b 0f 48 8b 01 48 8d 54 24 70 ff 50 30 84 c0","Test a unit trigger with the country scope").uses(&[CHECK]),
        Point::keep(0xfbab7f,"45 8b 7e 4c","Unit technology level").uses(&[UnitType::LEVEL]),
        Point::keep(PREFERRED, "48 63 c2 48 8b 84 c1 48 0d 00 00 c3", "Preferred unit by kind").uses(&[crate::Country::UNIT_TYPES]),
        Point::keep(0xfad05a,"41 8b 56 24 ff c2","Offensive fire frame").uses(&[UnitType::FIRE_OFFENSIVE]),
        Point::keep(0xfad084,"41 8b 56 28 ff c2","Defensive fire frame").uses(&[UnitType::FIRE_DEFENSIVE]),
        Point::keep(0xfad0ae,"41 8b 56 2c ff c2","Offensive shock frame").uses(&[UnitType::SHOCK_OFFENSIVE]),
        Point::keep(0xfad0d8,"41 8b 56 30 ff c2","Defensive shock frame").uses(&[UnitType::SHOCK_DEFENSIVE]),
        Point::keep(0xfad102,"41 8b 56 1c ff c2","Offensive morale frame").uses(&[UnitType::MORALE_OFFENSIVE]),
        Point::keep(0xfad12c,"41 8b 56 20 ff c2","Defensive morale frame").uses(&[UnitType::MORALE_DEFENSIVE]),
        Point::keep(0xfad51f,"8b 59 54 48 89 7c 24 38","Unit manpower cost").uses(&[UnitType::MANPOWER_COST]),
        MANPOWER.point(),
        Point::keep(0xfae1b4,"c7 43 44 58 29 00 00 48 c7 43 48 ff ff 00 00 48 89 13 48 89 4b 58 48 89 43 50","Unit selection command"),
    ]
}
fn token(m: &Memory, n: u32) -> GResult<String> {
    Ok(type_name(m, n).ok_or_else(|| format!("no command token {n:#x}"))?)
}

pub(super) fn holds(m: &Memory, actor: Tag, conditions: usize) -> GResult<bool> {
    let count = containers::bounded(m.i32(conditions + UnitType::CONDITION_COUNT - UnitType::CONDITIONS)?, containers::MOST)?;
    if count == 0 {
        return Ok(true);
    }
    let mut scope = crate::conditions::Scope::new(m, actor, 0)?;
    let start = m.ptr(conditions)?;
    for i in 0..count {
        let trigger = m.ptr(start + i * 8)?;
        if trigger == 0 || m.call(m.vslot(trigger, CHECK)?, &[trigger, scope.address()])? as u8 == 0 {
            return Ok(false);
        }
    }
    Ok(true)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnitPicker {
    pub caption: GameText,
    pub active: bool,
    pub tooltip: Tip,
    pub description: GameText,
    pub rows: Box<[UnitRow]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitRow {
    pub id: u64,
    pub name: GameText,
    pub selection: Choice,
    pub level: i32,
    pub required: GameText,
    pub level_tip: Tip,
    pub pips: [UnitPip; 6],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitPip {
    pub frame: i32,
    pub tooltip: Tip,
}

impl UnitPicker {
    pub(super) fn bytes(&self) -> usize {
        self.caption.byte_len()
            + self.tooltip.bytes()
            + self.description.byte_len()
            + std::mem::size_of_val(&*self.rows)
            + self
                .rows
                .iter()
                .map(|row| {
                    row.name.byte_len()
                        + row.selection.bytes()
                        + row.required.byte_len()
                        + row.level_tip.bytes()
                        + row.pips.iter().map(|p| p.tooltip.bytes()).sum::<usize>()
                })
                .sum::<usize>()
    }

    pub fn visible_rows(&self, outdated: bool) -> impl Iterator<Item = &UnitRow> {
        let mut top = 0;
        self.rows.iter().filter(move |row| {
            if top == 0 {
                top = row.level;
            }
            outdated || row.selection.command.is_none() || row.level == top
        })
    }
}

fn pip(m: &Memory, value: i32, key: &std::ffi::CStr, detail: &str) -> GResult<UnitPip> {
    let tooltip = if value > 0 { Tip::new(format_text(m, key, [(c"VALUE", Integer(value))])?, localized(m, detail)?) } else { Tip::default() };
    Ok(UnitPip { frame: value.saturating_add(1), tooltip })
}

fn level_label(level: i32, unlocked: bool) -> GResult<GameText> {
    let color = if unlocked { b"\xa7G" } else { b"\xa7R" };
    text([color.as_slice(), level.to_string().as_bytes(), b"\xa7!"].concat())
}

fn row(m: &Memory, unit: UnitType, id: u64, order: Option<String>) -> GResult<UnitRow> {
    let level = unit.level(m)?;
    let required = level_label(level, order.is_some())?;
    let level_tip = Tip::from(format_text(m, c"AVAILABLE_AT_MILTECH", [(c"LEVEL", Text(required.as_bytes()))])?);
    let mut main = unit_text(m, unit, UnitType::STATS)?.into_bytes();
    let manpower = unit.manpower_cost(m)?;
    if manpower > 0 {
        let amount = manpower.wrapping_mul(1000);
        let cost = game_string::written(m, |out| MANPOWER.target().call(m, [out, std::ptr::from_ref(&amount) as usize]))?.1;
        main.extend_from_slice(b"\n\n");
        main.extend_from_slice(localized(m, "MANPOWER_COST")?.as_bytes());
        main.extend_from_slice(b": ");
        main.extend_from_slice(&cost);
    }
    Ok(UnitRow {
        id,
        name: unit_text(m, unit, UnitType::DISPLAY_NAME)?,
        selection: Choice::new(text(main)?, unit_text(m, unit, UnitType::DESCRIPTION)?, order)?,
        level,
        required,
        level_tip,
        pips: [
            pip(m, unit.fire_offensive(m)?, c"OFFENSEFIRE", "FIREDESCR")?,
            pip(m, unit.fire_defensive(m)?, c"DEFENSEFIRE", "FIREDESCR")?,
            pip(m, unit.shock_offensive(m)?, c"OFFENSESHOCK", "SHOCKDESCR")?,
            pip(m, unit.shock_defensive(m)?, c"DEFENSESHOCK", "SHOCKDESCR")?,
            pip(m, unit.morale_offensive(m)?, c"OFFENSEMORALE", "MORALEDESCR")?,
            pip(m, unit.morale_defensive(m)?, c"DEFENSEMORALE", "MORALEDESCR")?,
        ],
    })
}

fn preferred(m: &Memory, ctx: &Ctx, kind: usize) -> GResult<UnitPicker> {
    let mut picker = UnitPicker {
        description: localized(m, ["SELECT_INFANTRY_TYPE", "SELECT_CAVALRY_TYPE", "SELECT_ARTILLERY_TYPE"][kind])?,
        tooltip: Tip::new(GameText::empty(), localized(m, "MIL_VIEW_TYPE_DESCR")?),
        ..UnitPicker::default()
    };
    let at = PREFERRED.call(m, [ctx.country.addr(), kind])?;
    if let Some(unit) = UnitType::from_addr(at) {
        picker.active = m.call(m.vslot(at, UnitType::VALID)?, &[at])? as u8 != 0;
        picker.caption = unit_text(m, unit, UnitType::DISPLAY_NAME)?;
    } else {
        picker.caption = text(b" ".to_vec())?;
    }
    picker.tooltip.main = if picker.caption.as_bytes().trim_ascii().is_empty() {
        GameText::empty()
    } else {
        format_text(m, c"MIL_VIEW_TYPE", [(c"TYPE", Text(picker.caption.as_bytes()))])?
    };
    Ok(picker)
}

fn matching(m: &Memory, unit: UnitType, group: i32) -> GResult<Option<usize>> {
    let kind = unit.kind(m)? as usize;
    let required = unit.group(m)?;
    if kind >= 3 || (required != UnitType::ALL_GROUPS && required != group) {
        return Ok(None);
    }
    Ok(Some(kind))
}

fn append_unlock(m: &Memory, main: &mut GameText, name: &GameText, category: &[u8], level: i32) -> GResult<()> {
    let line = format_text(m, c"UNIT_UNLOCKED_AT_TECH", [(c"UNIT", Text(name.as_bytes())), (c"TECH", Text(category)), (c"LEVEL", Integer(level))])?;
    let mut bytes = std::mem::take(main).into_bytes();
    if !bytes.is_empty() {
        bytes.push(b'\n');
    }
    bytes.extend_from_slice(line.as_bytes());
    *main = text(bytes)?;
    Ok(())
}

pub(super) fn choices(m: &Memory, ctx: &Ctx, technology: usize) -> GResult<[UnitPicker; 3]> {
    let command = token(m, 0x2958)?;
    let field = token(m, 0x28a6)?;
    let mut pickers = [preferred(m, ctx, 0)?, preferred(m, ctx, 1)?, preferred(m, ctx, 2)?];
    let mut rows: [Vec<UnitRow>; 3] = Default::default();
    let group = ctx.country.unit_group(m)?;
    // The country keeps the most recently unlocked models first, walking
    // backwards from the tail. Later levels use each definition's forward list.
    let mut node = m.ptr(technology + KNOWN)?;
    let mut seen = std::collections::BTreeSet::new();
    let mut index = 0;
    while node != 0 {
        if index >= containers::MOST || !seen.insert(node) {
            return Err("invalid unlocked unit list".to_owned().into());
        }
        let at = m.ptr(node)?;
        node = m.ptr(node + list::PREVIOUS)?;
        index += 1;
        let Some(unit) = UnitType::from_addr(at) else { continue };
        let Some(kind) = matching(m, unit, group)? else { continue };
        if !holds(m, ctx.player, unit.addr() + UnitType::CONDITIONS)? {
            continue;
        }
        let key = unit.name().key(m)?;
        let order = write(&command, Block::new().tag("country", ctx.player.letters()).quoted(&field, &key));
        rows[kind].push(row(m, unit, index as u64, Some(order))?);
    }
    // Read the already installed category database. The picker uses only
    // mil_tech levels above the current one. The buttons search every category
    // starting at the current level (0xfb8fee through 0xfb902e).
    let mut found = [false; 3];
    for category in technology::categories(m, ctx.country)? {
        let military = category.key(m)? == "mil_tech";
        let name = category.display_name(m)?;
        for level in category.level.max(0)..=category.last {
            if !military && found.iter().all(|&done| done) {
                break;
            }
            let mut next = found;
            for unit in category.unit_types(m, level)? {
                let Some(kind) = matching(m, unit, group)? else { continue };
                if !found[kind] && (unit.condition_count(m)? <= 0 || crate::conditions::holds(m, unit.addr() + UnitType::TRIGGER, ctx.player, 0)?) {
                    let title = unit_text(m, unit, UnitType::DISPLAY_NAME)?;
                    append_unlock(m, &mut pickers[kind].tooltip.main, &title, &name, level)?;
                    next[kind] = true;
                }
                if military && level > category.level && holds(m, ctx.player, unit.addr() + UnitType::CONDITIONS)? {
                    index += 1;
                    if index > containers::MOST {
                        return Err("too many unit choices".to_owned().into());
                    }
                    rows[kind].push(row(m, unit, index as u64, None)?);
                }
            }
            found = next;
        }
    }
    for (kind, (picker, list)) in pickers.iter_mut().zip(rows).enumerate() {
        if picker.tooltip.main.is_empty() {
            picker.tooltip.main = match kind {
                1 => localized(m, "NO_HORSE")?,
                2 => localized(m, "NO_CANNON")?,
                _ => GameText::empty(),
            };
        }
        picker.rows = list.into_boxed_slice();
    }
    Ok(pickers)
}

#[test]
fn technology_labels_preserve_game_color_bytes() {
    assert_eq!(level_label(7, false).unwrap().as_bytes(), b"\xa7R7\xa7!");
    assert_eq!(level_label(11, true).unwrap().as_bytes(), b"\xa7G11\xa7!");
}

#[test]
fn unit_picker_keeps_future_rows_and_counts_hidden_text() {
    let sample = |id, level, unlocked: bool| UnitRow {
        id,
        name: number(7).unwrap(),
        selection: Choice::new(number(21).unwrap(), number(22).unwrap(), unlocked.then(|| "pick".to_owned())).unwrap(),
        level,
        required: level_label(level, unlocked).unwrap(),
        level_tip: Tip::from(number(3).unwrap()),
        pips: std::array::from_fn(|_| UnitPip { frame: 2, tooltip: Tip::new(number(4).unwrap(), number(5).unwrap()) }),
    };
    let picker = UnitPicker {
        caption: number(1).unwrap(),
        active: true,
        tooltip: Tip::new(number(2).unwrap(), number(3).unwrap()),
        description: number(4).unwrap(),
        rows: Box::new([sample(1, 3, true), sample(2, 3, true), sample(3, 1, true), sample(4, 7, false)]),
    };
    assert_eq!(picker.visible_rows(false).map(|r| r.id).collect::<Vec<_>>(), [1, 2, 4]);
    assert_eq!(picker.visible_rows(true).count(), 4);
    assert_eq!(picker.bytes(), 4 + 4 * (size_of::<UnitRow>() + 1 + 4 + 5 + 1 + 12) + 3 * 4);
}
