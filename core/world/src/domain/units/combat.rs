//! Formation indices are positions. An empty position still occupies one column.
use super::super::CheckedCall;
use super::*;
use crate::{
    domain::dialogs::hover::topbar::with_tooltip_aggregate,
    economy::{localized, Value},
};
pub use eu4_harmony_core_domain::units::combat::{BattleModifier, BattleView, Formation, ShipDeployment, Side, ViewBinding};
use eu4_harmony_core_native::{
    containers,
    objects::{Battle, BattleSide, Leader, RouteOptions},
};
use std::{
    collections::HashMap,
    ffi::{CStr, CString},
};

#[cfg(test)]
#[test]
fn view_binding_follows_the_displayed_battle() {
    assert_eq!(ViewBinding::from_binding(0), None);
    assert_ne!(ViewBinding::from_binding(9), ViewBinding::from_binding(7));
    assert_eq!(ViewBinding::from_binding(9), std::thread::spawn(|| ViewBinding::from_binding(9)).join().unwrap());
}

const COMBAT_MODIFIERS: &[(&[u8], &CStr)] = &[
    (b"dice", c"COMBAT_DICE"),
    (b"shock", c"COMBAT_SHOCK"),
    (b"fire", c"COMBAT_FIRE"),
    (b"terrain", c"COMBAT_TERRAIN"),
    (b"crossing", c"COMBAT_CROSSING"),
    (b"navy_dice_bonus", c"COMBAT_NAVY_DICE_BONUS"),
    (b"dice_bonus", c"COMBAT_DICE_BONUS"),
    (b"own_territory_bonus", c"COMBAT_OWN_TERRITORY_BONUS"),
];

static NAME: CheckedCall<2> = CheckedCall::direct(0x1047bd0, "e8 2b 2d 1f ff", "Localized battle name");
static LAND_WIDTH: CheckedCall<2> = CheckedCall::direct(0x104fb4e, "e8 bd af 1e ff", "Land combat width and modifiers");
static WIDTH: CheckedCall<2> = CheckedCall::direct(0x105260d, "e8 7e fe 1c ff", "Naval engagement width");
const MIN_DAYS: usize = 0x233e520;
static COUNTRY: CheckedCall<2> = CheckedCall::direct(0x1052070, "e8 1b dd 1c ff", "Country represented by a battle side");
static COMMANDER: CheckedCall<1> = CheckedCall::direct(0x1052078, "e8 03 de 1c ff", "Commander of a battle side");
static LIMIT: CheckedCall<2> = CheckedCall::direct(0x105237e, "e8 fd 11 d2 ff", "Battle side morale limit");
static CURRENT: CheckedCall<3> = CheckedCall::direct(0x105238b, "e8 20 13 d2 ff", "Battle side morale");
static DEPLOYMENT: CheckedCall<2> = CheckedCall::direct(0x1052480, "e8 4b f1 1c ff", "Ships engaged, in reserve and disengaged");
static DISCIPLINE: CheckedCall<3> = CheckedCall::direct(0x1053abc, "e8 bf 9d 1c ff", "Battle overview discipline");
static TACTICS: CheckedCall<5> = CheckedCall::direct(0x1053b7a, "e8 41 3c 37 ff", "Military tactics at the battle province");
static CAPTURE_CHANCE: CheckedCall<2> = CheckedCall::direct(0x104e25d, "e8 4e 49 1d ff", "Naval battle ship capture chance");
static NOMAD_BONUS: CheckedCall<2> = CheckedCall::direct(0x10497f2, "e8 79 be 1d ff", "Horde flat-terrain shock advantage");
static NOMAD_PENALTY: CheckedCall<2> = CheckedCall::direct(0x1049809, "e8 12 bf 1d ff", "Horde rough-terrain shock penalty");
static INSUFFICIENT_SUPPORT: CheckedCall<3> = CheckedCall::direct(0x104981f, "e8 cc bc 1d ff", "Cavalry ratio tactics penalty");
static TERRAIN_DESC: CheckedCall<7> = CheckedCall::direct(0x104e790, "e8 3b 91 b2 ff", "Terrain modifier summary in battle tooltip");

