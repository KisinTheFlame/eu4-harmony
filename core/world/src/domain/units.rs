//! Selected armies and fleets. All handles expire before publication.
mod combat;
mod orders;
mod tooltips;
pub use combat::{BattleView, Formation, ShipDeployment, Side, ViewBinding};
pub use orders::{build_command, Action, Choice, Command, Mission};

use super::{bar::text, MapUnitId, MapUnitKind, Tip};
use crate::{commands::movement, economy::GameText, GResult, Tag, World};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{Leader, Province, ProvinceGeometry, Regiment, Unit},
    points::Point,
};
use std::collections::{HashMap, HashSet};

pub const CAN_DISPLAY: eu4_harmony_core_native::points::GameFunction<1> = eu4_harmony_core_native::points::GameFunction::at(0x22a720);
pub const MAX_SELECTED: usize = 256;
const MAX_ROWS: usize = 8192;
const MAX_BYTES: usize = 4 << 20;
static LOOT: super::CheckedCall<3> = super::CheckedCall::direct(0x1467a0f, "e8 dc be d3 fe", "Army looting capacity");
static BLOCKADE: super::CheckedCall<3> = super::CheckedCall::direct(0x146892a, "e8 31 93 4a ff", "Fleet blockade capacity");
static MAXIMUM: super::CheckedCall<4> = super::CheckedCall::direct(0x1467fd1, "e8 3a 4d 8e ff", "Maximum unit morale");
static DRILL: super::CheckedCall<4> = super::CheckedCall::direct(0x1468118, "e8 23 3e 8e ff", "Strength weighted drill");
static MAY_TRAIN: super::CheckedCall<1> = super::CheckedCall::direct(0xae72da, "e8 71 58 ff ff", "Regiment drill eligibility");

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Query {
    pub combat: Option<ViewBinding>,
    pub leaders: bool,
    pub mission: Option<Mission>,
    pub areas: Box<[i32]>,
    /// The GUI supplies the entire selection in merge order.
    pub selected: Box<[MapUnitId]>,
    /// A local subset expires as soon as the source selection changes.
    pub basis: Box<[MapUnitId]>,
    /// The order of cards retained by the GUI. An empty slice follows the selection.
    pub cards: Box<[MapUnitId]>,
}
impl Query {
    pub fn variable_bytes(&self) -> usize {
        size_of_val(&*self.areas) + size_of_val(&*self.cards) + size_of_val(&*self.basis) + size_of_val(&*self.selected)
    }

    fn select_cards(&self, selected: &mut Vec<(MapUnitId, Unit)>) -> Box<[MapUnitId]> {
        let selection: Box<[_]> = selected.iter().map(|(id, _)| *id).collect();
        if self.basis == selection && !self.cards.is_empty() && self.cards.iter().all(|key| selection.contains(key)) {
            selected.retain(|(id, _)| self.cards.contains(id));
            selected.sort_by_key(|(id, _)| self.cards.iter().position(|key| key == id));
        }
        selection
    }

