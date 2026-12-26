//! World-side values used by the unit, siege and uprising entry updates.
use super::*;
use eu4_harmony_core_native::objects::{Leader, RouteOptions, Unit};

static PHASE: CheckedCall<2> = CheckedCall::direct(0x12a0d4a, "e8 61 00 fa fe", "Outliner siege phase");
static CHANCE: CheckedCall<3> = CheckedCall::direct(0x143fb67, "e8 44 27 e0 fe", "Chance of taking the fort");
static SHIPS: CheckedCall<1> = CheckedCall::direct(0x12a4dc7, "e8 f4 d4 ac ff", "Battle fleet count");
static MEN: CheckedCall<3> = CheckedCall::direct(0x12b33fd, "e8 0e 58 83 ff", "Outliner army strength");
static REPAIR: CheckedCall<1> = CheckedCall::direct(0x12b5e29, "e8 72 38 65 ff", "Outliner fleet repairs");
static FLAGSHIP: CheckedCall<1> = CheckedCall::direct(0x12b5a26, "e8 55 da 65 ff", "Outliner flagship");
static UNREST: CheckedCall<2> = CheckedCall::direct(0x128d3fa, "e8 31 9e 81 ff", "Unrest contributing to an outliner faction");
static REBELS: CheckedCall<7> = CheckedCall::direct(0x12b9a60, "e8 bb b6 7c ff", "Outliner uprising army");
static SIZE: CheckedCall<3> = CheckedCall::direct(0x12b9aa0, "e8 cb f6 82 ff", "Outliner uprising size");

pub(super) fn points() -> Vec<Point> {
    vec![
        SHIPS.point(),
        PHASE.point(),
        CHANCE.point(),
        MEN.point(),
        REPAIR.point(),
        FLAGSHIP.point(),
        UNREST.point(),
        REBELS.point(),
        SIZE.point(),
        Point::keep(0x12a0dd7, "44 39 6b 60 0f 9f c2 0f b6 43 75", "Breach count and sufficient besiegers").uses(&[0x60, 0x75]),
        Point::keep(0x12b332c, "48 8b 01 ff 90 60 01 00 00", "Reinforcements being built").uses(&[0x160]),
        Point::keep(0x12b59e1, "48 8b 11 4c 8b 82 f8 00 00 00", "Fleet attrition threshold").uses(&[0xf8]),
        Point::keep(0x12b5e20, "ff 50 48", "Unit task icon").uses(&[0x48]),
        Point::keep(0x12b32d8, "ff 50 50", "Real leader on outliner unit").uses(&[Leader::REAL]),
        Point::keep(0x12b376a, "48 8b 01 45 8d 46 15 48 8d 55 e7 ff 50 48", "Short unit name and outliner length").uses(&[0x48, 0x15]),
        Point::keep(0x12b3661, "48 8d 81 00 01 00 00", "Movement count relative to ID holder").uses(&[0x100]),
        Point::keep(0x12b3642, "48 8d 81 f1 01 00 00", "Army action flag relative to ID holder").uses(&[0x1f1]),
    ]
}

pub(super) fn siege(m: &Memory, p: Province, hostile: bool) -> GResult<GameText> {
    let s = p.active_siege(m)?;
    if s == 0 {
        return Ok(GameText::empty());
    }
    let phase = PHASE.target().call(m, [s, 0])?;
    let mut chance = 0i32;
    CHANCE.target().call(m, [s, &raw mut chance as usize, phase])?;
    siege_text(chance, hostile, m.u8(s + 0x75)? != 0, m.i32(s + 0x60)? > 0)
}

fn siege_text(chance: i32, hostile: bool, sufficient: bool, breach: bool) -> GResult<GameText> {
    let mut info = vec![
        0xa7,
        if hostile {
            b'R'
        } else if sufficient {
            b'G'
        } else {
            b'Y'
        },
    ];
    info.extend((chance / 1000).to_string().bytes());
    info.extend_from_slice(if hostile { b"%\xa7W" } else { b"%\xa7!" });
    if !sufficient {
        info.extend_from_slice(b"\xa3toofew ");
    }
    if breach {
        info.extend_from_slice(b"\xa3breach ");
    }
    text(info)
}