pub(super) fn points() -> Vec<Point> {
    vec![
        NAME.point(),
        WIDTH.point(),
        LAND_WIDTH.point(),
        CAPTURE_CHANCE.point(),
        NOMAD_BONUS.point(),
        NOMAD_PENALTY.point(),
        INSUFFICIENT_SUPPORT.point(),
        TERRAIN_DESC.point(),
        Point::keep(0x10482c9, "48 8d 4e 58", "Current ship target").uses(&[0x58]),
        Point::keep(0x221649, "41 80 b9 90 00 00 00 00", "Disengaged ship").uses(&[0x90]),
        Point::keep(0x1051ab1, "ff 50 70", "Battle retreat eligibility").uses(&[0x70]),
        Point::keep(0x104e45d, "8b 05 bd 00 2f 01", "Minimum combat days").uses(&[MIN_DAYS]),
        COUNTRY.point(),
        COMMANDER.point(),
        LIMIT.point(),
        CURRENT.point(),
        DEPLOYMENT.point(),
        DISCIPLINE.point(),
        TACTICS.point(),
        Point::keep(0x227723, "48 8b b7 78 01 00 00 48 63 87 84 01 00 00", "Front rank and length").uses(&[0x178, 0x184]),
        Point::keep(0x2277a9, "48 8b b7 90 01 00 00 48 63 87 9c 01 00 00", "Back rank and length").uses(&[0x190, 0x19c]),
        Point::keep(0x21b3dd, "8b 59 18", "Side roll").uses(&[0x18]),
        Point::keep(0x22a496, "8b 5f 40", "Battle phase").uses(&[0x40]),
        Point::keep(0x22a528, "8b 5f 3c", "Battle duration").uses(&[0x3c]),
        Point::keep(0x1053954, "48 8b 5e 50 48 85 db", "Battle side active modifiers list").uses(&[0x50]),
        Point::keep(0x21cba6, "48 8d 4f 20 48 8d 56 20", "Battle modifier label").uses(&[0x20]),
        Point::keep(0x10527ef, "48 8b 8e 78 01 00 00 48 2b 8e 70 01 00 00 48 c1 f9 03", "Captured ships count on battle side").uses(&[0x170, 0x178]),
        Point::keep(0x10473bd, "48 8b 46 30 48 8b 48 30 48 8b 41 28 48 8b 50 30 48 81 c2 18 01 00 00", "Battle province terrain graphics name")
            .uses(&[0x30, 0x28, 0x118]),
        Point::keep(0x104e6bc, "4c 8d 4b 18", "Terrain localized name in battle tooltip").uses(&[0x18]),
        Point::keep(0x104e841, "8b 93 d4 00 00 00", "Terrain combat dice penalty").uses(&[0xd4]),
        Point::keep(0x104a1e8, "48 8b 51 28 48 8b 42 30 44 38 a0 09 01 00 00 0f 85 71 01 00 00 44 38 a2 28 02 00 00", "Inland sea galley check")
            .uses(&[0x28, 0x30, 0x109, 0x228]),
        Point::keep(0x104e31e, "ff 52 50 84 c0 74 33 4c 39 63 58 74 2d 48 8b 0b 48 8b 41 58", "Battle commander tooltip").uses(&[0x50, 0x58]),
    ]
}

pub struct MapSide {
    pub owner: Tag,
    pub morale: i32,
    pub leader: Option<Leader>,
}
pub fn map_side(m: &Memory, side: BattleSide) -> GResult<MapSide> {
    let mut tag = 0u64;
    COUNTRY.target().call(m, [side.addr(), &raw mut tag as usize])?;
    let commander = COMMANDER.target().call(m, [side.addr()])?;
    let units = side.addr() + BattleSide::UNITS;
    let mut limit = 0i32;
    let mut now = 0i32;
    LIMIT.target().call(m, [units, &raw mut limit as usize])?;
    CURRENT.target().call(m, [units, &raw mut now as usize, 0])?;
    Ok(MapSide { owner: Tag(tag), morale: morale_percent(now, limit), leader: Leader::from_addr(commander) })
}

