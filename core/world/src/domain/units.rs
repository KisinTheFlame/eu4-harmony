//! Selected armies and fleets. All handles expire before publication.
mod combat;
mod commanders;
mod display;
use crate::domain::internal::{leaders as native_leaders, tooltip::trim};
use eu4_harmony_core_native::objects::Country;
fn trim_tip(m: &Memory, tip: &mut Tip) -> GResult<()> {
    if !tip.main.is_empty() {
        tip.main = trim(m, tip.main.as_bytes())?;
    }
    if !tip.delayed.is_empty() {
        tip.delayed = trim(m, tip.delayed.as_bytes())?;
    }
    Ok(())
}
fn trim_choices(m: &Memory, choices: &mut [Choice]) -> GResult<()> {
    for choice in choices {
        if !choice.help.is_empty() {
            choice.help = trim(m, choice.help.as_bytes())?;
        }
        if !choice.delayed.is_empty() {
            choice.delayed = trim(m, choice.delayed.as_bytes())?;
        }
    }
    Ok(())
}

mod confirmations;
mod orders;
pub(in crate::domain) use orders::{checked_unit, merge_order, merge_refusal};
mod tooltips;
pub use combat::{BattleView, Formation, ShipDeployment, Side, ViewBinding};
pub use orders::missions::regions::{MissionDialog, MissionRegion};
pub use orders::{build_command, Action, Choice, Command, Mission, MissionNode};
pub(in crate::domain) use tooltips::FORMAT_REASON_LINE;

