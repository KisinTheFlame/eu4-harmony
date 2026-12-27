//! Naval mission destinations. The picker and command validation use the
//! same fleet, visibility, range and routing checks under world ownership.
use super::*;
mod forecast;
use crate::domain::dialogs::outgoing::{PORT_ZONE, SIGHT, SIGHT_END};
use crate::{
    domain::{
        foreign::{commerce, merchants, trade},
        ProvinceId,
    },
    economy::{localized, Value},
    Ctx, ProvinceArray,
};
use eu4_harmony_core_native::{
    containers,
    objects::{campaign::globals, RouteOptions, TradeNode},
};

const VALID: usize = 0x40;
const MEMBERS: usize = 0x68;
const RANK_SIZE: usize = 0xc;
const PRIVATEER_SHARE: usize = 0x233f944;
const TRUCE: usize = 0x45;
const LOST_WAR: usize = 0x44;
const PIRATE: usize = globals::SPECIAL_COUNTRIES[1];
const SKIP_START: usize = 2;
const ROUTE_COUNT: usize = 0x10;
const ROUTE_LAST: usize = 0x38;
const LARGE_NODE: usize = 55;
static NEIGHBOR: CheckedCall<2> = CheckedCall::direct(0x14182bf, "e8 fc 52 60 ff", "Controlled neighbor of a fleet destination");
static ACCESS: CheckedCall<2> = CheckedCall::direct(0x14182ce, "e8 ad a8 60 ff", "Access to a fleet destination through a neighbor");
static IN_RANGE: CheckedCall<3> = CheckedCall::direct(0x141835e, "e8 6d 9d f3 fe", "Trade range of a naval mission");
static REACH: CheckedCall<4> = CheckedCall::direct(0x14183c7, "e8 94 d8 92 ff", "Fleet route to a visible sea zone");
static INLAND: CheckedCall<1> = CheckedCall::direct(0x141846b, "e8 50 1b 75 ff", "Pirate hunting with galleys only");
static SMALL_SEARCH: CheckedCall<7> = CheckedCall::direct(0x1419f3a, "e8 d1 3c 55 ff", "Route to one of a small set of node provinces");
static LARGE_SEARCH: CheckedCall<7> = CheckedCall::direct(0x1419f41, "e8 ba 2f 55 ff", "Route to one of a large set of node provinces");
static UPSTREAM: CheckedCall<3> = CheckedCall::direct(0x141a593, "e8 e8 ce 73 ff", "Upstream power for naval mission sorting");
const DROP_ROUTES: GameFunction<1> = GameFunction::at(0x15f3e0);