fn read_modifiers(m: &Memory, s: BattleSide) -> GResult<Box<[BattleModifier]>> {
    let mut list = Vec::new();
    let mut node = m.ptr(s.addr() + 0x50)?;
    for _ in 0..16 {
        if node == 0 {
            break;
        }
        let key_bytes = game_string::read(m, node)?;
        let label = game_string::read(m, node + 0x20)?;
        let value = m.i32(node + 0x40)?;
        let main = text([label.as_slice(), b" \xa7Y", value.to_string().as_bytes(), b"\xa7!"].concat())?;
        let delayed = match COMBAT_MODIFIERS.iter().find(|(k, _)| *k == key_bytes.as_slice()) {
            Some((_, loc_key)) => text(game_string::localized(m, loc_key.as_ptr() as usize)?)?,
            None => GameText::empty(),
        };
        list.push(BattleModifier { key: text(key_bytes)?, value, tip: Tip::new(main, delayed) });
        node = m.ptr(node + 0x50)?;
    }
    Ok(list.into_boxed_slice())
}

fn side(m: &Memory, ctx: &World, b: Battle, province: Province, s: BattleSide, naval: bool, remaining: &mut usize) -> GResult<Side> {
    use std::ptr::from_mut;
    let mut view = Side { roll: m.i32(s.addr() + 0x18)?, modifiers: read_modifiers(m, s)?, ..Default::default() };
    let mut tag = 0u64;
    COUNTRY.target().call(m, [s.addr(), from_mut(&mut tag) as usize])?;
    let tag = Tag(tag);
    let general = COMMANDER.target().call(m, [s.addr()])?;
    let mut limit = 0i32;
    let mut current = 0i32;
    let units = s.addr() + BattleSide::UNITS;
    LIMIT.target().call(m, [units, from_mut(&mut limit) as usize])?;
    CURRENT.target().call(m, [units, from_mut(&mut current) as usize, 0])?;
    view.morale_percent = morale_percent(current, limit);
    if tag.normal() {
        let c = crate::country(m, ctx, tag)?;
        view.country = Some(tag);
        if !naval {
            let (_, mut help) = game_string::written(m, |t| DISCIPLINE.target().call(m, [s.addr(), from_mut(&mut view.discipline) as usize, t]))?;
            help.push(b'\n');
            help.extend(game_string::localized(m, c"DISC_ADD_DESC".as_ptr() as usize)?);
            view.discipline_help = text(help)?;
            TACTICS.target().call(m, [c.addr(), from_mut(&mut view.tactics) as usize, province.addr(), 0, 0])?;
        }
    }
    let mut indices = HashMap::new();
    let mut troops = vec![];
    let mut has_nomad_bonus = false;
    let mut has_nomad_penalty = false;
    let mut min_support_penalty = 0i32;
    for unit in s.units().read(m, MAX_ROWS)? {
        if unit.leader(m)?.is_some_and(|l| l.addr() == general) {
            view.leader = commander(m, unit)?
        }
        let mut maximum = 0i32;
        MAXIMUM.target().call(m, [unit.addr(), from_mut(&mut maximum) as usize, 0, 0])?;
        view.max_morale = view.max_morale.max(maximum);
        for r in unit.regiments().slots(m, *remaining)?.into_iter().flatten() {
            if !naval {
                if !has_nomad_bonus && NOMAD_BONUS.target().call(m, [b.addr(), r.addr()])? as u8 != 0 {
                    has_nomad_bonus = true;
                }
                if !has_nomad_penalty && NOMAD_PENALTY.target().call(m, [b.addr(), r.addr()])? as u8 != 0 {
                    has_nomad_penalty = true;
                }
                let mut pen = 0i32;
                let ptr = INSUFFICIENT_SUPPORT.target().call(m, [b.addr(), from_mut(&mut pen) as usize, r.addr()])?;
                let val = if ptr == 0 { pen } else { m.i32(ptr)? };
                min_support_penalty = min_support_penalty.min(val);
            }
            indices.insert(r.addr(), troops.len());
            let mut troop = Subunit::read(m, None, r)?;
            if naval && !troop.disengaged {
                let target = r.addr() + 0x58;
                let raw = m.u64(target)?;
                if raw != 0 && eu4_harmony_core_native::objects::army_rva::FIND_ID.call(m, [target])? != 0 {
                    troop.target = Some(raw);
                }
            }
            troops.push(troop);
            *remaining -= 1;
        }
    }
    if view.leader.is_none() && general != 0 {
        if let Some(l) = Leader::from_addr(general) {
            if m.call(m.vslot(general, 0x50)?, &[general])? as u8 != 0 {
                view.leader = Commander::read(m, l).ok();
            }
        }
    }
    if general != 0 && m.call(m.vslot(general, 0x50)?, &[general])? as u8 != 0 && m.ptr(general + 0x58)? != 0 {
        let (main, delayed) = with_tooltip_aggregate(m, |out| m.call(m.vslot(general, 0x58)?, &[general, out]).map(|_| ()))?;
        view.leader_tip = Tip::new(text(main)?, text(delayed)?);
        trim_tip(m, &mut view.leader_tip)?;
    }
    if naval {
        view.engagement_width = WIDTH.target().call(m, [s.addr(), 0])? as i32;
        // The native accumulator indexes the complete unit type range.
        let mut kinds = [ShipDeployment::default(); 7];
        DEPLOYMENT.target().call(m, [s.addr(), kinds.as_mut_ptr() as usize])?;
        view.ships.copy_from_slice(&kinds[3..]);
        view.captured_ships = containers::span(m.ptr(s.addr() + 0x170)?, m.ptr(s.addr() + 0x178)?, 8, MAX_ROWS)?;
        let chance = CAPTURE_CHANCE.target().call(m, [s.addr(), general])? as i32;
        let cap_main = localized(m, c"CAPTURED_SHIPS", [(c"VAL", Value::Integer(view.captured_ships as i32))])?;
        let cap_delayed = localized(m, c"CAPTURED_SHIPS_DESC", [(c"CHANCE", Value::Fixed(chance))])?;
        view.captured_ships_tip = Tip::new(cap_main, cap_delayed);
    } else {
        view.insufficient_support = min_support_penalty < 0;
        view.nomad_shock = if has_nomad_bonus {
            Some(true)
        } else if has_nomad_penalty {
            Some(false)
        } else {
            None
        };
    }
    let rank = |offset: usize| -> GResult<Box<[Option<usize>]>> {
        let count = m.i32(s.addr() + offset + 12)? as usize;
        if count > MAX_ROWS {
            return Err("invalid battle formation".to_string().into());
        }
        let data = m.ptr(s.addr() + offset)?;
        let mut cells = Vec::with_capacity(count);
        for i in 0..count {
            cells.push(indices.get(&m.ptr(data + i * 8)?).copied());
        }
        Ok(cells.into_boxed_slice())
    };
    view.formation = Formation { front: if naval { Box::default() } else { rank(0x178)? }, back: rank(0x190)? };
    view.troops = troops.into_boxed_slice();
    Ok(view)
}