fn battle_text(first: &[u8], second: &[u8], on_first: bool) -> GResult<GameText> {
    let (left, right) = if on_first { (b'G', b'R') } else { (b'R', b'G') };
    text([&[b' ', 0xa7, left][..], first, b"\xa7W - ", &[0xa7, right], second, b"\xa7W"].concat())
}

fn men(m: &Memory, strength: i32) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| MEN.target().call(m, [out, &raw const strength as usize, 1000]))?.1)
}

fn unit_strength(m: &Memory, unit: Unit) -> GResult<i32> {
    let mut strength = 0i32;
    for regiment in unit.regiments().read(m, MAX_ITEMS)? {
        strength = strength.saturating_add(regiment.strength(m)?);
    }
    Ok(strength)
}

impl Capture {
    pub(super) fn combat(&mut self, m: &Memory, battle: eu4_harmony_core_native::objects::Battle, actor: Tag, army: bool) -> GResult<()> {
        use eu4_harmony_core_native::objects::BattleSide;
        let Some(p) = battle.province(m)? else { return Ok(()) };
        let Some(id) = province_id(m, p)? else { return Ok(()) };
        let category = if army { Combats } else { NavalCombat };
        let target = Target::Province(id);
        if self.keys.contains(&OutlinerRowKey { category, target }) {
            return Ok(());
        }
        let Some(first) = battle.sides().get(m, 0)? else { return Ok(()) };
        let Some(second) = battle.sides().get(m, 1)? else { return Ok(()) };
        let mut on_first = false;
        for country in first.countries().read(m, MAX_ITEMS)? {
            if country.tag(m)?.index() == actor.index() {
                on_first = true;
                break;
            }
        }
        let total = |side: BattleSide| -> GResult<i32> {
            let mut sum = 0i32;
            for unit in side.units().read(m, MAX_ITEMS)? {
                sum = sum.saturating_add(unit_strength(m, unit)?);
            }
            Ok(sum)
        };
        let info = if army {
            battle_text(&men(m, total(first)?)?, &men(m, total(second)?)?, on_first)?
        } else {
            let ships = SHIPS.target().call(m, [first.addr() + BattleSide::UNITS])? as i32;
            battle_text(ships.to_string().as_bytes(), (total(second)? / 1000).to_string().as_bytes(), on_first)?
        };
        self.push(category, target, name(m, p)?, info, None, Open::Province(id))
    }

    pub(super) fn unit(&mut self, m: &Memory, unit: Unit, id: MapUnitId) -> GResult<()> {
        let army = id.kind == MapUnitKind::Army;
        let category = if army { Armies } else { Navies };
        let at = unit.addr();
        let strength;
        let mut limit = 0i32;
        let mut info = Vec::new();
        if !army {
            m.call(m.vslot(at, 0xf8)?, &[at, &raw mut limit as usize])?;
        }
        let attrition = unit.attrition(m)? > limit.saturating_mul(100);
        if attrition {
            info.extend_from_slice(b"\xa7R");
        }
        if army {
            strength = unit_strength(m, unit)?;
            info.extend(men(m, strength)?);
            info.push(b' ');
            if attrition {
                info.extend_from_slice(b"\xa7!");
            }
        } else {
            strength = unit.regiments().len(m, MAX_ITEMS)? as i32;
            info.extend(strength.to_string().bytes());
            info.extend_from_slice(b"\xa7! ");
            if FLAGSHIP.target().call(m, [at])? as u8 != 0 {
                info.extend_from_slice(b"\xa3flagship_16 ");
            }
        }
        if attrition {
            info.extend_from_slice(b"\xa3attrition ");
        }
        if !army && unit.mothballed(m)? {
            info.extend_from_slice(b"\xa3unitpanel_mothball ");
        }
        if let Some(leader) = unit.leader(m)? {
            if m.call(m.vslot(leader.addr(), Leader::REAL)?, &[leader.addr()])? as u8 != 0 {
                let marker: &[u8] = match (army, leader.kind(m)?) {
                    (true, 0) => b"\xa3general_16 ",
                    (true, 2) => b"\xa3conquistador_16 ",
                    (false, 1) => b"\xa3admiral_16 ",
                    (false, 3) => b"\xa3explorer_16 ",
                    _ => b"",
                };
                info.extend_from_slice(marker);
            }
        }
        if m.call(m.vslot(at, 0x160)?, &[at])? as i32 > 0 {
            info.extend_from_slice(b"\xa3building_to_unit ");
        }
        let task = unit.task(m)?;
        let action = if task == 0 { 0 } else { m.call(m.vslot(task, 0x48)?, &[task, at])? as u8 };
        let frame = if army && unit.siege(m)?.is_some() {
            15
        } else if army && m.u8(unit.id_holder_addr() + 0x1f1)? != 0 {
            5
        } else if !army && REPAIR.target().call(m, [at])? as u8 != 0 {
            14
        } else if (army || action == 0) && m.i32(unit.id_holder_addr() + 0x100)? != 0 {
            1
        } else {
            action
        };
        let target = Target::Unit(id);
        let label = text(game_string::written(m, |out| m.call(m.vslot(at, 0x48)?, &[at, out, 0x15]))?.1)?;
        if !info.contains(&0xa3) {
            info.truncate(info.len().saturating_sub(if army { 1 } else { 3 }));
        }
        self.push(category, target, label, text(info)?, None, Open::Unit(id))?;
        let key = OutlinerRowKey { category, target };
        self.sort_values.insert(key, strength);
        if let Some(row) = self.rows[index(category)].last_mut().filter(|r| r.key == key) {
            row.frame = frame;
        }
        Ok(())
    }

