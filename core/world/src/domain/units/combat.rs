//! Formation indices are positions. An empty position still occupies one column.
use super::super::CheckedCall;
use super::*;
use eu4_harmony_core_native::objects::{Battle, BattleSide};
use std::{
    collections::HashMap,
    hash::{BuildHasher, RandomState},
    sync::LazyLock,
};

/// A window can name its current binding without following it. This equality
/// test only matches battles already reached through the viewer.
/// It never identifies a command target or grants access to a battle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ViewBinding(u64);
impl ViewBinding {
    pub fn from_binding(value: usize) -> Option<Self> {
        static KEY: LazyLock<RandomState> = LazyLock::new(RandomState::new);
        (value != 0).then(|| Self(KEY.hash_one(value)))
    }
}

#[cfg(test)]
#[test]
fn view_binding_follows_the_displayed_battle() {
    assert_eq!(ViewBinding::from_binding(0), None);
    assert_ne!(ViewBinding::from_binding(9), ViewBinding::from_binding(7));
    assert_eq!(ViewBinding::from_binding(9), std::thread::spawn(|| ViewBinding::from_binding(9)).join().unwrap());
}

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

pub(super) fn points() -> Vec<Point> {
    vec![
        NAME.point(),
        WIDTH.point(),
        LAND_WIDTH.point(),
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
    ]
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Formation {
    pub front: Box<[Option<usize>]>,
    pub back: Box<[Option<usize>]>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct ShipDeployment {
    pub engaged: i32,
    pub reserve: i32,
    pub disengaged: i32,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Side {
    pub engagement_width: i32,
    pub ships: [ShipDeployment; 4],
    pub country: Option<Tag>,
    pub morale_percent: i32,
    pub max_morale: i32,
    pub discipline: i32,
    pub tactics: i32,
    pub discipline_help: GameText,
    pub leader: Option<Commander>,
    pub roll: i32,
    pub formation: Formation,
    pub troops: Box<[Subunit]>,
}
impl Side {
    fn bytes(&self) -> usize {
        size_of_val(&*self.formation.front)
            + size_of_val(&*self.formation.back)
            + size_of_val(&*self.troops)
            + self.troops.iter().map(Subunit::bytes).sum::<usize>()
            + self.leader.as_ref().map_or(0, |l| l.name.byte_len())
            + self.discipline_help.byte_len()
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BattleView {
    pub number: u32,
    pub naval: bool,
    pub location: GameText,
    pub phase: i32,
    pub phase_name: GameText,
    pub morale_label: GameText,
    pub may_retreat: bool,
    pub retreat_help: GameText,
    pub width_help: GameText,
    pub duration: i32,
    pub attacker: Side,
    pub defender: Side,
}
impl BattleView {
    pub(super) fn bytes(&self) -> usize {
        self.width_help.byte_len()
            + self.retreat_help.byte_len()
            + self.location.byte_len()
            + self.phase_name.byte_len()
            + self.morale_label.byte_len()
            + self.attacker.bytes()
            + self.defender.bytes()
    }
}
pub struct MapSide {
    pub owner: Tag,
    pub morale: i32,
    pub leader: Option<eu4_harmony_core_native::objects::Leader>,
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
    Ok(MapSide { owner: Tag(tag), morale: morale_percent(now, limit), leader: eu4_harmony_core_native::objects::Leader::from_addr(commander) })
}
fn side(m: &Memory, ctx: &World, province: Province, s: BattleSide, naval: bool, remaining: &mut usize) -> GResult<Side> {
    use std::ptr::from_mut;
    let mut view = Side { roll: m.i32(s.addr() + 0x18)?, ..Default::default() };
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
    for unit in s.units().read(m, MAX_ROWS)? {
        if unit.leader(m)?.is_some_and(|l| l.addr() == general) {
            view.leader = commander(m, unit)?
        }
        let mut maximum = 0i32;
        MAXIMUM.target().call(m, [unit.addr(), from_mut(&mut maximum) as usize, 0, 0])?;
        view.max_morale = view.max_morale.max(maximum);
        for r in unit.regiments().slots(m, *remaining)?.into_iter().flatten() {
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
    if naval {
        view.engagement_width = WIDTH.target().call(m, [s.addr(), 0])? as i32;
        // The native accumulator indexes the complete unit type range.
        let mut kinds = [ShipDeployment::default(); 7];
        DEPLOYMENT.target().call(m, [s.addr(), kinds.as_mut_ptr() as usize])?;
        view.ships.copy_from_slice(&kinds[3..]);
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
    let mut participants = |index| side(m, ctx, province, b.sides().get(m, index)?.ok_or_else(|| "missing battle side".to_string())?, naval, remaining);
    let key = if m.i32(b.addr() + 0x40)? == 1 { c"SHOCK_PHASE" } else { c"FIRE_PHASE" };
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
    let mut attacker = participants(0)?;
    let mut defender = participants(1)?;
    describe(&mut attacker, &defender)?;
    describe(&mut defender, &attacker)?;
    Ok(BattleView {
        width_help,
        may_retreat: may_retreat(m, b)?,
        retreat_help: text(help)?,
        morale_label: text(game_string::localized(m, c"MORALE".as_ptr() as usize)?)?,
        phase_name: if naval { GameText::empty() } else { text(game_string::localized(m, key.as_ptr() as usize)?)? },
        number: m.u32(b.addr() + 0x14)?,
        naval,
        location: text(game_string::written(m, |t| NAME.target().call(m, [b.addr(), t]))?.1)?,
        phase: m.i32(b.addr() + 0x40)?,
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