pub(super) fn read(m: &Memory, ctx: &World, u: Unit, b: Battle, remaining: &mut usize) -> GResult<BattleView> {
    let id = movement::identity(m, u)?.ok_or_else(|| "unknown battle participant".to_string())?;
    let naval = id.kind == MapUnitKind::Navy;
    let province = Province::from_addr(m.ptr(b.addr() + 0x30)?).ok_or_else(|| "battle without province".to_string())?;
    let mut participants = |index| side(m, ctx, b, province, b.sides().get(m, index)?.ok_or_else(|| "missing battle side".to_string())?, naval, remaining);
    let phase = m.i32(b.addr() + 0x40)?;
    let key = if phase == 1 { c"SHOCK_PHASE" } else { c"FIRE_PHASE" };
    let minimum = m.i32(m.at(MIN_DAYS))?;
    let mut help = game_string::localized(m, c"MAY_NOT_RETREAT_DELAYED".as_ptr() as usize)?;
    if let Some(at) = help.windows(6).position(|s| s == b"$DAYS$") {
        help.splice(at..at + 6, minimum.to_string().bytes());
    }
    let width_help = if naval {
        GameText::empty()
    } else {
        let (width, details) = game_string::written(m, |t| LAND_WIDTH.target().call(m, [b.addr(), t]))?;
        let mut label = game_string::localized(m, c"CURRENT_COMBAT_WIDTH".as_ptr() as usize)?;
        if let Some(at) = label.windows(7).position(|s| s == b"$WIDTH$") {
            label.splice(at..at + 7, (width as i32).to_string().bytes());
        }
        label.push(b'\n');
        label.extend(details);
        text(label)?
    };
    let geom = m.ptr(province.addr() + 0x28)?;
    let terrain = if geom == 0 { 0 } else { m.ptr(geom + 0x30)? };
    let mut terrain_sprite = GameText::empty();
    let mut terrain_tip = Tip::default();
    let mut inland_sea = false;
    if naval {
        if geom != 0 && terrain != 0 {
            inland_sea = m.u8(terrain + 0x109)? == 0 && (m.u8(geom + 0x228)? as i8) >= 0;
        }
    } else if terrain != 0 {
        let gfx = game_string::read(m, terrain + 0x118)?;
        if !gfx.is_empty() {
            terrain_sprite = text([b"GFX_combat_terrain_".as_slice(), &gfx].concat())?;
        }
        let terrain_name = game_string::read(m, terrain + 0x18)?;
        let mut main = game_string::localized_with(m, c"TERRAIN".as_ptr() as usize, &[(c"TERRAIN", &terrain_name)])?;
        let (_, desc) = game_string::written(m, |out| TERRAIN_DESC.target().call(m, [terrain, out, 0, 0, 0, RouteOptions::NO_TAG as usize, 0]))?;
        if !desc.is_empty() {
            if !main.ends_with(b"\n") {
                main.push(b'\n');
            }
            main.extend_from_slice(&desc);
        }
        let penalty = m.i32(terrain + 0xd4)?;
        if penalty != 0 {
            if !main.ends_with(b"\n") {
                main.push(b'\n');
            }
            let val = format!("{:+}", -penalty);
            main.extend_from_slice(&game_string::localized_with(m, c"TERRAIN_COMBAT_PENALTY".as_ptr() as usize, &[(c"VAL", val.as_bytes())])?);
        }
        let delayed = match CString::new([gfx.as_slice(), b"_desc"].concat()).ok() {
            Some(k) => text(game_string::localized(m, k.as_ptr() as usize)?)?,
            None => GameText::empty(),
        };
        terrain_tip = Tip::new(text(main)?, delayed);
        trim_tip(m, &mut terrain_tip)?;
    }
    let mut attacker = participants(0)?;
    let mut defender = participants(1)?;
    describe(&mut attacker, &defender)?;
    describe(&mut defender, &attacker)?;
    Ok(BattleView {
        width_help,
        may_retreat: may_retreat(m, b)?,
        retreat_help: text(help)?,
        morale_label: text(game_string::localized(m, c"MORALE".as_ptr() as usize)?)?,
        no_commander: text(game_string::localized(m, c"NO_COMMANDER".as_ptr() as usize)?)?,
        terrain_sprite,
        terrain_tip,
        inland_sea,
        phase_name: if naval { GameText::empty() } else { text(game_string::localized(m, key.as_ptr() as usize)?)? },
        number: m.u32(b.addr() + 0x14)?,
        naval,
        location: text(game_string::written(m, |t| NAME.target().call(m, [b.addr(), t]))?.1)?,
        phase,
        duration: m.i32(b.addr() + 0x3c)?,
        attacker,
        defender,
    })
}