    pub(super) fn factions(&mut self, m: &Memory, ctx: &World, c: Country, category: OutlinerCategory) -> GResult<()> {
        for f in c.rebel_factions().read(m, MAX_ITEMS)? {
            let value = f.progress(m)?;
            if value <= 0 {
                let mut unrest = 0i32;
                UNREST.target().call(m, [f.addr(), &raw mut unrest as usize])?;
                if unrest <= 0 {
                    continue;
                }
            }
            let mut list = movement::ArmyArray::new(m);
            let mut factor = 0i32;
            let owner = f.owner(m)?;
            if !owner.normal() {
                continue;
            }
            let country = crate::country(m, ctx, owner)?;
            let total = REBELS.target().call(
                m,
                [owner.index() as usize, country.addr(), f.addr(), &raw mut list as usize, 0, RouteOptions::NO_TAG as usize, &raw mut factor as usize],
            )? as i32;
            let men = total.wrapping_mul(1000);
            let size = game_string::written(m, |out| SIZE.target().call(m, [out, &raw const men as usize, &raw const men as usize]))?.1;
            let name = text(f.display().read(m)?)?;
            let label = text(game_string::localized_with(m, c"REBELENTRY_OUTLINER".as_ptr() as usize, &[(c"NAME", name.as_bytes()), (c"SIZE", &size)])?)?;
            let target = Target::Faction { country: c.tag(m)?, id: f.id(m)? };
            self.push(category, target, label, percent(value)?, Some((value / 100).clamp(0, 1000) as u16), Open::Page(1))?;
            self.decorate(OutlinerRowKey { category, target }, name, 0);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combat_keeps_side_order_and_colors_the_viewer_green() {
        assert_eq!(battle_text(b"10,000", b"7,500", true).unwrap().as_bytes(), b" \xa7G10,000\xa7W - \xa7R7,500\xa7W");
        assert_eq!(battle_text(b"8", b"12", false).unwrap().as_bytes(), b" \xa7R8\xa7W - \xa7G12\xa7W");
    }

    #[test]
    fn status_uses_the_side_and_sufficient_troops_not_the_sign() {
        assert_eq!(siege_text(14284, false, true, true).unwrap().as_bytes(), b"\xa7G14%\xa7!\xa3breach ");
        assert_eq!(siege_text(35710, false, true, false).unwrap().as_bytes(), b"\xa7G35%\xa7!");
        assert_eq!(siege_text(-14284, true, true, true).unwrap().as_bytes(), b"\xa7R-14%\xa7W\xa3breach ");
        assert_eq!(siege_text(0, false, false, false).unwrap().as_bytes(), b"\xa7Y0%\xa7!\xa3toofew ");
    }
}