use super::{bar::text, ConfirmPrompt, MapUnitId, MapUnitKind, Tip};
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
    pub frame: i32,
    pub kind_tip: Tip,
    pub female: bool,
    pub personality: Option<native_leaders::Personality>,
    pub unassigned: bool,
    pub drilling: Option<Tip>,
    pub fire: i32,
    pub shock: i32,
    pub maneuver: i32,
    pub siege: i32,
}
impl Commander {
    fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.kind_tip.bytes()
            + self.personality.as_ref().map_or(0, |p| p.texture.byte_len() + p.tip.bytes())
            + self.drilling.as_ref().map_or(0, Tip::bytes)
    }
    fn read(m: &Memory, l: Leader) -> GResult<Self> {
        let frame = native_leaders::FRAME.call(m, [l.addr()])? as i32;
        let mut personality = native_leaders::personality(m, l)?;
        if let Some(p) = &mut personality {
            trim_tip(m, &mut p.tip)?;
        }
        let mut kind_tip = commanders::kind(m, frame)?;
        trim_tip(m, &mut kind_tip)?;
        Ok(Self {
            id: m.u64(l.addr() + Leader::ID)?,
            name: text(l.name().read(m)?)?,
            frame,
            kind_tip,
            personality,
            female: l.female(m)?,
            unassigned: l.unit(m)?.is_none(),
            drilling: None,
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
    /// The reorganization lists compare the unit type's content key.
    pub type_key: Box<[u8]>,
    pub help: GameText,
    pub delayed: GameText,
    pub kind: usize,
    pub strength: i32,
    pub morale: i32,
    pub drill: Option<i32>,
    pub special: usize,
    pub stolen: bool,
    pub amount: GameText,
    pub drill_tip: Tip,
    pub flagship_tip: Tip,
    pub modifications: Box<[native_leaders::Personality]>,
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
        let mut tip = match country {
            Some(c) => tooltips::subunit(m, c, r, model, strength, kind)?,
            None => Tip::default(),
        };
        trim_tip(m, &mut tip)?;
        let design = if kind >= 3 { r.flagship_design(m)? } else { 0 };
        let stolen = design != 0 && m.u8(design + 0x50)? != 0;
        let flagship = design != 0 && !stolen;
        let drill = if kind < 3 && MAY_TRAIN.target().call(m, [r.addr()])? as u8 != 0 { Some(r.drill(m)? / 1000) } else { None };
        let amount = if country.is_some() { display::render(m, r.addr(), 0x78)? } else { GameText::empty() };
        let flagship_tip = if flagship && country.is_some() { display::pair(m, c"FLAGSHIP_ICON_TEXT", c"FLAGSHIP_ICON_TEXT_DESC")? } else { Tip::default() };
        Ok(Self {
            id: m.u64(r.addr() + Regiment::ID)?,
            name: text(r.name().read(m)?)?,
            help: tip.main,
            delayed: tip.delayed,
            model: text(game_string::localized(m, key.as_ptr() as usize)?)?,
            type_key: if country.is_some() { key.into_bytes().into_boxed_slice() } else { Box::default() },
            kind,
            strength,
            morale: r.morale(m)?,
            drill,
            amount,
            flagship,
            stolen,
            flagship_tip,
            drill_tip: if let Some(c) = country.filter(|_| drill.is_some()) { display::drill_tip(m, r.drill(m)?, Some(r), None, c)? } else { Tip::default() },
            modifications: if flagship && country.is_some() { display::modifications(m, design)? } else { Box::default() },
            special: r.special_category(m)? as usize,
            target: None,
            disengaged: kind >= 3 && m.u8(r.addr() + 0x90)? != 0,
        })
    }
    fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.model.byte_len()
            + self.type_key.len()
            + self.amount.byte_len()
            + self.drill_tip.bytes()
            + self.flagship_tip.bytes()
            + size_of_val(&*self.modifications)
            + self.modifications.iter().map(|p| p.texture.byte_len() + p.tip.bytes()).sum::<usize>()
            + self.help.byte_len()
            + self.delayed.byte_len()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub display: display::Display,
    pub id: MapUnitId,
    pub next: Option<MapUnitId>,
    pub previous: Option<MapUnitId>,
    pub name: GameText,
    pub company: bool,
    pub yellow_morale: bool,
    pub leader_tip: Tip,
    pub locked: bool,
    pub exiled: bool,

    pub morale: i32,
    pub drill: Option<i32>,
    pub leader: Option<Commander>,
    pub rows: Box<[Subunit]>,
    pub choices: Box<[Choice]>,
}
impl Card {
    fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.display.bytes()
            + self.leader_tip.bytes()
            + self.leader.as_ref().map_or(0, Commander::bytes)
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
    pub headers: [Tip; 4],
    pub desc: GameText,
    pub caption: GameText,
    pub no_leader: GameText,
    pub deselect_all: Tip,
    pub reorganize: Tip,
    pub reorg_select: Tip,
    pub reorg_tips: [GameText; 7],
    pub close_unit: Tip,
    pub center_unit: Tip,
    pub select_unit: Tip,
    pub selection: Box<[MapUnitId]>,
    pub cards: Box<[Card]>,
    pub leaders: Box<[Commander]>,
    pub actions: Box<[Choice]>,
    pub mission_nodes: Box<[MissionNode]>,
    pub mission_dialog: Option<Box<MissionDialog>>,
    pub node_sort_help: GameText,
    pub battle: Option<Box<BattleView>>,
}
impl Snapshot {
    pub fn variable_bytes(&self) -> usize {
        size_of_val(&*self.selection)
            + self.headers.iter().map(Tip::bytes).sum::<usize>()
            + self.desc.byte_len()
            + self.caption.byte_len()
            + self.no_leader.byte_len()
            + self.deselect_all.bytes()
            + self.reorganize.bytes()
            + self.reorg_select.bytes()
            + self.reorg_tips.iter().map(GameText::byte_len).sum::<usize>()
            + self.close_unit.bytes()
            + self.center_unit.bytes()
            + self.select_unit.bytes()
            + size_of_val(&*self.cards)
            + self.cards.iter().map(Card::bytes).sum::<usize>()
            + size_of_val(&*self.leaders)
            + self.leaders.iter().map(Commander::bytes).sum::<usize>()
            + choices_bytes(&self.actions)
            + self.node_sort_help.byte_len()
            + size_of_val(&*self.mission_nodes)
            + self.mission_nodes.iter().map(MissionNode::bytes).sum::<usize>()
            + self.mission_dialog.as_deref().map_or(0, MissionDialog::bytes)
            + self.battle.as_ref().map_or(0, |b| size_of::<BattleView>() + b.bytes())
    }
}

pub fn points() -> Vec<Point> {
    let mut result = orders::points();
    result.extend(display::points());
    result.extend(display::detail_points());
    result.extend(combat::points());
    result.extend([
        Point::keep(0x145f538, "44 39 7d 78", "Ruler commanding a unit").uses(&[Leader::ROYAL_RULER]),
        Point::keep(0x145f542, "44 39 7d 7c", "Heir commanding a unit").uses(&[Leader::ROYAL_HEIR]),
        Point::keep(0x145f55f, "48 8b 49 48", "Company template").uses(&[0x48]),
        Point::keep(0x145f56b, "ff 50 50", "Company supplies a commander").uses(&[0x50]),
    ]);
    result.extend(confirmations::points());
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
    let mut now = 0i32;
    let mut maximum = 0i32;
    let mut drill = 0i32;
    let mut visible = 0u8;
    eu4_harmony_core_native::objects::army_rva::MORALE.call(m, [u.addr(), std::ptr::from_mut(&mut now) as usize, 1])?;
    MAXIMUM.target().call(m, [u.addr(), std::ptr::from_mut(&mut maximum) as usize, 0, 0])?;
    if id.kind == MapUnitKind::Army {
        DRILL.target().call(m, [u.addr(), std::ptr::from_mut(&mut drill) as usize, std::ptr::from_mut(&mut visible) as usize, 0])?;
    }
    Ok(Card {
        display: display::capture(m, country, u, id, &rows)?,
        company: u.company(m)? != 0,
        next: None,
        previous: None,
        yellow_morale: {
            let maintenance = if id.kind == MapUnitKind::Army { crate::economy::LAND_MAINTENANCE } else { crate::economy::NAVAL_MAINTENANCE };
            let drilling = movement::task_kind(m, u)? == Some(15);
            drilling || (m.i32(country.addr() + maintenance)? < 1000 && u.company(m)? == 0 && m.call(m.vslot(u.addr(), 0x90)?, &[u.addr()])? as u8 == 0)
        },
        leader_tip: tooltips::leader(m, u)?,
        drill: (visible != 0).then_some(drill / 1000),
        morale: morale_percent(now, maximum),
        id,
        name: text(game_string::read(m, u.addr() + 0x148)?)?,

        locked: movement::locked(m, u)?,
        exiled: u.exiled(m)?,

        leader: commander(m, u)?,
        rows: rows.into_boxed_slice(),
        choices: orders::actions(m, ctx, country, u, id)?,
    })
}

fn cycle_target(m: &Memory, candidates: impl Iterator<Item = Unit>) -> GResult<Option<MapUnitId>> {
    for unit in candidates {
        if unit.regiments().len(m, movement::MAX_UNITS)? > 0 {
            return movement::identity(m, unit);
        }
    }
    Ok(None)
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
    let country_units = country.units().read(m, movement::MAX_UNITS)?;
    for &u in &country_units {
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
        let mut card = read_card(m, ctx, country, u, id, &mut remaining)?;
        // The single panel sorts its rows, but reorganization transfers
        // take the first matching members of the original unit vector.
        if selected.len() == 1 {
            sort_subunits(&mut card.rows);
        }
        if selected.len() == 1 && !card.rows.is_empty() && country_units.len() > 1 {
            if let Some(index) = country_units.iter().position(|unit| *unit == u) {
                let others = country_units[index + 1..].iter().chain(&country_units[..index]).copied();
                card.next = cycle_target(m, others.clone())?;
                card.previous = cycle_target(m, others.rev())?;
            }
        }
        trim_tip(m, &mut card.leader_tip)?;
        trim_choices(m, &mut card.choices)?;
        bytes += card.bytes() + size_of::<Card>();
        if bytes > MAX_BYTES {
            return Err("unit selection exceeds publication limit".to_string().into());
        }
        cards.push(card);
    }
    let mut leaders = vec![];
    let mut actions = vec![];
    let mut page = Snapshot::default();
    if let Some(Mission::Templates(target)) = query.mission {
        if let Some(&(_, unit)) = selected.iter().find(|(id, _)| *id == target) {
            orders::templates::choices(m, country, unit, target, &mut actions)?;
        }
    }
    if let Some((id, _)) = selected.first() {
        page.desc = description(cards.len(), &tooltips::localized(m, if id.kind == MapUnitKind::Army { c"ARMIES" } else { c"NAVIES" })?)?;
        page.caption = text(tooltips::localized(m, if cards.len() > 1 { c"SELECT" } else { c"GOTO_GOTO" })?)?;
        page.no_leader = text(tooltips::localized(m, c"NO_LEADER")?)?;
        actions.push(orders::merge(m, country, &selected)?);
        if tooltips::selection(m, &selected, &mut page)? {
            orders::transfers(m, &selected, &cards, &mut actions)?;
            if actions.iter().any(|a| matches!(a.action, Action::TransferKind { .. })) {
                page.reorg_tips = tooltips::reorg_tips(m, country, id.kind)?;
            }
        }
    }
    if let [(id, u)] = selected.as_slice() {
        orders::attachments(m, *u, *id, &mut actions)?;
        orders::recruit::choices(m, country, *u, *id, &mut actions)?;
        if let Some(mode) = query.mission.filter(|mode| mode.selects_node()) {
            page.node_sort_help = text(tooltips::localized(m, c"TRADE_LEADER_NAME_SORT_TOOLTIP")?)?;
            page.mission_nodes = orders::nodes::capture(m, ctx, *u, *id, mode)?;
        } else if let Some(mode) = query.mission.filter(|mode| mode.selects_region()) {
            page.mission_dialog = orders::missions::regions::capture(m, ctx, country, *u, *id, mode)?;
        } else {
            orders::missions::choices(m, *u, *id, query.mission, &query.areas, &mut actions)?;
        }
        if query.leaders {
            page.headers = native_leaders::headers(m)?;
            orders::leaders(m, ctx, country, *u, *id, &mut leaders, &mut actions)?;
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
    for t in [&mut page.deselect_all, &mut page.reorganize, &mut page.reorg_select, &mut page.close_unit, &mut page.center_unit, &mut page.select_unit]
        .into_iter()
        .chain(page.headers.iter_mut())
    {
        trim_tip(m, t)?;
    }
    trim_choices(m, &mut actions)?;
    let page =
        Snapshot { selection, cards: cards.into_boxed_slice(), leaders: leaders.into_boxed_slice(), actions: actions.into_boxed_slice(), battle, ..page };
    if page.variable_bytes() > MAX_BYTES {
        return Err("unit publication exceeds limit".to_string().into());
    }
    Ok(page)
}

#[cfg(test)]
#[test]
fn cycling_skips_empty_units_and_keeps_armies_and_fleets_in_country_order() {
    use eu4_harmony_core_native::{objects::campaign::classes, test_image::Object};
    let m = Memory { base: 0 };
    let empty = Object::new(0x50);
    let fleet = Object::new(0x50).u64(0, classes::FLEET as u64).u64(Unit::ID, 7).vector(Unit::REGIMENTS, &[1, 2]);
    let army = Object::new(0x50).u64(0, classes::ARMY as u64).u64(Unit::ID, 8).vector(Unit::REGIMENTS, &[1]);
    let candidates = [&empty, &fleet, &army, &empty].map(|u| Unit::from_addr(u.at()).unwrap());
    assert_eq!(cycle_target(&m, candidates.into_iter()).unwrap(), Some(MapUnitId { kind: MapUnitKind::Navy, id: 7 }));
    assert_eq!(cycle_target(&m, candidates.into_iter().rev()).unwrap(), Some(MapUnitId { kind: MapUnitKind::Army, id: 8 }));
    assert_eq!(cycle_target(&m, candidates.into_iter().take(1)).unwrap(), None);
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

fn description(count: usize, label: &[u8]) -> GResult<GameText> {
    text([count.to_string().as_bytes(), b" ", label].concat())
}
#[test]
fn selection_heading_keeps_the_localized_plural() {
    assert_eq!(description(1, b"Armies").unwrap().as_bytes(), b"1 Armies");
    assert_eq!(description(23, b"Navies").unwrap().as_bytes(), b"23 Navies");
}

fn sort_subunits(rows: &mut [Subunit]) {
    rows.sort_by_key(|r| {
        if r.flagship {
            0
        } else if r.stolen {
            1
        } else {
            (r.kind as i64 + 1) * 1_000_000 + i64::from(r.strength)
        }
    });
}

#[test]
fn flags_precede_categories_and_equal_strength_preserves_regiment_order() {
    let mut rows = [(1, 2, 1000), (2, 0, 1000), (3, 1, 1000), (4, 0, 1000), (5, 0, 700), (6, 4, 900), (7, 6, 950)].map(|(id, kind, strength)| Subunit {
        id,
        kind,
        strength,
        flagship: id == 7,
        stolen: id == 6,
        ..Default::default()
    });
    sort_subunits(&mut rows);
    assert_eq!(rows.map(|r| r.id), [7, 6, 5, 2, 4, 3, 1]);
}