pub(super) fn points() -> Vec<Point> {
    let mut points = forecast::points();
    points.extend([
        NEIGHBOR.point(),
        ACCESS.point(),
        IN_RANGE.point(),
        REACH.point(),
        INLAND.point(),
        SMALL_SEARCH.point(),
        LARGE_SEARCH.point(),
        UPSTREAM.point(),
        Point::keep(0x1418237, "48 63 80 a0 01 00 00", "Sea zone adjoining a node port").uses(&[PORT_ZONE]),
        Point::keep(0x1418299, "49 8b 88 20 23 00 00 49 8b 80 28 23 00 00", "Fleet owner's visibility").uses(&[SIGHT, SIGHT_END]),
        Point::keep(0x141815f, "ff 50 40", "Valid node under the fleet").uses(&[VALID]),
        Point::keep(0x14182ec, "ff 50 40", "Valid naval mission node definition").uses(&[VALID]),
        Point::keep(0x1418448, "44 3b 1d 89 54 f2 00", "Pirate entry counts as a merchant").uses(&[PIRATE]),
        Point::keep(0x1419e50, "48 3b 5e 68 72 57 48 3b 5e 70", "Node provinces for fleet routing").uses(&[MEMBERS, MEMBERS + 8]),
        Point::keep(0x1419ff5, "44 8b 15 48 59 f2 00", "Privateering truce threshold").uses(&[PRIVATEER_SHARE]),
        Point::keep(
            0x141a024,
            "4c 8b 8a 10 15 00 00 48 8d 04 c0 41 0f b6 4c c1 45 80 e1 01 4b 8d 04 c0 74 08 41 80 7c c1 44 01",
            "Privateering after a lost war",
        )
        .uses(&[Country::RELATIONS, TRUCE, LOST_WAR]),
        Point::keep(0x141a046, "48 83 c3 0c", "Trade power ranking stride").uses(&[RANK_SIZE]),
        Point::keep(0x1419e0d, "48 8d 05 84 11 82 00", "Naval mission route policy").uses(&[globals::ROUTE_POLICY]),
        Point::keep(0x1419efd, "c6 45 82 01", "Fleet destination search options"),
        Point::keep(0x96f524, "80 79 02 00", "Skip the initial destination test on a multi-target route").uses(&[SKIP_START]),
        Point::keep(0x1419eba, "66 c7 45 87 00 01 c6 45 89 01 c7 45 8c ff ff ff ff", "Naval route flags and unlimited steps"),
        Point::keep(0x1419f30, "83 f9 37", "Naval route algorithm threshold").uses(&[LARGE_NODE]),
        Point::keep(0x97134c, "48 8b 4e 10 48 8b 47 10 48 89 46 10 48 89 4f 10", "Returned route count").uses(&[ROUTE_COUNT]),
        Point::keep(0x9713a8, "48 89 46 38", "Last word of the returned route table").uses(&[ROUTE_LAST]),
        Point::keep(
            DROP_ROUTES,
            "40 53 48 83 ec 20 48 8b d9 48 83 c1 18 e8 be 0f f6 ff 48 8b 53 08 e8 75 5c 00 00 48 8b 4b 08 ba 30 00 00 00 48 83 c4 20 5b e9 e2 a0 5d 01",
            "Destroy the route table, its paths and sentinel",
        ),
    ]);
    points
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionNode {
    pub index: i32,
    pub location: ProvinceId,
    pub name: GameText,
    pub leader: Option<Tag>,
    pub leader_tip: GameText,
    pub trader_frame: i32,
    pub income_frame: Option<i32>,
    pub trader_tip: Tip,
    pub income_tip: Tip,
    pub power_tip: Tip,
    pub power_label: GameText,
    pub send_tip: GameText,
    pub power: i32,
    pub trader_rank: u8,
    pub income_rank: u8,
    pub shield_rank: i16,
    pub command: Option<Command>,
}

impl MissionNode {
    pub(in crate::domain::units) fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.leader_tip.byte_len()
            + self.power_label.byte_len()
            + self.send_tip.byte_len()
            + self.trader_tip.bytes()
            + self.income_tip.bytes()
            + self.power_tip.bytes()
            + self.command.as_ref().map_or(0, |c| size_of_val(&*c.targets) + c.written.byte_len())
    }
}

// The row constructor queries all ports and sea zones together. The result
// is an owning map of paths, even when no route was found.
fn route(m: &Memory, fleet: Unit, start: Province, destinations: &[usize]) -> GResult<bool> {
    if destinations.is_empty() {
        return Ok(false);
    }
    let search = if destinations.len() < LARGE_NODE { &SMALL_SEARCH } else { &LARGE_SEARCH };
    let mut policy = m.at(globals::ROUTE_POLICY);
    let mut options = [0u64; RouteOptions::SIZE / 8];
    let at = options.as_mut_ptr() as usize;
    m.write(at + SKIP_START, &[1])?;
    m.write(at + RouteOptions::ONE_HOP, &[1])?;
    m.write(at + RouteOptions::READ_ROUTE, &[1])?;
    m.write(at + RouteOptions::LIMIT, &(-1i32).to_le_bytes())?;
    m.write(at + RouteOptions::TAG, &RouteOptions::NO_TAG.to_le_bytes())?;
    let range = destinations.as_ptr_range();
    let vector = [range.start, range.end, range.end];
    let mut table = [0usize; ROUTE_LAST / 8 + 1];
    let out = table.as_mut_ptr() as usize;
    search.target().call(m, [&raw mut policy as usize, out, fleet.addr(), start.addr(), vector.as_ptr() as usize, at, 1])?;
    let found = table[ROUTE_COUNT / 8] != 0;
    DROP_ROUTES.call(m, [out])?;
    Ok(found)
}

