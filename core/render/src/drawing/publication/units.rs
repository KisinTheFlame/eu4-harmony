//! World values for unit selection. The GUI supplies the picking geometry.
pub(in crate::drawing) mod place;
use super::*;
use eu4_harmony_core_native::{
    containers,
    memory::Memory,
    objects::{list, Regiment, Unit},
    points::Point,
};
use eu4_harmony_core_world::domain::units::ViewBinding;
use eu4_harmony_core_world::{self as game, commands::movement, domain, GResult, Tag};
pub(in crate::drawing) use place::simulating;

use domain::units::CAN_DISPLAY;
pub const MAX_PUBLISHED_ARROWS: usize = 512;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishedUnitArrow {
    pub id: MapUnitId,
    pub style_name: Box<[u8]>,
    pub path_points: Box<[[u32; 3]]>,
    pub anchor: [u32; 3],
    pub total_len: u32,
    pub place_offset: u32,
    pub at_origin: bool,
    pub target_progress: u32,
    pub raw_advance: u32,
    pub flag: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublishedMovementArrows {
    pub entries: Box<[PublishedUnitArrow]>,
}

impl PublishedMovementArrows {
    pub(super) fn variable_bytes(&self) -> usize {
        size_of_val(&*self.entries) + self.entries.iter().map(|a| a.style_name.len() + size_of_val(&*a.path_points)).sum::<usize>()
    }
}

const LIMIT: usize = 16384;
pub(crate) const SELECTABLES: usize = 0x2180;
pub(super) fn points() -> Vec<Point> {
    let mut points = place::points();
    points.extend([
        Point::keep(CAN_DISPLAY, "48 89 5c 24 10 48 89 6c 24 18 56 57 41 54 41 56", "Check battle or siege participants"),
        Point::keep(0x8202c0, "4c 8b 81 c0 00 00 00 4d 85 c0 74 07 48 85 f6 49 0f 44 f0 4c 8b 81 c8 00 00 00", "Unit battle and siege")
            .uses(&[Unit::BATTLE, Unit::SIEGE]),
        Point::keep(0x10a4ea3usize, "48 8b 9b 80 21 00 00", "selectable list").uses(&[SELECTABLES]),
        Point::keep(0x10a4f1eusize, "83 bf 10 01 00 00 00", "embarked unit movement").uses(&[Unit::PATH + list::COUNT]),
        Point::keep(0xd42dacusize, "4c 39 a6 c0 00 00 00", "unit in combat").uses(&[Unit::BATTLE]),
        Point::keep(0x11711f4usize, "03 51 28", "selection sort strength").uses(&[Regiment::STRENGTH]),
    ]);
    points
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct UnitSortKey {
    pub regiment_count: u32,
    pub strength_milli: i32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishedMapUnit {
    pub id: MapUnitId,
    pub owner: Tag,
    pub province: ProvinceId,
    pub next_path_province: Option<ProvinceId>,
    pub in_combat: bool,
    pub displayable_battle: Option<ViewBinding>,
    pub displayable_siege: Option<SiegeIdentity>,
    pub stack_slot: u8,
    pub world_pos: [u32; 3],
    pub sort_key: UnitSortKey,
    pub selectable: bool,
    pub embarked: bool,
    pub retreating: bool,
    pub locked: bool,
    pub transport_capacity: u32,
    pub aboard: Box<[MapUnitId]>,
    /// Visibility filtering is intentional. Only capacity limits prevent a full landing.
    pub aboard_complete: bool,
}
impl PublishedMapUnit {
    pub fn siege(&self) -> Option<SiegeIdentity> {
        self.displayable_siege
    }

    /// Preserve the native cargo order for a single atomic submit_batch.
    pub fn unload_orders(&self, destination: ProvinceId, shift: bool) -> impl Iterator<Item = OrderedCommand> + '_ {
        self.aboard.iter().map(move |&army| OrderedCommand::MoveUnits {
            actor: self.owner,
            destination,
            order: UnitMove::Unload { fleet: self.id, army, shift },
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishedMapUnits {
    pub entries: Box<[PublishedMapUnit]>,
    pub complete: bool,
}

impl Default for PublishedMapUnits {
    fn default() -> Self {
        Self { entries: Box::default(), complete: true }
    }
}

#[cfg(test)]
fn capture(m: &Memory, ctx: &game::World, root: PublicationRoot) -> GResult<PublishedMapUnits> {
    Ok(capture_map(m, ctx, root, None)?.units)
}

pub(crate) struct MapValues {
    pub stepped: std::collections::HashSet<usize>,
    pub units: PublishedMapUnits,
    pub arrows: PublishedMovementArrows,
}

pub(crate) fn capture_map(m: &Memory, ctx: &game::World, root: PublicationRoot, dt: Option<f32>) -> GResult<MapValues> {
    let mut stepped = std::collections::HashSet::new();
    let mut places = place::Capture::new(m, dt);
    let displayable = |addr| -> GResult<bool> { Ok(addr != 0 && dt.is_some() && CAN_DISPLAY.call(m, [addr])? as u8 != 0) };
    let mut result = Vec::new();
    let mut complete = true;
    let mut remaining = LIMIT;
    // The world list also contains provinces and trade nodes. Bound its
    // traversal independently of the number of visible units we retain.
    let mut next = m.ptr(ctx.world.addr() + SELECTABLES + list::HEAD)?;
    let mut scanned = 0;
    while next != 0 {
        if result.len() == LIMIT {
            log_once!("publication: reached the limit of {LIMIT} visible map units");
            break;
        }
        if scanned == containers::MOST {
            log_once!("Truncating the selectable list after {} nodes", containers::MOST);
            break;
        }
        scanned += 1;
        let node = next;
        next = m.ptr(node + list::NEXT)?;
        if m.u8(node + list::REMOVED)? != 0 {
            continue;
        }
        let item = m.ptr(node + list::ITEM)?;
        let Some(u) = Unit::from_addr(item) else { continue };
        let Some(id) = movement::identity(m, u)? else { continue };
        let Some(p) = u.location(m)? else { continue };
        let Some(province) = ProvinceId::new(p.id(m)? as u32) else { continue };
        if domain::visibility(m, p, root.viewer.acting_country())? != ProvinceVisibility::Visible {
            continue;
        }
        if u.regiments().len(m, usize::MAX)? > movement::MAX_UNITS {
            complete = false;
            log_once!("publication: skipping a unit with more than {} regiments or ships", movement::MAX_UNITS);
            continue;
        }
        let regiments = containers::pointers(m, u.addr() + Unit::REGIMENTS, movement::MAX_UNITS)?;
        // Reorganization needs the new unit's identity before the first transfer.
        let owner = u.owner(m)?;
        if regiments.is_empty() && Some(owner) != root.viewer.acting_country() {
            continue;
        }
        let embarked = id.kind == MapUnitKind::Army && u.fleet(m)?.is_some();
        let path_count = m.i32(item + Unit::PATH + list::COUNT)?;
        let next_path_province = if path_count > 0 {
            let first = m.ptr(item + Unit::PATH + list::HEAD)?;
            ProvinceId::new(m.u32(first + list::ITEM)?)
        } else {
            None
        };
        let selectable = !regiments.is_empty() && (!embarked || path_count != 0);
        let mut strength_milli = 0i32;
        for r in &regiments {
            strength_milli = strength_milli.wrapping_add(m.i32(*r + Regiment::STRENGTH)?);
        }
        let sort_key = UnitSortKey { regiment_count: regiments.len() as u32, strength_milli };
        let mut aboard = Vec::new();
        let mut aboard_complete = true;
        let mut transport_capacity = 0;
        if id.kind == MapUnitKind::Navy {
            let transport = movement::inspect_transport(m, u, |id, army| {
                let Some(location) = army.location(m)? else { return Ok(()) };
                if location != p && domain::visibility(m, location, root.viewer.acting_country())? != ProvinceVisibility::Visible {
                    return Ok(());
                }
                if remaining == 0 {
                    aboard_complete = false;
                    log_once!("publication: reached the limit of {LIMIT} visible cargo armies");
                } else {
                    aboard.push(id);
                    remaining -= 1;
                }
                Ok(())
            })?;
            transport_capacity = transport.room;
            aboard_complete &= transport.complete;
        }
        let battle = u.battle(m)?.map_or(0, |v| v.addr());
        let siege = u.siege(m)?.map_or(0, |v| v.addr());
        let position = places.advance(u, id, province, owner == root.viewer.seen_as())?;
        if dt.is_some() {
            stepped.insert(item);
        }
        result.push(PublishedMapUnit {
            id,
            province,
            owner,
            next_path_province,
            in_combat: battle != 0,
            displayable_battle: if displayable(battle)? { ViewBinding::from_binding(battle) } else { None },
            displayable_siege: if displayable(siege)? { SiegeIdentity::from_native(siege) } else { None },
            stack_slot: position.slot,
            world_pos: position.words,
            sort_key,
            selectable,
            embarked,
            retreating: movement::retreating(m, u)?,
            locked: movement::locked(m, u)?,
            transport_capacity,
            aboard: aboard.into_boxed_slice(),
            aboard_complete,
        });
    }
    complete &= result.len() < LIMIT && scanned < containers::MOST;
    Ok(MapValues { stepped, units: PublishedMapUnits { entries: result.into_boxed_slice(), complete }, arrows: places.finish() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::{campaign::classes, Province},
        test_image::{Image, Object},
    };
    use game::{player::Player, CountryTable, NativeWorld};

    fn capture_units(image: &Image, units: Vec<Object>) -> PublishedMapUnits {
        capture_for(image, units, Player::Observes { own: Tag(0), in_view: None })
    }

    fn capture_for(image: &Image, units: Vec<Object>, player: Player) -> PublishedMapUnits {
        extern "C" fn unlocked(_: usize) -> usize {
            0
        }
        let m = image.memory();
        image.u64(classes::ARMY + Unit::LOCKED_IN_MOVE_SLOT, unlocked as *const () as usize as u64);
        image.u64(classes::FLEET + Unit::LOCKED_IN_MOVE_SLOT, unlocked as *const () as usize as u64);
        let world = Object::new(0x2200).list(SELECTABLES, units.into_iter().map(|unit| (unit, false)).collect());
        let ctx = game::World { world: NativeWorld::from_addr(world.at()).unwrap(), countries: CountryTable::from_addr(world.at()).unwrap(), date: 0, player };
        let root = PublicationRoot {
            session: SessionId::FIRST,
            incarnation: WorldIncarnation::new(1),
            viewer: Viewer::from_player(ctx.player),
            viewer_serial: ViewerSerial::new(1),
            revision: Revision::new(1),
        };
        capture(m, &ctx, root).unwrap()
    }

    fn unit(image: &Image, class: usize, id: u64) -> Object {
        Object::new(0x300).u64(0, image.memory().at(class) as u64).u64(Unit::ID, id).points_to(Unit::LOCATION, Object::new(Province::SIZE).i32(Province::ID, 7))
    }

    #[test]
    fn selection_uses_only_the_world_path_and_combat_state() {
        let image = Image::new();
        let first = Object::new(list::NODE_SIZE).i32(list::ITEM, 12);
        let regiment = Object::new(0x80).i32(Regiment::STRENGTH, 900);
        let army = |id| unit(&image, classes::ARMY, id).vector(Unit::REGIMENTS, &[regiment.at() as u64]).u64(Unit::FLEET, 1);
        let moving = army(1).u64(Unit::PATH, first.at() as u64).i32(Unit::PATH + list::COUNT, 1).u64(Unit::BATTLE, 1).u8(Unit::RETREATING + 1, 1);
        let PublishedMapUnits { entries: units, complete } = capture_units(&image, vec![moving, army(2), army(3).u64(Unit::FLEET, 0)]);
        assert!(complete);
        assert_eq!(units.len(), 3);
        assert_eq!(units[0].sort_key, UnitSortKey { regiment_count: 1, strength_milli: 900 });
        assert_eq!(units[0].next_path_province, ProvinceId::new(12));
        assert!(units[0].selectable && units[0].in_combat && units[0].retreating);
        assert!(!units[1].selectable && units[1].embarked && !units[1].in_combat);
        assert_eq!(units[1].next_path_province, None);
        assert!(units[2].selectable && !units[2].embarked);
    }

    #[test]
    fn non_unit_selectables_do_not_count_toward_the_publication_limit() {
        let image = Image::new();
        let regiment = Object::new(0x80);
        let mut items: Vec<_> = (0..=LIMIT).map(|_| Object::new(8)).collect();
        items.push(unit(&image, classes::ARMY, 42).vector(Unit::REGIMENTS, &[regiment.at() as u64]));
        let PublishedMapUnits { entries: published, complete } = capture_units(&image, items);
        assert!(complete);
        assert_eq!(published.len(), 1);
        assert_eq!(published[0].id.id, 42);
    }

    #[test]
    fn skipping_a_visible_oversized_army_marks_the_list_incomplete() {
        let image = Image::new();
        let army = unit(&image, classes::ARMY, 1).vector(Unit::REGIMENTS, &vec![1; movement::MAX_UNITS + 1]);
        let published = capture_units(&image, vec![army]);
        assert!(published.entries.is_empty());
        assert!(!published.complete);
    }

    #[test]
    fn visible_units_stop_at_the_publication_limit() {
        let image = Image::new();
        let province = Object::new(Province::SIZE).i32(Province::ID, 7);
        let regiment = Object::new(0x80);
        let m = image.memory();
        let units = (1..=LIMIT + 1)
            .map(|id| {
                Object::new(0x300)
                    .u64(0, m.at(classes::ARMY) as u64)
                    .u64(Unit::ID, id as u64)
                    .u64(Unit::LOCATION, province.at() as u64)
                    .vector(Unit::REGIMENTS, &[regiment.at() as u64])
            })
            .collect();
        let PublishedMapUnits { entries: published, complete } = capture_units(&image, units);
        assert!(!complete);
        assert_eq!(published.len(), LIMIT);
        assert_eq!(published.last().unwrap().id.id, LIMIT as u64);
    }

    #[test]
    fn only_visible_cargo_uses_the_last_place_but_every_army_occupies_room() {
        extern "C" fn capacity(_: usize) -> usize {
            5
        }
        let image = Image::new();
        image.function(movement::SHIP_ROOM.rva(), capacity as *const ());
        let m = image.memory();
        let ship = Object::new(0x80);
        let fleet = |id| unit(&image, classes::FLEET, id).vector(Unit::REGIMENTS, &[ship.at() as u64]);
        let army = |id, fleet: &Object| {
            Object::new(0x300)
                .u64(0, m.at(classes::ARMY) as u64)
                .u64(Unit::ID, id)
                .u64(Unit::LOCATION, m.u64(fleet.at() + Unit::LOCATION).unwrap())
                .u64(Unit::FLEET, fleet.at() as u64)
                .vector(Unit::REGIMENTS, &[1])
        };
        let first = fleet(1);
        let cargo = (1..LIMIT).map(|id| (army(id as u64, &first), false)).collect();
        let first = first.list(Unit::ABOARD, cargo);
        let second = fleet(2);
        let hidden = Object::new(Province::SIZE).i32(Province::ID, 8).u8(Province::FOGGED, Province::FOGGED_BIT).u8(Province::HIDDEN, Province::HIDDEN_BIT);
        let cargo = vec![(army(20000, &second).points_to(Unit::LOCATION, hidden), false), (army(20001, &second), false), (army(20002, &second), false)];
        let PublishedMapUnits { entries: published, complete } =
            capture_for(&image, vec![first, second.list(Unit::ABOARD, cargo)], Player::Plays(Tag(0x0100_0001_0041_5246)));
        assert!(complete);
        assert!(published[0].aboard_complete);
        assert!(!published[1].aboard_complete);
        assert_eq!(published[0].aboard.len(), LIMIT - 1);
        assert_eq!(&*published[1].aboard, &[MapUnitId { kind: MapUnitKind::Army, id: 20001 }]);
        assert_eq!(published[1].transport_capacity, 2);
    }

    #[test]
    fn only_the_acting_country_sees_its_empty_units_for_reorganization() {
        extern "C" fn no_room(_: usize) -> usize {
            0
        }
        let image = Image::new();
        image.function(movement::SHIP_ROOM.rva(), no_room as *const ());
        let actor = Tag(0x0100_0001_0041_5246);
        let foreign = Tag(0x0100_0002_0047_4e45);
        for class in [classes::ARMY, classes::FLEET] {
            let own = unit(&image, class, 1).u64(Unit::OWNER, actor.0);
            let other = unit(&image, class, 2).u64(Unit::OWNER, foreign.0);
            let published = capture_for(&image, vec![own, other], Player::Plays(actor));
            assert!(published.complete);
            assert_eq!(published.entries.len(), 1);
            let empty = &published.entries[0];
            assert_eq!(empty.id.id, 1);
            assert_eq!(empty.sort_key.regiment_count, 0);
            assert!(!empty.selectable);
            assert!(capture_units(&image, vec![unit(&image, class, 1).u64(Unit::OWNER, actor.0)]).entries.is_empty());
        }
    }

    #[test]
    fn selected_units_stay_published_while_removed_nodes_and_empty_units_are_absent() {
        let image = Image::new();
        let m = image.memory();
        let regiment = Object::new(0x80);
        extern "C" fn no_room(_: usize) -> usize {
            0
        }
        image.function(movement::SHIP_ROOM.rva(), no_room as *const ());
        for class in [classes::ARMY, classes::FLEET] {
            let selected = unit(&image, class, 1).vector(Unit::REGIMENTS, &[regiment.at() as u64]).u8(Unit::SELECTED, 1);
            let removed_node = unit(&image, class, 2).vector(Unit::REGIMENTS, &[regiment.at() as u64]);
            let empty = unit(&image, class, 3);
            extern "C" fn unlocked(_: usize) -> usize {
                0
            }
            image.u64(classes::ARMY + Unit::LOCKED_IN_MOVE_SLOT, unlocked as *const () as usize as u64);
            image.u64(classes::FLEET + Unit::LOCKED_IN_MOVE_SLOT, unlocked as *const () as usize as u64);
            let world = Object::new(0x2200).list(SELECTABLES, vec![(selected, false), (removed_node, true), (empty, false)]);
            let ctx = game::World {
                world: NativeWorld::from_addr(world.at()).unwrap(),
                countries: CountryTable::from_addr(world.at()).unwrap(),
                date: 0,
                player: Player::Observes { own: Tag(0), in_view: None },
            };
            let root = PublicationRoot {
                session: SessionId::FIRST,
                incarnation: WorldIncarnation::new(1),
                viewer: Viewer::from_player(ctx.player),
                viewer_serial: ViewerSerial::new(1),
                revision: Revision::new(1),
            };
            let PublishedMapUnits { entries: published, complete } = capture(m, &ctx, root).unwrap();
            assert!(complete);
            assert_eq!(published.len(), 1);
            assert_eq!(published[0].id.id, 1);
        }
    }

    #[test]
    fn oversized_cargo_still_occupies_room_without_preventing_fleet_publication() {
        extern "C" fn capacity(_: usize) -> usize {
            movement::MAX_UNITS + 2
        }
        let image = Image::new();
        image.function(movement::SHIP_ROOM.rva(), capacity as *const ());
        let ship = Object::new(0x80);
        let fleet = unit(&image, classes::FLEET, 1).vector(Unit::REGIMENTS, &[ship.at() as u64]);
        let army = unit(&image, classes::ARMY, 2).u64(Unit::FLEET, fleet.at() as u64).vector(Unit::REGIMENTS, &vec![1; movement::MAX_UNITS + 1]);
        let published = capture_units(&image, vec![fleet.list(Unit::ABOARD, vec![(army, false)])]).entries;
        assert!(!published[0].aboard_complete);
        assert_eq!(published[0].transport_capacity, 1);
        assert!(published[0].aboard.is_empty());
    }

    #[test]
    fn overlong_cargo_list_publishes_the_fleet_without_promising_free_room() {
        extern "C" fn capacity(_: usize) -> usize {
            2
        }
        let image = Image::new();
        image.function(movement::SHIP_ROOM.rva(), capacity as *const ());
        let ship = Object::new(0x80);
        let nodes = Object::new((movement::MAX_UNITS + 1) * list::NODE_SIZE);
        for i in 0..movement::MAX_UNITS {
            nodes.set(i * list::NODE_SIZE + list::NEXT, &(nodes.at() + (i + 1) * list::NODE_SIZE).to_le_bytes());
        }
        let fleet = unit(&image, classes::FLEET, 1).vector(Unit::REGIMENTS, &[ship.at() as u64]).u64(Unit::ABOARD + list::HEAD, nodes.at() as u64);
        let published = capture_units(&image, vec![fleet]).entries;
        assert!(!published[0].aboard_complete);
        assert_eq!(published[0].transport_capacity, 0);
    }

    #[test]
    fn only_live_armies_linked_to_this_fleet_occupy_room_and_receive_unload_orders() {
        extern "C" fn capacity(_: usize) -> usize {
            5
        }
        let image = Image::new();
        image.function(movement::SHIP_ROOM.rva(), capacity as *const ());
        let ship = Object::new(0x80);
        let fleet = unit(&image, classes::FLEET, 1).vector(Unit::REGIMENTS, &[ship.at() as u64]);
        let at = fleet.at();
        let army = |id| unit(&image, classes::ARMY, id).u64(Unit::FLEET, at as u64);
        let hidden = Object::new(Province::SIZE).i32(Province::ID, 8).u8(Province::FOGGED, Province::FOGGED_BIT).u8(Province::HIDDEN, Province::HIDDEN_BIT);
        let cargo = vec![
            (army(7).vector(Unit::REGIMENTS, &[1]).points_to(Unit::LOCATION, hidden), false),
            (army(2).vector(Unit::REGIMENTS, &[1, 2]), false),
            (army(3).vector(Unit::REGIMENTS, &[1]), true),
            (army(4).vector(Unit::REGIMENTS, &[1]).u64(Unit::FLEET, 0), false),
            (army(5), false),
            (unit(&image, classes::FLEET, 6).vector(Unit::REGIMENTS, &[1]).u64(Unit::FLEET, at as u64), false),
        ];
        let fleet = fleet.list(Unit::ABOARD, cargo);
        // Hidden cargo still occupies room but cannot be selected for landing.
        assert_eq!(movement::transport_room(image.memory(), Unit::from_addr(at).unwrap()).unwrap(), 2);
        let units = capture_for(&image, vec![fleet], Player::Plays(Tag(0x0100_0001_0041_5246))).entries;
        assert!(units[0].aboard_complete);
        assert_eq!(units[0].transport_capacity, 2);
        assert_eq!(&*units[0].aboard, &[MapUnitId { kind: MapUnitKind::Army, id: 2 }]);
        assert_eq!(units[0].unload_orders(ProvinceId::new(7).unwrap(), false).count(), 1);
    }
}