    fn gui_order(&self, mut owned: HashMap<MapUnitId, Unit>) -> Vec<(MapUnitId, Unit)> {
        self.selected.iter().filter_map(|&id| owned.remove(&id).map(|unit| (id, unit))).collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commander {
    pub id: u64,
    pub name: GameText,
    pub fire: i32,
    pub shock: i32,
    pub maneuver: i32,
    pub siege: i32,
}
impl Commander {
    fn read(m: &Memory, l: Leader) -> GResult<Self> {
        Ok(Self {
            id: m.u64(l.addr() + Leader::ID)?,
            name: text(l.name().read(m)?)?,
            fire: l.fire(m)?,
            shock: l.shock(m)?,
            maneuver: l.maneuver(m)?,
            siege: l.siege(m)?,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Subunit {
    pub id: u64,
    pub name: GameText,
    pub model: GameText,
    pub help: GameText,
    pub delayed: GameText,
    pub kind: usize,
    pub strength: i32,
    pub morale: i32,
    pub drill: Option<i32>,
    pub mercenary: bool,
    pub flagship: bool,
    pub disengaged: bool,
    pub target: Option<u64>,
}
impl Subunit {
    fn read(m: &Memory, country: Option<crate::Country>, r: Regiment) -> GResult<Self> {
        let model = r.r#type(m)?.ok_or_else(|| "missing unit type".to_string())?;
        let kind = model.kind(m)? as usize;
        if kind >= 7 {
            return Err("unrecognized unit type".to_string().into());
        }
        let key = std::ffi::CString::new(model.name().read(m)?).map_err(|e| e.to_string())?;
        let strength = r.strength(m)?;
        // Battle counters have their own descriptions.
        let tip = match country {
            Some(c) => tooltips::subunit(m, c, r, model, strength, kind)?,
            None => Tip::default(),
        };
        Ok(Self {
            id: m.u64(r.addr() + Regiment::ID)?,
            name: text(r.name().read(m)?)?,
            help: tip.main,
            delayed: tip.delayed,
            model: text(game_string::localized(m, key.as_ptr() as usize)?)?,
            kind,
            strength,
            morale: r.morale(m)?,
            drill: if kind < 3 && MAY_TRAIN.target().call(m, [r.addr()])? as u8 != 0 { Some(m.i32(r.addr() + 0x30)? / 1000) } else { None },
            target: None,
            flagship: if kind >= 3 {
                let design = m.ptr(r.addr() + 0x88)?;
                design != 0 && m.u8(design + 0x50)? == 0
            } else {
                false
            },
            disengaged: kind >= 3 && m.u8(r.addr() + 0x90)? != 0,
            mercenary: kind < 3 && m.i32(r.addr() + 0x60)? == 1,
        })
    }
    fn bytes(&self) -> usize {
        self.name.byte_len() + self.model.byte_len() + self.help.byte_len() + self.delayed.byte_len()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub id: MapUnitId,
    pub name: GameText,
    pub location: GameText,
    pub destination: GameText,
    pub disband_prompt: GameText,
    pub company_manpower: Option<i32>,
    pub leader_tip: Tip,
    pub locked: bool,
    pub attrition: i32,
    pub loot: Option<i32>,
    pub blockade: Option<i32>,
    pub mission: Option<Mission>,
    pub transport_room: Option<u32>,
    pub exiled: bool,
    pub retreating: bool,
    pub morale: i32,
    pub drill: Option<i32>,
    pub leader: Option<Commander>,
    pub rows: Box<[Subunit]>,
    pub choices: Box<[Choice]>,
}
impl Card {
    fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.location.byte_len()
            + self.destination.byte_len()
            + self.disband_prompt.byte_len()
            + self.leader_tip.bytes()
            + self.leader.as_ref().map_or(0, |l| l.name.byte_len())
            + size_of_val(&*self.rows)
            + self.rows.iter().map(Subunit::bytes).sum::<usize>()
            + choices_bytes(&self.choices)
    }
}

fn choices_bytes(choices: &[Choice]) -> usize {
    size_of_val(choices) + choices.iter().map(Choice::bytes).sum::<usize>()
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub deselect_all: Tip,
    pub reorganize: Tip,
    pub close_unit: Tip,
    pub center_unit: Tip,
    pub select_unit: Tip,
    pub selection: Box<[MapUnitId]>,
    pub cards: Box<[Card]>,
    pub leaders: Box<[Commander]>,
    pub actions: Box<[Choice]>,
    pub battle: Option<Box<BattleView>>,
}
impl Snapshot {
    pub fn variable_bytes(&self) -> usize {
        size_of_val(&*self.selection)
            + self.deselect_all.bytes()
            + self.reorganize.bytes()
            + self.close_unit.bytes()
            + self.center_unit.bytes()
            + self.select_unit.bytes()
            + size_of_val(&*self.cards)
            + self.cards.iter().map(Card::bytes).sum::<usize>()
            + size_of_val(&*self.leaders)
            + self.leaders.iter().map(|c| c.name.byte_len()).sum::<usize>()
            + choices_bytes(&self.actions)
            + self.battle.as_ref().map_or(0, |b| size_of::<BattleView>() + b.bytes())
    }
}

pub fn points() -> Vec<Point> {
    let mut result = orders::points();
    result.extend(combat::points());
    result.extend(tooltips::points());
    result.extend([
        LOOT.point(),
        BLOCKADE.point(),
        Point::keep(0x1467e05, "8b 91 38 01 00 00", "Selected unit attrition").uses(&[0x138]),
        Point::keep(0x14679ff, "ff 52 68", "Army for looting").uses(&[0x68]),
        Point::keep(0x1468921, "ff 50 78", "Fleet for blockade").uses(&[0x78]),
    ]);
    result.push(MAY_TRAIN.point());
    result.push(Point::keep(0x104811c, "48 8b 86 88 00 00 00 48 85 c0 74 06 80 78 50 00 74 2f", "Active flagship design").uses(&[0x88, 0x50]));
    result.extend([MAXIMUM.point(), DRILL.point(), Point::keep(0xae7317, "48 63 4f 30", "Regiment drill").uses(&[0x30])]);
    result
}

fn place(m: &Memory, p: Province) -> GResult<GameText> {
    match p.geometry(m)? {
        Some(g) => text(game_string::read(m, g.addr() + ProvinceGeometry::NAME)?),
        None => text(p.id(m)?.to_string().into_bytes()),
    }
}

fn commander(m: &Memory, u: Unit) -> GResult<Option<Commander>> {
    if let Some(l) = u.leader(m)? {
        if l.unit(m)? == Some(u) {
            return Commander::read(m, l).map(Some);
        }
    }
    Ok(None)
}

fn morale_percent(now: i32, maximum: i32) -> i32 {
    ((now.max(0) as f32 / maximum.max(now).max(1) as f32) * 100.0) as i32
}

pub fn map_morale(m: &Memory, u: Unit) -> GResult<i32> {
    let mut now = 0i32;
    let mut maximum = 0i32;
    eu4_harmony_core_native::objects::army_rva::MORALE.call(m, [u.addr(), &raw mut now as usize, 1])?;
    MAXIMUM.target().call(m, [u.addr(), &raw mut maximum as usize, 1, 0])?;
    Ok(morale_percent(now, maximum))
}
pub use combat::map_side;
fn read_card(m: &Memory, ctx: &World, country: crate::Country, u: Unit, id: MapUnitId, remaining: &mut usize) -> GResult<Card> {
    let mut rows = Vec::new();
    for r in u.regiments().slots(m, *remaining)?.into_iter().flatten() {
        rows.push(Subunit::read(m, Some(country), r)?);
    }
    *remaining -= rows.len();
    let p = u.location(m)?.ok_or_else(|| "missing location".to_string())?;
    let path = u.path().read(m, MAX_ROWS)?;
    let destination = match path.first() {
        Some(&n) => crate::province_array(m, ctx.world)?.get(n as usize).map(|d| place(m, d)).transpose()?.unwrap_or_default(),
        None => GameText::empty(),
    };
    let mut now = 0i32;
    let mut maximum = 0i32;
    let mut drill = 0i32;
    let mut visible = 0u8;
    eu4_harmony_core_native::objects::army_rva::MORALE.call(m, [u.addr(), std::ptr::from_mut(&mut now) as usize, 1])?;
    MAXIMUM.target().call(m, [u.addr(), std::ptr::from_mut(&mut maximum) as usize, 0, 0])?;
    if id.kind == MapUnitKind::Army {
        DRILL.target().call(m, [u.addr(), std::ptr::from_mut(&mut drill) as usize, std::ptr::from_mut(&mut visible) as usize, 0])?;
    }
    let transport_room = orders::transport_room(m, u, id)?;
    let mut loot = None;
    let mut blockade = None;
    let mut mission = None;
    let mut company_manpower = None;
    match id.kind {
        MapUnitKind::Army => {
            let army = m.call(m.vslot(u.addr(), 0x68)?, &[u.addr()])?;
            let company = m.ptr(army + Unit::COMPANY)?;
            if company != 0 {
                company_manpower = Some(m.i32(company + 0x58)? / 1000);
            }
            let mut amount = 0i32;
            LOOT.target().call(m, [army, std::ptr::from_mut(&mut amount) as usize, 0])?;
            loot = Some(amount);
            mission = match movement::current_mission(m, u)? {
                Some(movement::ArmyMissionKind::RebelHunt) => Some(Mission::Suppress),
                Some(movement::ArmyMissionKind::CarpetSiege) => Some(Mission::Siege),
                _ => None,
            };
        }
        MapUnitKind::Navy => {
            let fleet = m.call(m.vslot(u.addr(), 0x78)?, &[u.addr()])?;
            blockade = Some(BLOCKADE.target().call(m, [fleet, 0, 0])? as i32);
            if u.task(m)? != 0 {
                mission = Some(Mission::Fleet);
            }
        }
    }
    Ok(Card {
        company_manpower,
        leader_tip: tooltips::leader(m, u, id.kind)?,
        attrition: m.i32(u.addr() + 0x138)?,
        loot,
        blockade,
        mission,
        transport_room,
        drill: (visible != 0).then_some(drill / 1000),
        morale: morale_percent(now, maximum),
        id,
        name: text(game_string::read(m, u.addr() + 0x148)?)?,
        disband_prompt: text(game_string::localized(m, c"CONFIRM_DISBAND_TITLE".as_ptr() as usize)?)?,
        location: place(m, p)?,
        destination,
        locked: movement::locked(m, u)?,
        exiled: u.exiled(m)?,
        retreating: movement::retreating(m, u)?,
        leader: commander(m, u)?,
        rows: rows.into_boxed_slice(),
        choices: orders::actions(m, ctx, country, u, id)?,
    })
}

pub fn evaluate(m: &Memory, ctx: &World, query: &Query) -> GResult<Snapshot> {
    if query.selected.len() > MAX_SELECTED || query.cards.len() > MAX_SELECTED || query.basis.len() > MAX_SELECTED {
        return Err("too many unit cards".to_string().into());
    }
    let Some(actor) = ctx.player.acting() else { return Ok(Snapshot::default()) };
    let country = crate::country(m, ctx, actor)?;
    let wanted: HashSet<_> = query.selected.iter().copied().collect();
    let mut owned = HashMap::new();
    let mut battle = None;
    let mut ambiguous = false;
    for u in country.units().read(m, movement::MAX_UNITS)? {
        if u.owner(m)? != actor {
            continue;
        }
        if let Some(binding) = query.combat {
            if let Some(b) = u.battle(m)? {
                if ViewBinding::from_binding(b.addr()) == Some(binding) && !b.settled(m)? {
                    ambiguous |= battle.is_some_and(|(_, old)| old != b);
                    battle = Some((u, b));
                }
            }
        }
        if !wanted.is_empty() {
            if let Some(id) = movement::identity(m, u)?.filter(|id| wanted.contains(id)) {
                owned.insert(id, u);
            }
        }
    }
    let mut selected = query.gui_order(owned);
    let selection = query.select_cards(&mut selected);
    let mut remaining = MAX_ROWS;
    let mut cards = vec![];
    let mut bytes = 0;
    for &(id, u) in &selected {
        let card = read_card(m, ctx, country, u, id, &mut remaining)?;
        bytes += card.bytes() + size_of::<Card>();
        if bytes > MAX_BYTES {
            return Err("unit selection exceeds publication limit".to_string().into());
        }
        cards.push(card);
    }
    let mut leaders = vec![];
    let mut actions = vec![];
    let mut page = Snapshot::default();
    if !selected.is_empty() {
        actions.push(orders::merge(m, country, &selected)?);
        if tooltips::selection(m, &selected, &mut page)? {
            orders::transfers(m, &selected, &cards, &mut actions)?;
        }
    }
    if let [(id, u)] = selected.as_slice() {
        orders::attachments(m, *u, *id, &mut actions)?;
        orders::recruit::choices(m, country, *u, *id, &mut actions)?;
        orders::missions::choices(m, ctx, *u, *id, query.mission, &query.areas, &mut actions)?;
        if query.leaders {
            orders::leaders(m, country, *u, *id, &mut leaders, &mut actions)?;
        }
    }
    let retreat_battle = battle;
    let battle = match battle {
        Some((u, b)) if !ambiguous => Some(Box::new(combat::read(m, ctx, u, b, &mut remaining)?)),
        _ => None,
    };
    if query.mission == Some(Mission::Retreat) {
        if let Some((_, b)) = retreat_battle {
            if let Some(view) = battle.as_ref().filter(|view| view.may_retreat) {
                orders::retreats(m, ctx, b, view.number, &mut actions)?;
            }
        }
    }
    let page =
        Snapshot { selection, cards: cards.into_boxed_slice(), leaders: leaders.into_boxed_slice(), actions: actions.into_boxed_slice(), battle, ..page };
    if page.variable_bytes() > MAX_BYTES {
        return Err("unit publication exceeds limit".to_string().into());
    }
    Ok(page)
}

#[cfg(test)]
#[test]
fn gui_selection_counts_every_id_and_resolves_each_owned_unit_once_in_order() {
    let army = MapUnitId { kind: MapUnitKind::Army, id: 7 };
    let fleet = MapUnitId { kind: MapUnitKind::Navy, id: 7 };
    let missing = MapUnitId { id: 9, ..army };
    let query = Query {
        selected: Box::new([fleet, missing, army, fleet]),
        combat: None,
        leaders: false,
        mission: None,
        areas: Box::default(),
        basis: Box::default(),
        cards: Box::default(),
    };
    assert_eq!(query.variable_bytes(), 4 * size_of::<MapUnitId>());
    let a = Unit::from_addr(1).unwrap();
    let b = Unit::from_addr(2).unwrap();
    let mut selected = query.gui_order(HashMap::from([(army, a), (fleet, b)]));
    assert_eq!(selected, [(fleet, b), (army, a)]);
    let mut subset = Query { basis: Box::new([army, fleet]), cards: Box::new([army]), ..query };
    assert_eq!(&*subset.select_cards(&mut selected), &[fleet, army]);
    assert_eq!(selected, [(fleet, b), (army, a)]);
    subset.basis = Box::new([fleet, army]);
    assert_eq!(&*subset.select_cards(&mut selected), &[fleet, army]);
    assert_eq!(selected, [(army, a)]);
}

#[cfg(test)]
#[test]
fn morale_bar_uses_the_current_limit() {
    assert_eq!(morale_percent(0, 0), 0);
    assert_eq!(morale_percent(3300, 3000), 100);
    assert_eq!(morale_percent(2000, 3000), 66);
}