pub(super) fn may_retreat(m: &Memory, b: Battle) -> GResult<bool> {
    let eligible = m.call(m.vslot(b.addr(), 0x70)?, &[b.addr()])? as u8 != 0;
    Ok(retreat_allowed(m.i32(b.addr() + 0x3c)?, m.i32(m.at(MIN_DAYS))?, eligible))
}

fn retreat_allowed(days: i32, minimum: i32, eligible: bool) -> bool {
    days >= minimum && eligible
}
#[test]
fn retreat_requires_both_the_minimum_days_and_battle_permission() {
    assert!(!retreat_allowed(11, 12, true));
    assert!(retreat_allowed(12, 12, true));
    assert!(!retreat_allowed(15, 12, false));
}

fn describe(side: &mut Side, enemy: &Side) -> GResult<()> {
    let opponents: HashMap<_, _> = enemy.troops.iter().map(|r| (r.id, &r.name)).collect();
    for r in &mut side.troops {
        let mut description = r.name.as_bytes().to_vec();
        description.extend(b"\n");
        description.extend(r.model.as_bytes());
        description.push(b' ');
        if r.kind >= 3 {
            description.extend(format!("{}%", r.strength / 10).bytes());
        } else {
            description.extend(r.strength.to_string().bytes());
        }
        description.push(b'\n');
        description.extend(format!("{:.2} / {:.2}", r.morale as f64 / 1000.0, side.max_morale as f64 / 1000.0).bytes());
        if let Some(target) = r.target.and_then(|id| opponents.get(&id)) {
            description.extend(b"\n-> ");
            description.extend(target.as_bytes());
        }
        r.help = text(description)?;
    }
    Ok(())
}
