//! World-owned reads for the shared exploration and regional mission window.
use super::*;
use crate::{
    economy::{localized, Value},
    modifiers, ProvinceArray,
};

const REGION_AREAS: usize = 0x80;
const AREA_PROVINCES: usize = 0x88;
const CONTINENT_NAME: usize = 0x48;
const LAND_FILTER: usize = 0x10c0f10;
static FIND_LAND: CheckedCall<2> = CheckedCall::direct(0x10c2260, "e8 eb 60 aa ff", "Nearest land for an exploration tooltip");
static CIRCUMNAVIGATE: CheckedCall<2> = CheckedCall::direct(0x10c21f3, "e8 b8 1d 32 ff", "Circumnavigation eligibility and explanation");

pub(super) fn points() -> Vec<Point> {
    vec![
        FIND_LAND.point(),
        CIRCUMNAVIGATE.point(),
        Point::keep(0x10c19c8, "ba e3 00 00 00", "May explore status").uses(&[native_leaders::MAY_EXPLORE]),
        Point::keep(0x10c2234, "48 8b 88 80 00 00 00 48 8b 80 88 00 00 00", "Areas in an exploration region").uses(&[REGION_AREAS, REGION_AREAS + 8]),
        Point::keep(0x10c2250, "48 8b 88 88 00 00 00 48 8d 15 b2 ec ff ff 8b 09", "First province and land filter").uses(&[AREA_PROVINCES, LAND_FILTER]),
        Point::keep(0x91dd2e, "4c 8b 99 90 00 00 00", "End of the area province list").uses(&[AREA_PROVINCES + 8]),
        Point::keep(
            LAND_FILTER,
            "83 79 20 00 7e 1c 48 8b 41 28 80 b8 29 02 00 00 00 7d 0f f6 80 28 02 00 00 08 74 06 b8 01 00 00 00 c3 33 c0 c3",
            "Exploration land predicate",
        ),
        Point::keep(0x10c227d, "4c 8b 8a 60 05 00 00 4d 85 c9 74 32 49 83 c1 48", "Exploration continent name").uses(&[Province::CONTINENT, CONTINENT_NAME]),
        Point::keep(0x10c07aa, "c7 43 44 e3 33 00 00", "Naval region order").uses(&[0x33e3]),
        Point::keep(0x10c2884, "c6 42 68 36", "Exploration order reason").uses(&[54]),
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionDialog {
    pub title: GameText,
    pub may_explore: Option<bool>,
    pub status_tip: GameText,
    pub rows: Box<[MissionRegion]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionRegion {
    pub kind: Mission,
    pub index: i32,
    pub location: GameText,
    pub tip: GameText,
    pub command: Option<Command>,
}

impl MissionDialog {
    pub(in crate::domain::units) fn bytes(&self) -> usize {
        size_of_val(self)
            + self.title.byte_len()
            + self.status_tip.byte_len()
            + size_of_val(&*self.rows)
            + self
                .rows
                .iter()
                .map(|row| row.location.byte_len() + row.tip.byte_len() + row.command.as_ref().map_or(0, |c| size_of_val(&*c.targets) + c.written.byte_len()))
                .sum::<usize>()
    }
}

impl Mission {
    pub fn exploration_type(self) -> Option<i32> {
        match self {
            Circumnavigate => Some(4),
            Coast => Some(3),
            Explore => Some(2),
            _ => None,
        }
    }
}

// The first area supplies the starting province, not necessarily the
// continent. The game's breadth-first search follows map adjacency order.
fn continent_tip(m: &Memory, provinces: ProvinceArray, region: usize) -> GResult<GameText> {
    let areas = m.ptr(region + REGION_AREAS)?;
    if areas == 0 || areas == m.ptr(region + REGION_AREAS + 8)? {
        return Ok(GameText::empty());
    }
    let area = m.ptr(areas)?;
    if area == 0 {
        return Ok(GameText::empty());
    }
    let members = m.ptr(area + AREA_PROVINCES)?;
    if members == 0 || members == m.ptr(area + AREA_PROVINCES + 8)? {
        return Ok(GameText::empty());
    }
    let start = m.u32(members)? as usize;
    if start >= provinces.count {
        return Ok(GameText::empty());
    }
    let land = FIND_LAND.target().call(m, [start, m.at(LAND_FILTER)])? as u32;
    let Some(province) = provinces.get(land as usize) else { return Ok(GameText::empty()) };
    let continent = province.continent(m)?;
    if continent == 0 {
        return Ok(GameText::empty());
    }
    let name = game_string::read(m, continent + CONTINENT_NAME)?;
    localized(m, c"EXPLORES_IN_CONTINENT", [(c"CONTINENT", Value::Text(&name))])
}

fn command(m: &Memory, id: MapUnitId, start: i32, kind: Mission, index: i32) -> GResult<Command> {
    let written = if let Some(mode) = kind.exploration_type() {
        write(&token(m, 0x3156)?, Block::new().id("unit", id.id).word(&token(m, 0x2dbe)?, mode).word(&token(m, 0x2843)?, index).word("reason", 54))
    } else {
        let Some(mode @ 7..=9) = kind.fleet_type() else { return Err("invalid region mission".to_string().into()) };
        write("naval_region_mission", Block::new().word("type", mode).id("unit", id.id).word("region", index))
    };
    Ok(Command {
        created: None,
        transfer: Box::default(),
        targets: Box::new([id]),
        previous: start as u64,
        action: Action::Target(kind, index),
        areas: Box::default(),
        written: text(written.into_bytes())?,
    })
}

struct Targets {
    start: i32,
    regions: Vec<usize>,
    choices: Vec<(Mission, i32)>,
}

fn targets(m: &Memory, country: Country, unit: Unit, id: MapUnitId, mode: Mission) -> GResult<Option<Targets>> {
    if id.kind != MapUnitKind::Navy || !mode.selects_region() || unit.battle(m)?.is_some() || movement::retreating(m, unit)? || unit.mothballed(m)? {
        return Ok(None);
    }
    let Some(location) = unit.location(m)? else { return Ok(None) };
    let Some(map) = Map::current(m)? else { return Ok(None) };
    if !mode.available(m, unit)? {
        return Ok(None);
    }
    let regions = containers::pointers(m, map.addr() + 0x4f0, 4096)?;
    let mut choices = destinations(m, unit, country, mode)?;
    choices.retain(|&(_, i)| regions.get(i as usize).is_some_and(|&region| region != 0));
    Ok(Some(Targets { start: location.id(m)?, regions, choices }))
}

pub(in crate::domain::units) fn recheck(m: &Memory, country: Country, unit: Unit, id: MapUnitId, kind: Mission, index: i32) -> Option<Command> {
    let mode = if kind.exploration_type().is_some() { Explore } else { kind };
    let targets = targets(m, country, unit, id, mode).ok()??;
    if kind == Circumnavigate {
        if index != 0 || CIRCUMNAVIGATE.target().call(m, [country.addr(), 0]).ok()? as u8 == 0 {
            return None;
        }
    } else if !targets.choices.contains(&(kind, index)) {
        return None;
    }
    command(m, id, targets.start, kind, index).ok()
}

pub(in crate::domain::units) fn capture(
    m: &Memory,
    ctx: &World,
    country: Country,
    unit: Unit,
    id: MapUnitId,
    mode: Mission,
) -> GResult<Option<Box<MissionDialog>>> {
    let Some(targets) = targets(m, country, unit, id, mode)? else { return Ok(None) };
    let mut rows = Vec::with_capacity(targets.choices.len() + 1);
    let mut status_tip = GameText::empty();
    let mut may_explore = None;
    let mut provinces = None;
    let title = if mode == Explore {
        let can = modifiers::has(m, country.addr(), native_leaders::MAY_EXPLORE)?;
        let name = tooltips::localized(m, c"quest_for_the_new_world")?;
        status_tip = localized(m, if can { c"HAS_MAY_EXPLORE" } else { c"HAS_NOT_MAY_EXPLORE" }, [(c"NAME", Value::Text(&name))])?;
        may_explore = Some(can);
        provinces = Some(crate::province_array(m, ctx.world)?);
        let (allowed, reason) = game_string::written(m, |out| CIRCUMNAVIGATE.target().call(m, [country.addr(), out]))?;
        rows.push(MissionRegion {
            kind: Circumnavigate,
            index: 0,
            location: text(tooltips::localized(m, c"EXPLORE_MISSION_CIRCUMNAVIGATE_TITLE")?)?,
            tip: trim(m, &reason)?,
            command: (allowed as u8 != 0).then(|| command(m, id, targets.start, Circumnavigate, 0)).transpose()?,
        });
        c"SELECT_EXPLORE_MISSION"
    } else {
        c"SELECT_REGION_MISSION"
    };
    for (kind, index) in targets.choices {
        let region = targets.regions[index as usize];
        let name = game_string::read(m, region + 0x30)?;
        let mut tip = GameText::empty();
        let location = if let Some(provinces) = provinces {
            tip = continent_tip(m, provinces, region)?;
            let key = if kind == Coast { c"EXPLORE_MISSON_COAST" } else { c"EXPLORE_MISSON_SEA" };
            localized(m, key, [(c"WHERE", Value::Text(&name))])?
        } else {
            text(name)?
        };
        rows.push(MissionRegion { kind, index, location, tip, command: Some(command(m, id, targets.start, kind, index)?) });
    }
    Ok(Some(Box::new(MissionDialog { title: text(tooltips::localized(m, title)?)?, may_explore, status_tip, rows: rows.into() })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{TOKENS_LAST, TOKENS_READY, TOKEN_NAMES};
    use eu4_harmony_core_native::{
        objects::campaign::globals,
        test_image::{Image, Object},
    };
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    const FLEET: MapUnitId = MapUnitId { kind: MapUnitKind::Navy, id: (210 << 32) | 54 };

    #[test]
    fn regional_orders_keep_the_fleet_location_and_mission() {
        let m = Memory { base: 0 };
        for (kind, mode) in [(Hunt, 7), (Blockade, 8), (Intercept, 9)] {
            let order = command(&m, FLEET, 42, kind, 47).unwrap();
            assert!(order.matches_fleet_picker(&[FLEET], Some(kind)));
            assert!(!order.matches_fleet_picker(&[FLEET], Some(Explore)));
            assert!(!order.matches_fleet_picker(&[MapUnitId { id: 99, ..FLEET }], Some(kind)));
            assert_eq!(order.written.as_bytes(), format!("naval_region_mission={{ type={mode} unit={{ id=210 type=54 }} region=47 }}").as_bytes());
            assert_ne!(order, command(&m, FLEET, 43, kind, 47).unwrap());
            assert_ne!(order, command(&m, FLEET, 42, kind, 48).unwrap());
        }
        assert!(command(&m, FLEET, 42, Trade, 47).is_err());
    }

    #[test]
    fn exploration_keeps_both_lists_in_order_and_rechecks_the_exact_target() {
        static FREED: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn release(_: usize, _: usize) -> usize {
            FREED.fetch_add(1, Relaxed);
            0
        }
        extern "C" fn eligible(mode: usize, _: usize, _: usize) -> usize {
            usize::from(mode == 5)
        }
        extern "C" fn around(country: usize, _: usize) -> usize {
            usize::from((Memory { base: 0 }).u8(country) == Ok(1))
        }
        extern "C" fn explore(_: usize, _: usize, coast: usize, sea: usize) -> usize {
            static COAST: [i32; 2] = [2, 1];
            static SEA: [i32; 1] = [2];
            let m = Memory { base: 0 };
            for (out, slice) in [(coast, COAST.as_slice()), (sea, SEA.as_slice())] {
                let range = slice.as_ptr_range();
                let _ = m.write(out, &(range.start as usize).to_le_bytes());
                for offset in [8, 16] {
                    let _ = m.write(out + offset, &(range.end as usize).to_le_bytes());
                }
            }
            0
        }
        let names = Object::new(0x3157 * game_string::OBJECT)
            .string(0x3156 * game_string::OBJECT, "explore")
            .string(0x2dbe * game_string::OBJECT, "explore_type")
            .string(0x2843 * game_string::OBJECT, "region_index");
        let region = Object::new(8);
        let map = Object::new(0x508).vector(0x4f0, &[0, region.at() as u64, region.at() as u64]);
        let image = Image::new();
        image
            .u64(globals::MAP, map.at() as u64)
            .i32(TOKENS_LAST, 0x3156)
            .i32(TOKENS_READY, 1)
            .u64(TOKEN_NAMES, names.at() as u64)
            .function(EXPLORE.target().rva(), explore as *const ())
            .function(controls::AVAILABLE.target().rva(), eligible as *const ())
            .function(CIRCUMNAVIGATE.target().rva(), around as *const ())
            .function(game_heap::DELETE.rva(), release as *const ());
        let m = image.memory();
        let owner = Object::new(8);
        let country = Country::from_addr(owner.at()).unwrap();
        let vessel = Object::new(Unit::MOTHBALLED + 1)
            .points_to(Unit::TASK, Object::new(8))
            .points_to(Unit::LOCATION, Object::new(Province::ID + 4).i32(Province::ID, 17));
        let fleet = Unit::from_addr(vessel.at()).unwrap();
        assert_eq!(destinations(m, fleet, country, Explore).unwrap(), [(Coast, 2), (Coast, 1), (Explore, 2)]);
        assert_eq!(FREED.load(Relaxed), 2);
        let check = |kind, index| recheck(m, country, fleet, FLEET, kind, index);
        assert!(check(Circumnavigate, 0).is_none());
        owner.set(0, &[1]);
        assert!(check(Circumnavigate, 1).is_none());
        assert!(check(Explore, 1).is_none());
        for (kind, index, mode) in [(Circumnavigate, 0, 4), (Coast, 2, 3), (Explore, 2, 2)] {
            let order = check(kind, index).unwrap();
            assert!(order.matches_fleet_picker(&[FLEET], Some(Explore)));
            assert!(!order.matches_fleet_picker(&[FLEET], None));
            assert_eq!(
                order.written.as_bytes(),
                format!("explore={{ unit={{ id=210 type=54 }} explore_type={mode} region_index={index} reason=54 }}").as_bytes()
            );
        }
        vessel.set(Unit::MOTHBALLED, &[1]);
        assert!(check(Coast, 2).is_none());
    }
}