fn blocked(m: &Memory, country: Country, node: TradeNode, threshold: i32) -> GResult<bool> {
    for at in containers::entries(m, node.addr() + TradeNode::POWER_BEGIN, RANK_SIZE, 32768)? {
        let tag = Tag(m.u64(at)?);
        let mut share = 0i32;
        trade::SHARE.call(m, [node.addr(), &raw mut share as usize, tag.0 as usize])?;
        if share < threshold {
            break;
        }
        if let Some(relation) = country.relations().get(m, tag.index() as usize, 32768)? {
            if m.u8(relation.addr() + TRUCE)? & 1 != 0 && m.u8(relation.addr() + LOST_WAR)? == 1 {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

struct Fleet {
    ctx: Ctx,
    unit: Unit,
    id: MapUnitId,
    start: Province,
    mode: Mission,
    inland_only: bool,
    provinces: ProvinceArray,
    sight: usize,
    sight_count: usize,
}

impl Fleet {
    fn read(m: &Memory, world: &World, unit: Unit, id: MapUnitId, mode: Mission) -> GResult<Option<Self>> {
        let Some(start) = unit.location(m)? else { return Ok(None) };
        if id.kind != MapUnitKind::Navy || unit.battle(m)?.is_some() || movement::retreating(m, unit)? || unit.mothballed(m)? || !mode.available(m, unit)? {
            return Ok(None);
        }
        let player = unit.owner(m)?;
        let country = crate::country(m, world, player)?;
        let ctx = Ctx { world: world.world, date: world.date, countries: world.countries, player, country };
        let sight = m.ptr(country.addr() + SIGHT)?;
        let sight_count = containers::span(sight, m.ptr(country.addr() + SIGHT_END)?, 2, crate::MAX_PROVINCES + 1)?;
        let mut inland_only = mode == Mission::Pirates;
        if inland_only {
            for ship in unit.regiments().slots(m, MAX_ROWS)?.into_iter().flatten() {
                if let Some(model) = ship.r#type(m)? {
                    if matches!(model.kind(m)?, 3 | 4) {
                        inland_only = false;
                        break;
                    }
                }
            }
        }
        Ok(Some(Self { ctx, unit, id, start, mode, inland_only, provinces: crate::province_array(m, world.world)?, sight, sight_count }))
    }

    fn visible(&self, m: &Memory, zone: Province) -> GResult<bool> {
        let index = zone.id(m)? as usize;
        let actor = self.ctx.player.0 as usize;
        Ok((index < self.sight_count && m.u16(self.sight + index * 2)? as i16 > 0)
            || NEIGHBOR.target().call(m, [zone.addr(), actor])? as u8 != 0
            || ACCESS.target().call(m, [zone.addr(), actor])? as u8 != 0)
    }

    // Preserve the original province traversal order for ties. Privateering
    // and pirate hunting include the current node first, even out of range.
    fn candidates(&self, m: &Memory, only: Option<i32>) -> GResult<Vec<Destination>> {
        let mut rows = Vec::new();
        let current = self.start.trade_node(m)?;
        for node in trade::trade_nodes(m, &self.ctx)? {
            let index = m.i32(node.addr() + merchants::INDEX)?;
            if only.is_some_and(|i| i != index) {
                continue;
            }
            let Some(def) = node.definition(m)? else { continue };
            let Some(location) = ProvinceId::new(m.u32(def.addr() + merchants::LOCATION)?) else { continue };
            let Some(center) = self.provinces.get(location.get() as usize) else { continue };
            let valid = |at| -> Result<bool, String> { Ok(m.call(m.vslot(at, VALID)?, &[at])? as u8 != 0) };
            let here = self.mode != Mission::Trade && current == Some(node) && valid(node.addr())?;
            if self.inland_only && INLAND.target().call(m, [def.addr()])? as u8 == 0 {
                continue;
            }
            let scale = 1000i32;
            if !here && (!valid(def.addr())? || IN_RANGE.target().call(m, [self.ctx.country.addr(), center.addr(), &raw const scale as usize])? as u8 == 0) {
                continue;
            }
            let entry = m.ptr(node.addr() + trade::ENTRIES)? + self.ctx.player.index() as usize * trade::ENTRY_SIZE;
            let fixed = |offset| m.i32(entry + offset);
            let bound = (i64::from(fixed(trade::MAX_DEMAND)?) * i64::from(fixed(trade::MAX_POWER)?) / 1000) as i32;
            let power = fixed(trade::OWN_POWER)?.min(bound.max(0)).wrapping_add(fixed(trade::GOT)?).wrapping_sub(fixed(trade::GIVEN)?);
            let merchant = m.u8(entry + trade::HAS_MERCHANT)? != 0 || i32::from(self.ctx.player.index()) == m.i32(m.at(PIRATE))?;
            if self.mode == Mission::Trade && power <= 0 && !merchant {
                continue;
            }
            let mut first = here.then_some(0);
            let mut targets = Vec::new();
            for raw in containers::pointers(m, def.addr() + MEMBERS, crate::MAX_PROVINCES + 1)? {
                let Some(province) = Province::from_addr(raw) else { continue };
                let Some(geometry) = province.geometry(m)? else { continue };
                let land = geometry.terrain(m)? & ProvinceGeometry::LAND != 0;
                if land && province.port(m)? == 0 {
                    continue;
                }
                targets.push(raw);
                let order = province.id(m)?;
                if first.is_some_and(|old| old <= order) {
                    continue;
                }
                let zone = if land {
                    let port = m.u32(geometry.addr() + PORT_ZONE)?;
                    if !province.owner(m)?.valid() || port == 0 {
                        continue;
                    }
                    let Some(zone) = self.provinces.get(port as usize) else { continue };
                    zone
                } else {
                    province
                };
                if self.visible(m, zone)? && REACH.target().call(m, [self.unit.addr(), zone.addr(), 0, 0])? as u8 != 0 {
                    first = Some(order);
                }
            }
            let Some(order) = first else { continue };
            let threshold = m.i32(m.at(PRIVATEER_SHARE))?;
            let truce = self.mode == Mission::Privateer && blocked(m, self.ctx.country, node, threshold)?;
            let command =
                if !truce && route(m, self.unit, self.start, &targets)? { Some(order_for(self.mode, self.id, index, self.start.id(m)?)?) } else { None };
            rows.push(Destination { order, node, index, location, power, merchant, home: m.u8(entry + trade::HOME)? != 0, truce, command });
        }
        rows.sort_by_key(|n| n.order);
        Ok(rows)
    }
}

struct Destination {
    order: i32,
    node: TradeNode,
    index: i32,
    location: ProvinceId,
    power: i32,
    merchant: bool,
    home: bool,
    truce: bool,
    command: Option<Command>,
}

fn order_for(mode: Mission, id: MapUnitId, index: i32, start: i32) -> GResult<Command> {
    let name = match mode {
        Mission::Trade => "trade_mission",
        Mission::Privateer => "privateer_mission",
        Mission::Pirates => "pirate_hunt",
        _ => return Err("invalid trade node mission".to_string().into()),
    };
    let written = write(name, Block::new().id("unit", id.id).word("index", index).word("start", start).word("replace", "yes"));
    Ok(Command {
        created: None,
        transfer: Box::default(),
        action: Action::Target(mode, index),
        previous: start as u64,
        targets: Box::new([id]),
        areas: Box::default(),
        written: text(written.into_bytes())?,
    })
}

pub(super) fn recheck(m: &Memory, ctx: &World, unit: Unit, id: MapUnitId, mode: Mission, index: i32) -> Option<Command> {
    Fleet::read(m, ctx, unit, id, mode).ok()??.candidates(m, Some(index)).ok()?.pop()?.command
}

fn trader_rank(home: bool, merchant: bool, collects: bool) -> u8 {
    if home {
        3
    } else if !merchant {
        0
    } else if collects {
        2
    } else {
        1
    }
}

pub(in crate::domain::units) fn capture(m: &Memory, ctx: &World, unit: Unit, id: MapUnitId, mode: Mission) -> GResult<Box<[MissionNode]>> {
    let Some(fleet) = Fleet::read(m, ctx, unit, id, mode)? else { return Ok(Box::default()) };
    let mut rows = vec![];
    let actor = fleet.ctx.player;
    let country = commerce::country_name(m, actor)?;
    let estimate = forecast::FleetCost::read(m, &fleet)?;
    for d in fleet.candidates(m, None)? {
        let Some(def) = d.node.definition(m)? else { continue };
        let at = d.node.addr();
        let name = text(def.name().read(m)?)?;
        let leader = commerce::leader(m, at, &name)?;
        let first = d.node.power_begin(m)?;
        let shield_rank = if first != 0 && d.node.power_end(m)?.saturating_sub(first) >= RANK_SIZE { Tag(m.u64(first)?).index() } else { 0 };
        let mut income = commerce::node_income(m, &fleet.ctx, at, &country)?;
        let collects = income.frame == Some(1);
        let income_rank = if collects {
            3
        } else if d.merchant && income.frame == Some(2) {
            2
        } else {
            let mut upstream = 0i32;
            UPSTREAM.target().call(m, [at, &raw mut upstream as usize, actor.0 as usize])?;
            u8::from(upstream != 0)
        };
        let mut trader_tip = display::native_tip(m, |out| commerce::MISSION_TEXT.call(m, [at, actor.0 as usize, out]))?;
        let mut power_tip = commerce::current_power(m, at, actor, d.power)?;
        let power_label = display::fixed(m, d.power, 1)?;
        power_tip.main = localized(m, c"CURRENT_POWER", [(c"VAL", Value::Text(power_label.as_bytes()))])?;
        let mut send_tip = if let Some(cost) = &estimate { cost.describe(m, &fleet, d.node, &name, income.frame == Some(2))? } else { GameText::empty() };
        if !send_tip.is_empty() {
            for tip in [&mut power_tip, &mut trader_tip, &mut income.indicator] {
                forecast::append(&mut tip.main, &send_tip)?;
            }
        }
        if d.truce {
            let warning = localized(m, c"PRIVATEER_LOST_WAR", [(c"TRADEPOWER", Value::Fixed(m.i32(m.at(PRIVATEER_SHARE))?))])?;
            forecast::append(&mut send_tip, &warning)?;
        }
        if send_tip.is_empty() {
            send_tip = localized(m, c"SEND_PATROL_TO", [(c"NAME", Value::Text(name.as_bytes()))])?;
        }
        trim_tip(m, &mut power_tip)?;
        trim_tip(m, &mut trader_tip)?;
        trim_tip(m, &mut income.indicator)?;
        let send_tip = trim(m, send_tip.as_bytes())?;
        rows.push(MissionNode {
            index: d.index,
            location: d.location,
            name,
            leader: leader.tag,
            leader_tip: leader.tip,
            shield_rank,
            trader_frame: if !d.merchant {
                1
            } else if collects {
                2
            } else {
                3
            },
            trader_rank: trader_rank(d.home, d.merchant, collects),
            income_rank,
            income_frame: income.frame,
            trader_tip,
            income_tip: income.indicator,
            power: d.power,
            power_label,
            power_tip,
            command: d.command,
            send_tip,
        });
    }
    Ok(rows.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::CountryRelation,
        test_image::{Image, Object},
    };

    #[test]
    fn routes_switch_at_55_targets_and_release_even_empty_results() {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
        static RELEASED: AtomicUsize = AtomicUsize::new(0);
        static LARGE_CALLED: AtomicBool = AtomicBool::new(false);
        extern "C" fn small(_: usize, out: usize, _: usize, _: usize, targets: usize, options: usize, one: usize) -> usize {
            let m = Memory { base: 0 };
            if one == 1
                && m.u8(options + SKIP_START) == Ok(1)
                && m.i32(options + RouteOptions::LIMIT) == Ok(-1)
                && containers::pointers(&m, targets, 55).is_ok_and(|v| v.len() == 54)
            {
                let _ = m.write(out + ROUTE_COUNT, &1usize.to_le_bytes());
            }
            out
        }
        extern "C" fn large(_: usize, out: usize, _: usize, _: usize, _: usize, _: usize, _: usize) -> usize {
            LARGE_CALLED.store(true, Relaxed);
            out
        }
        extern "C" fn destroy(_: usize) -> usize {
            RELEASED.fetch_add(1, Relaxed);
            0
        }
        let image = Image::new();
        image
            .function(SMALL_SEARCH.target().rva(), small as *const ())
            .function(LARGE_SEARCH.target().rva(), large as *const ())
            .function(DROP_ROUTES.rva(), destroy as *const ());
        let unit = Object::new(8);
        let province = Object::new(8);
        let destinations = [province.at(); 55];
        let query = |n| route(image.memory(), Unit::from_addr(unit.at()).unwrap(), Province::from_addr(province.at()).unwrap(), &destinations[..n]).unwrap();
        assert!(!query(0));
        assert!(query(54));
        assert_eq!(RELEASED.load(Relaxed), 1);
        assert!(!query(55));
        assert!(LARGE_CALLED.load(Relaxed));
        assert_eq!(RELEASED.load(Relaxed), 2);
    }

    #[test]
    fn privateering_requires_a_lost_war_and_active_truce_at_the_power_threshold() {
        extern "C" fn share(_: usize, out: usize, _: usize) -> usize {
            let _ = (Memory { base: 0 }).write(out, &150i32.to_le_bytes());
            out
        }
        let image = Image::new();
        image.function(trade::SHARE.rva(), share as *const ());
        let rank = Object::new(RANK_SIZE);
        let node =
            Object::new(TradeNode::POWER_END + 8).u64(TradeNode::POWER_BEGIN, rank.at() as u64).u64(TradeNode::POWER_END, (rank.at() + RANK_SIZE) as u64);
        let relation = Object::new(CountryRelation::SIZE).u8(TRUCE, 1).u8(LOST_WAR, 1);
        let country = Object::new(Country::RELATIONS + 16)
            .u64(Country::RELATIONS, relation.at() as u64)
            .u64(Country::RELATIONS + 8, (relation.at() + CountryRelation::SIZE) as u64);
        let check = |limit| blocked(image.memory(), Country::from_addr(country.at()).unwrap(), TradeNode::from_addr(node.at()).unwrap(), limit).unwrap();
        assert!(!check(151));
        assert!(check(150));
        relation.set(TRUCE, &[2]);
        assert!(!check(150));
        relation.set(TRUCE, &[3]);
        relation.set(LOST_WAR, &[0]);
        assert!(!check(150));
    }

    #[test]
    fn home_sorts_before_merchants_even_without_one() {
        assert_eq!(trader_rank(true, false, true), 3);
        assert_eq!(trader_rank(false, true, true), 2);
        assert_eq!(trader_rank(false, true, false), 1);
        assert_eq!(trader_rank(false, false, false), 0);
    }

    #[test]
    fn orders_use_the_node_index_and_fleets_original_location() {
        let fleet = MapUnitId { id: (210 << 32) | 54, kind: MapUnitKind::Navy };
        for (mode, command) in [(Mission::Privateer, "privateer_mission"), (Mission::Pirates, "pirate_hunt"), (Mission::Trade, "trade_mission")] {
            let order = order_for(mode, fleet, 12, 1301).unwrap();
            assert_eq!(order.written.as_bytes(), format!("{command}={{ unit={{ id=210 type=54 }} index=12 start=1301 replace=yes }}").as_bytes());
            assert_ne!(order, order_for(mode, fleet, 12, 1302).unwrap());
            assert_ne!(order, order_for(mode, fleet, 10, 1301).unwrap());
        }
        assert!(order_for(Mission::Explore, fleet, 12, 1301).is_err());
    }
}
