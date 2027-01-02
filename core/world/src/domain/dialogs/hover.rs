use super::*;
use crate::domain::{self, MapUnitId, MapUnitKind, ProvinceId, ProvinceVisibility};
pub use eu4_harmony_core_domain::dialogs::hover::{Hover, MapTarget, Modifiers};
use eu4_harmony_core_native::{
    objects::{Adjacency, Province, ProvinceGeometry, RebelFactionType, RouteOptions, Terrain, Unit},
    points::GameFunction,
};
pub(in crate::domain) mod topbar;

const UNIT_STACK_TOOLTIP: GameFunction<2> = GameFunction::at(0xd47780);
const REBEL_NAME: GameFunction<2> = GameFunction::at(0xa91150);
const FORT_ZONE_TOOLTIP: GameFunction<2> = GameFunction::at(0x9deb40);
const ARRIVAL_DATE: GameFunction<4> = GameFunction::at(0xd51470);
pub(in crate::domain) const FORMAT_DATE: GameFunction<3> = GameFunction::at(0x6e5830);
const PROVINCE_UNIT_WEIGHT: GameFunction<3> = GameFunction::at(0xd4dfe0);
const UNIT_SELF_WEIGHT: GameFunction<2> = GameFunction::at(0xd46d50);
const LEADER_REDUCES_WEIGHT: GameFunction<1> = GameFunction::at(0xd40780);
const ADJACENT_DISCOVERED: GameFunction<2> = GameFunction::at(0x3f51b0);
static CAN_EXPLORE: domain::CheckedCall<2> = domain::CheckedCall::direct(0x9df455, "e8 76 ab 37 00", "Selected fleet may explore Terra Incognita");
static EXPLORE_TARGETS: domain::CheckedCall<4> = domain::CheckedCall::direct(0x10c1bed, "e8 6e 60 86 ff", "Exploration targets for Terra Incognita hover");
const SELECTABLE: usize = 0x10;
const REBEL_CONTROLLER: usize = 0x128;
const REBEL_DISPLAY: usize = eu4_harmony_core_native::objects::RebelFaction::DISPLAY;
const CONTACTS: usize = 0x38;
const CONTACT_COUNT: usize = 0x14;
const PORT_SEA_ZONE: usize = 0x28;
const COUNTRY_CORES: usize = 0x1378;
const TERRA_PLAYER_ACTIVE: usize = 0x7484;
const GEOMETRY_AREA: usize = 0x40;
const AREA_REGION: usize = 0x18;
const REGION_NAME: usize = 0x30;
const REGION_INDEX: usize = 0x7c;
const COASTAL_SEA: u8 = 0x80;
const TECH_GROUP_KEY: usize = 0x10;
const TECH_GROUP_DISPLAY_NAME: usize = 0x40;

pub(super) fn points() -> Vec<Point> {
    let mut points = topbar::points();
    points.extend([
        Point::keep(0xb81d8b, "33 d2 e8 2e 8f 29 00", "default shield marks only the country"),
        Point::keep(0x13626e2, "b2 01 49 8b 0f e8 d4 85 ab ff", "core and claim shields include cores"),
        Point::keep(0xe1ad02, "83 bb 44 13 00 00 00 75 06 80 7b 26 07 75 40", "country ownership and tag kind for highlights")
            .uses(const { &[Country::OWNED_COUNT, Country::TAG + 6, 7] }),
        Point::keep(0xe1ad56, "48 8b 83 78 13 00 00", "country core list for shield highlights").uses(&[COUNTRY_CORES]),
        Point::keep(0xe1ad7a, "4c 63 08", "core province number at the start of a node"),
        Point::keep(0xe1adb8, "48 8b 40 10", "next core province").uses(&[eu4_harmony_core_native::objects::list::NEXT]),
        Point::keep(UNIT_STACK_TOOLTIP, "48 8b c4 48 89 58 18 48 89 50 10 48 89 48 08 55", "Map unit stack tooltip"),
        Point::keep(REBEL_NAME, "40 53 48 83 ec 50 48 8b da 33 c0 89 44 24 20 48", "Rebel type name tooltip"),
        Point::keep(FORT_ZONE_TOOLTIP, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55", "Province fort and zone of control tooltip"),
        Point::keep(ARRIVAL_DATE, "48 89 5c 24 08 48 89 6c 24 10 56 57 41 56 48 83", "Unit arrival date in a province"),
        Point::keep(FORMAT_DATE, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 48", "Format a game date"),
        Point::keep(PROVINCE_UNIT_WEIGHT, "48 89 54 24 10 53 41 54 41 55 48 83 ec 40 80 b9", "Friendly unit weight in a province"),
        Point::keep(UNIT_SELF_WEIGHT, "c7 02 00 00 00 00 4c 8b ca 48 8b 41 30 4c 8b c1", "Unit regiment weight"),
        Point::keep(LEADER_REDUCES_WEIGHT, "48 8b 89 d8 00 00 00 48 8b 01 48 ff 60 50", "Leader maneuver reduces unit weight"),
        Point::keep(0x9e2132, "41 8b 46 20 39 41 28", "Port sea zone province ID").uses(&[Province::ID, PORT_SEA_ZONE]),
        Point::keep(0xb81f08, "48 8b 53 10 48 8b 43 18", "Shield rebel type vector").uses(&[0x10, 0x18]),
        Point::keep(0xb81f4d, "48 8d 53 18", "Rebel description key").uses(&[RebelFactionType::KEY]),
        Point::keep(0xb81e29, "48 8b 48 38 83 7c d1 14 00", "Shield diplomatic contact count").uses(&[CONTACTS, CONTACT_COUNT]),
        Point::keep(0x81f1f8, "48 8d 4b 10", "Province selectable base").uses(&[SELECTABLE]),
        Point::keep(0x9e09e6, "49 8b 84 24 28 01 00 00", "Rebel controller from province selectable").uses(&[REBEL_CONTROLLER]),
        Point::keep(0x9e0a14, "48 83 e8 80", "Rebel controller display name").uses(const { &[REBEL_DISPLAY.wrapping_neg()] }),
        Point::keep(0x9e1ac6, "4c 8b 48 30 49 83 c1 18", "Province terrain display name").uses(&[ProvinceGeometry::TERRAIN_TYPE, Terrain::DISPLAY_NAME]),
        Point::keep(0x9dfe54, "80 3d 09 01 96 01 00", "El Dorado Terra Incognita hint switch").uses(&[domain::foreign::EL_DORADO]),
        Point::keep(0x9dff2f, "80 b9 84 74 00 00 00", "Active player guard for Terra Incognita hints").uses(&[TERRA_PLAYER_ACTIVE]),
        Point::keep(0x9dff40, "0f b6 90 28 02 00 00 0f b6 c2 c0 e8 03 f6 d0 24 01 74 1d f6 c2 10", "Sea province check for Terra Incognita exploration hints")
            .uses(&[ProvinceGeometry::TERRAIN, ProvinceGeometry::LAKE as usize]),
        Point::keep(0x9dff81, "f6 80 29 02 00 00 08", "Wasteland override for Terra Incognita hint")
            .uses(&[ProvinceGeometry::CLIMATE, ProvinceGeometry::IMPASSABLE as usize]),
        Point::keep(ADJACENT_DISCOVERED, "40 57 48 8b 52 28 33 c0 48 8b ba 68 01 00 00", "Terra Incognita borders a discovered province"),
        CAN_EXPLORE.point(),
        EXPLORE_TARGETS.point(),
        Point::keep(0x9df431, "48 8b 8f d8 00 00 00 8b 51 40", "Selected fleet leader kind for exploration hints")
            .uses(&[Unit::LEADER, eu4_harmony_core_native::objects::Leader::KIND]),
        Point::keep(0x9df4c8, "80 b9 28 02 00 00 00", "Open-sea check for Quest for the New World hint").uses(&[ProvinceGeometry::TERRAIN]),
        Point::keep(0x9df4e5, "ba e3 00 00 00", "Quest for the New World modifier check in Terra Incognita hover")
            .uses(&[domain::internal::leaders::MAY_EXPLORE]),
        Point::keep(0x9df659, "48 8b 40 28 48 8b 48 40 48 85 c9 74 06 48 8b 41 18 eb 03 49 8b c5 8b 48 7c", "Province sea region index for exploration range")
            .uses(&[Province::GEOMETRY, GEOMETRY_AREA, AREA_REGION, REGION_INDEX]),
        Point::keep(0x9df9f3, "4d 8d 4d 30", "Sea region display name for exploration hint").uses(&[REGION_NAME]),
        Point::keep(0x32bd20, "48 8b 81 48 24 00 00 c3", "Country technology group getter").uses(&[Country::TECH_GROUP]),
        Point::keep(0xb7f636, "e8 e5 c6 7a ff 48 8b 08 4c 8b 41 40", "Technology tab tooltip queries technology group display name")
            .uses(&[TECH_GROUP_DISPLAY_NAME]),
        Point::keep(0x84f019, "48 8d 51 10 48 83 7a 18 10", "Technology group display name reads group key").uses(&[TECH_GROUP_KEY]),
        Point::keep(0x363860, "48 8d 81 18 1a 00 00 c3", "Country subject tags vector getter").uses(&[Country::SUBJECTS]),
        Point::keep(0xb7f719, "e8 42 41 7e ff 48 8b c8 e8 1a f4 50 ff 48 85 c0 75 3a", "Subjects tab delayed tooltip when country has no subjects"),
        Point::keep(0x37be90, "4c 8b 81 b8 21 00 00 48 b8 0d c3 30 0c c3 30 0c c3 4c 2b 81 b0 21 00 00", "Country active estates non-empty predicate")
            .uses(&[Country::ESTATES, Country::ESTATES + 8]),
        Point::keep(0xb7f7b3, "e8 d8 c6 7f ff 84 c0 75 3b", "Estates tab delayed tooltip when country has no estates"),
    ]);
    points
}

pub(super) static MODE_TEXT: domain::CheckedCall<3> = domain::CheckedCall::direct(0x82395f, "e8 1c ec ff ff", "map mode title or description");
pub(super) static RANK_TEXT: domain::CheckedCall<3> = domain::CheckedCall::direct(0xb83d01, "e8 4a b4 83 ff", "country rank and government tooltip");

/// The simulation owns the core chain. Only province numbers cross into the GUI.
pub fn country_cores(m: &Memory, country: Country, ids: &mut Vec<ProvinceId>) -> GResult<()> {
    use eu4_harmony_core_native::objects::list;
    let mut node = m.ptr(country.addr() + COUNTRY_CORES)?;
    ids.clear();
    for _ in 0..crate::MAX_PROVINCES {
        if node == 0 {
            return Ok(());
        }
        if let Some(id) = ProvinceId::new(m.u32(node)?) {
            ids.push(id);
        }
        node = m.ptr(node + list::NEXT)?;
    }
    if node != 0 {
        return Err("invalid country core list".to_string().into());
    }
    Ok(())
}

/// The four bytes removed from each string at the end of 0xb7caf0.
pub(in crate::domain) fn trim_tooltip_bytes(bytes: &[u8]) -> &[u8] {
    const TRIM: &[u8] = b"\n\t\r ";
    let start = bytes.iter().position(|b| !TRIM.contains(b)).unwrap_or(bytes.len());
    let end = bytes[start..].iter().rposition(|b| !TRIM.contains(b)).map_or(start, |i| start + i + 1);
    &bytes[start..end]
}

fn answer(main: Vec<u8>, delayed: Vec<u8>) -> GResult<Snapshot> {
    Ok(Snapshot::Hover { main: text(main)?, delayed: text(delayed)? })
}

fn trimmed_answer(main: Vec<u8>, delayed: Vec<u8>) -> GResult<Snapshot> {
    Ok(Snapshot::Hover { main: text(trim_tooltip_bytes(&main).to_vec())?, delayed: text(trim_tooltip_bytes(&delayed).to_vec())? })
}

fn line(out: &mut Vec<u8>, bytes: &[u8]) {
    if !bytes.is_empty() {
        if !out.is_empty() {
            out.push(b'\n');
        }
        out.extend_from_slice(bytes);
    }
}

fn shows_terrain(mode: i32) -> bool {
    matches!(mode, 0 | 1 | 10 | 14 | 16 | 18 | 20 | 21 | 25 | 26 | 27 | 48 | 54)
}

fn owner_line(main: &mut Vec<u8>, name: &[u8], owner: Tag, controller: Tag) -> bool {
    main.extend_from_slice(b" (");
    main.extend_from_slice(name);
    let occupied = controller.valid() && controller.index() != owner.index();
    if occupied {
        main.extend_from_slice(b") - ( @");
        main.extend(controller.letters());
        main.extend_from_slice(b" @");
        main.extend(owner.letters());
        main.extend_from_slice(b" )\n");
    } else {
        main.extend_from_slice(b") - (@");
        main.extend(owner.letters());
        main.push(b')');
    }
    occupied
}

#[expect(clippy::too_many_arguments, reason = "province, geometry, visibility, and selected unit travel separately from the map hover output buffers")]
fn append_selected_unit_map_hover(
    m: &Memory,
    ctx: &World,
    p: Province,
    g: ProvinceGeometry,
    id: ProvinceId,
    visibility: ProvinceVisibility,
    unit_id: MapUnitId,
    main: &mut Vec<u8>,
    delayed: &mut Vec<u8>,
) -> GResult<()> {
    let holder = eu4_harmony_core_native::objects::army_rva::FIND_ID.call(m, [std::ptr::from_ref(&unit_id.id) as usize])?;
    let Some(unit) = holder.checked_sub(Unit::ID_HOLDER).and_then(Unit::from_addr) else {
        return Ok(());
    };
    if crate::commands::movement::identity(m, unit)? != Some(unit_id) {
        return Ok(());
    }
    let Some(unit_prov) = unit.location(m)? else { return Ok(()) };
    let Some(unit_geom) = unit_prov.geometry(m)? else { return Ok(()) };
    let hovered_id = id.get() as i32;
    let unit_prov_id = unit_prov.id(m)?;
    let hovered_land = g.terrain(m)? & ProvinceGeometry::LAND != 0;
    let unit_land = unit_geom.terrain(m)? & ProvinceGeometry::LAND != 0;
    let adjacent_from_unit = unit_geom.adjacent().read(m, 256)?;
    let is_adjacent = adjacent_from_unit.iter().copied().any(|adj| adj.to(m).unwrap_or(0) == hovered_id);
    if is_adjacent {
        let mut port_link = false;
        let unit_port = unit_prov.port(m)?;
        if unit_port != 0 {
            port_link = m.i32(unit_port + PORT_SEA_ZONE)? == hovered_id;
        }
        let hovered_port = p.port(m)?;
        if hovered_port != 0 {
            port_link = m.i32(hovered_port + PORT_SEA_ZONE)? == unit_prov_id;
        }
        let both_water = !hovered_land && !unit_land;
        let is_army = unit_id.kind == MapUnitKind::Army;
        if is_army || both_water || port_link {
            let mut arrival_date = 0i32;
            let date_ptr = ARRIVAL_DATE.call(m, [unit.addr(), std::ptr::from_mut(&mut arrival_date) as usize, p.addr(), 0])?;
            let date_bytes = game_string::written(m, |out| FORMAT_DATE.call(m, [date_ptr, out, 0]))?.1;
            let prov_name = g.name().read(m)?;
            line(main, &game_string::localized_with(m, c"ESTIMATE_ARIVAL".as_ptr() as usize, &[(c"DATE", &date_bytes), (c"PROV", &prov_name)])?);
        }
        if !is_army && !hovered_land && (both_water || port_link) {
            let mut arrival_date = 0i32;
            let date_ptr = ARRIVAL_DATE.call(m, [unit.addr(), std::ptr::from_mut(&mut arrival_date) as usize, p.addr(), 0])?;
            let date_bytes = game_string::written(m, |out| FORMAT_DATE.call(m, [date_ptr, out, 0]))?.1;
            let name_ptr = m.call(m.vslot(unit.addr(), Unit::DISPLAY_NAME)?, &[unit.addr()])?;
            let mut fleet_line = game_string::read(m, name_ptr)?;
            fleet_line.extend_from_slice(b": \xa7Y");
            fleet_line.extend_from_slice(&date_bytes);
            fleet_line.extend_from_slice(b"\xa7W");
            line(main, &fleet_line);
        }
    }
    if unit_id.kind != MapUnitKind::Army {
        return Ok(());
    }
    if unit_prov.addr() != p.addr() {
        let adjacent_from_hovered = g.adjacent().read(m, 256)?;
        if adjacent_from_hovered.iter().copied().any(|adj| adj.to(m).unwrap_or(0) == unit_prov_id) {
            if let Some(adj) = adjacent_from_unit.iter().copied().find(|adj| adj.to(m).unwrap_or(0) == hovered_id) {
                match adj.kind(m)? {
                    Adjacency::RIVER => line(main, &game_string::unformatted(m, "RIVER_CROSSING")?),
                    Adjacency::STRAIT => line(main, &game_string::unformatted(m, "STRAIT_CROSSING")?),
                    _ => {}
                }
            }
        }
    }
    let viewer = ctx.player.seen_as();
    if p.owner(m)? != viewer {
        let (allowed, reason) = game_string::written(m, |out| {
            m.call(m.vslot(unit.addr(), Unit::CAN_ENTER)?, &[unit.addr(), p.addr(), 0, 0, 0, RouteOptions::NO_TAG as usize, out, 0, 0])
        })?;
        if !reason.is_empty() {
            if allowed as u8 == 0 {
                let mut denied = b"\xa7R- ".to_vec();
                denied.extend_from_slice(&game_string::unformatted(m, "ARMY_NO_ACCESS")?);
                denied.extend_from_slice(b"\xa7!\n");
                line(main, &denied);
            } else {
                line(main, &game_string::unformatted(m, "ARMY_ACCESS")?);
            }
            main.extend_from_slice(&reason);
            main.push(b'\n');
        }
    }
    let mut supply_raw = 0i32;
    eu4_harmony_core_native::objects::campaign::functions::SUPPLY_LIMIT
        .call(m, [p.addr(), std::ptr::from_mut(&mut supply_raw) as usize, viewer.0 as usize, 0, 0])?;
    let supply = supply_raw / 1000;
    let mut weight_raw = 0i32;
    if visibility == ProvinceVisibility::Visible {
        PROVINCE_UNIT_WEIGHT.call(m, [unit.addr(), std::ptr::from_mut(&mut weight_raw) as usize, p.addr()])?;
        if unit_prov.addr() != p.addr() {
            let mut self_weight = 0i32;
            UNIT_SELF_WEIGHT.call(m, [unit.addr(), std::ptr::from_mut(&mut self_weight) as usize])?;
            weight_raw += self_weight;
        }
    } else {
        UNIT_SELF_WEIGHT.call(m, [unit.addr(), std::ptr::from_mut(&mut weight_raw) as usize])?;
    }
    if LEADER_REDUCES_WEIGHT.call(m, [unit.addr()])? as u8 != 0 {
        if let Some(leader) = unit.leader(m)? {
            weight_raw -= leader.maneuver(m)? * 1000;
        }
    }
    let weight = weight_raw / 1000;
    delayed.push(b'\n');
    delayed.extend_from_slice(&game_string::unformatted(m, "PW_SUPPLY_LIMIT")?);
    delayed.extend_from_slice(b": \xa7Y");
    delayed.extend_from_slice(supply.to_string().as_bytes());
    delayed.extend_from_slice(b"\xa7W\n");
    delayed.extend_from_slice(&game_string::unformatted(m, "LEVEL_WITH")?);
    delayed.push(b' ');
    let name_ptr = m.call(m.vslot(unit.addr(), Unit::DISPLAY_NAME)?, &[unit.addr()])?;
    delayed.extend_from_slice(&game_string::read(m, name_ptr)?);
    delayed.extend_from_slice(b" (");
    delayed.extend_from_slice(if weight > supply {
        b"\xa7R"
    } else if weight == supply {
        b"\xa7Y"
    } else {
        b"\xa7G"
    });
    delayed.extend_from_slice(weight.to_string().as_bytes());
    delayed.extend_from_slice(b"\xa7W)");
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TerraSeaHint {
    None,
    QuestForTheNewWorld,
    NeedExplorer,
    ExploreRegion(usize),
    OutOfRange,
    Blocked,
}

fn terra_sea_hint(
    coastal: bool,
    may_explore: bool,
    adjacent: bool,
    has_explorer: bool,
    ready_explorer: bool,
    in_range_region: Option<usize>,
    has_reason: bool,
) -> TerraSeaHint {
    if !coastal && !may_explore && adjacent {
        TerraSeaHint::QuestForTheNewWorld
    } else if !has_explorer && adjacent {
        TerraSeaHint::NeedExplorer
    } else if ready_explorer {
        match in_range_region {
            Some(region) => TerraSeaHint::ExploreRegion(region),
            None => TerraSeaHint::OutOfRange,
        }
    } else if has_reason {
        TerraSeaHint::Blocked
    } else {
        TerraSeaHint::None
    }
}

fn explore_targets_contain(m: &Memory, country: Country, region_index: i32) -> GResult<bool> {
    let mut first = [0usize; 3];
    let mut second = [0usize; 3];
    let result = (|| -> GResult<bool> {
        EXPLORE_TARGETS.target().call(m, [country.addr(), 0, first.as_mut_ptr() as usize, second.as_mut_ptr() as usize])?;
        for list in [&first, &second] {
            for ptr in eu4_harmony_core_native::containers::entries(m, list.as_ptr() as usize, 4, 4096)? {
                if m.i32(ptr)? == region_index {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    })();
    let one = eu4_harmony_core_native::game_heap::free_vector(m, first);
    let two = eu4_harmony_core_native::game_heap::free_vector(m, second);
    one?;
    two?;
    result
}

fn selected_explorer_fleet(m: &Memory, selected: Option<MapUnitId>) -> GResult<(bool, bool, Vec<u8>)> {
    let Some(unit_id) = selected.filter(|u| u.kind == MapUnitKind::Navy) else {
        return Ok((false, false, Vec::new()));
    };
    let holder = eu4_harmony_core_native::objects::army_rva::FIND_ID.call(m, [std::ptr::from_ref(&unit_id.id) as usize])?;
    let Some(unit) = holder.checked_sub(Unit::ID_HOLDER).and_then(Unit::from_addr) else {
        return Ok((false, false, Vec::new()));
    };
    if crate::commands::movement::identity(m, unit)? != Some(unit_id) {
        return Ok((false, false, Vec::new()));
    }
    let Some(leader) = unit.leader(m)? else {
        return Ok((false, false, Vec::new()));
    };
    if !matches!(leader.kind(m)?, 2 | 3) {
        return Ok((false, false, Vec::new()));
    }
    let (can, reason) = game_string::written(m, |out| CAN_EXPLORE.target().call(m, [unit.addr(), out]))?;
    Ok((true, can as u8 != 0, reason))
}

fn append_terra_sea_hint(m: &Memory, ctx: &World, p: Province, g: ProvinceGeometry, selected: Option<MapUnitId>, delayed: &mut Vec<u8>) -> GResult<()> {
    let Some(actor) = ctx.player.acting().filter(|t| t.normal()) else {
        return Ok(());
    };
    let country = crate::country(m, ctx, actor)?;
    let (has_explorer, ready_explorer, reason) = selected_explorer_fleet(m, selected)?;
    let adjacent = ADJACENT_DISCOVERED.call(m, [country.addr(), p.addr()])? as u8 != 0;
    let coastal = g.terrain(m)? & COASTAL_SEA != 0;
    let may_explore = if !coastal && adjacent { crate::modifiers::has(m, country.addr(), domain::internal::leaders::MAY_EXPLORE)? } else { true };
    let in_range_region = if ready_explorer {
        let area = m.ptr(g.addr() + GEOMETRY_AREA)?;
        let region = if area != 0 { m.ptr(area + AREA_REGION)? } else { 0 };
        if region != 0 && explore_targets_contain(m, country, m.i32(region + REGION_INDEX)?)? {
            Some(region)
        } else {
            None
        }
    } else {
        None
    };
    match terra_sea_hint(coastal, may_explore, adjacent, has_explorer, ready_explorer, in_range_region, !reason.is_empty()) {
        TerraSeaHint::None => {}
        TerraSeaHint::QuestForTheNewWorld => {
            let idea = game_string::unformatted(m, "quest_for_the_new_world")?;
            delayed.push(b'\n');
            delayed.extend_from_slice(&game_string::localized_with(m, c"HINT_TERRAINCOGNITA_QFTNW_WARN".as_ptr() as usize, &[(c"IDEANAME", &idea)])?);
        }
        TerraSeaHint::NeedExplorer => {
            delayed.push(b'\n');
            delayed.extend_from_slice(&game_string::unformatted(m, "HINT_TERRAINCOGNITA_NEED_EXPLORER")?);
        }
        TerraSeaHint::ExploreRegion(region) => {
            let region_name = game_string::read(m, region + REGION_NAME)?;
            delayed.extend_from_slice(b"\n\n");
            delayed.extend_from_slice(&game_string::localized_with(m, c"HINT_TERRAINCOGNITA_EXPLORE_REGION".as_ptr() as usize, &[(c"REGION", &region_name)])?);
        }
        TerraSeaHint::OutOfRange => {
            delayed.push(b'\n');
            delayed.extend_from_slice(&game_string::unformatted(m, "HINT_TERRAINCOGNITA_OUT_OF_RANGE")?);
        }
        TerraSeaHint::Blocked => {
            delayed.push(b'\n');
            delayed.extend_from_slice(trim_tooltip_bytes(&reason));
        }
    }
    Ok(())
}

fn terra_incognita_delayed(m: &Memory, ctx: &World, p: Province, selected: Option<MapUnitId>) -> GResult<Vec<u8>> {
    let ed = crate::commands::movement::SETTING.call(m, [m.at(domain::foreign::EL_DORADO)])? as u8 != 0;
    let mut delayed = game_string::unformatted(m, if ed { "HINT_TERRAINCOGNITA_ED_TEXT" } else { "HINT_TERRAINCOGNITA_TEXT" })?;
    if m.u8(ctx.world.addr() + TERRA_PLAYER_ACTIVE)? == 0 {
        return Ok(delayed);
    }
    let Some(g) = p.geometry(m)? else {
        return Ok(delayed);
    };
    if g.terrain(m)? & (ProvinceGeometry::LAND | ProvinceGeometry::LAKE) == 0 {
        append_terra_sea_hint(m, ctx, p, g, selected, &mut delayed)?;
    }
    if g.climate(m)? & ProvinceGeometry::IMPASSABLE != 0 {
        delayed = game_string::unformatted(m, "CANNOT_EXPLORE_WASTELAND")?;
    }
    Ok(delayed)
}

fn map(m: &Memory, ctx: &World, target: MapTarget, mode: i32, selected: Option<MapUnitId>) -> GResult<Snapshot> {
    let (id, stack) = match target {
        MapTarget::Province(id) => (id, None),
        MapTarget::Stack { province, unit, fleet } => (province, Some((unit, fleet))),
    };
    let Some(p) = crate::province_array(m, ctx.world)?.get(id.get() as usize) else {
        return answer(vec![], vec![]);
    };
    let visibility = domain::visibility(m, p, ctx.player.acting())?;
    if visibility == ProvinceVisibility::TerraIncognita {
        return answer(game_string::unformatted(m, "TERRA_INCOGNITA")?, terra_incognita_delayed(m, ctx, p, selected)?);
    }
    if let (ProvinceVisibility::Visible, Some((unit, fleet))) = (visibility, stack) {
        let kind = if fleet { domain::MapUnitKind::Navy } else { domain::MapUnitKind::Army };
        let expected = domain::MapUnitId { id: unit, kind };
        for u in p.units().read(m, 8192)? {
            if crate::commands::movement::identity(m, u)? == Some(expected) {
                let (main, delayed) = topbar::with_tooltip_aggregate(m, |out| UNIT_STACK_TOOLTIP.call(m, [u.addr(), out]).map(|_| ()))?;
                return answer(main, delayed);
            }
        }
    }
    let Some(g) = p.geometry(m)? else { return answer(vec![], vec![]) };
    if g.climate(m)? & ProvinceGeometry::IMPASSABLE != 0 {
        let mut main = b"\n\xa7Y".to_vec();
        main.extend_from_slice(&game_string::unformatted(m, "WASTELAND")?);
        main.extend_from_slice(b"\xa7W");
        return answer(main, game_string::unformatted(m, "WASTELAND_DESC")?);
    }
    let mut main = g.name().read(m)?;
    let mut delayed = Vec::new();
    let is_land = g.terrain(m)? & ProvinceGeometry::LAND != 0;
    let owner = p.owner(m)?;
    if is_land {
        if owner.normal() {
            let controller = p.controller(m)?;
            if owner_line(&mut main, country_name(m, ctx, owner)?.as_bytes(), owner, controller) {
                let rebel = m.ptr(p.addr() + SELECTABLE + REBEL_CONTROLLER)?;
                let who = if rebel != 0 { game_string::read(m, rebel + REBEL_DISPLAY)? } else { country_name(m, ctx, controller)?.into_bytes() };
                main.extend(game_string::localized_with(m, c"PROVVIEW_OCCUPIED_BY".as_ptr() as usize, &[(c"WHO", &who)])?);
            }
        }
        if shows_terrain(mode) {
            if let Some(terrain) = g.terrain_type(m)? {
                let name = terrain.display_name().read(m)?;
                line(&mut main, &game_string::localized_with(m, c"CURRENT_TERRAIN".as_ptr() as usize, &[(c"TERRAIN", &name)])?);
            }
        }
    }
    if visibility == ProvinceVisibility::Visible && p.active_siege(m)? != 0 {
        line(&mut main, &game_string::unformatted(m, "SIEGE")?);
    }
    if let Some(unit_id) = selected {
        append_selected_unit_map_hover(m, ctx, p, g, id, visibility, unit_id, &mut main, &mut delayed)?;
    }
    if is_land && owner.normal() && matches!(mode, 0 | 1 | 3 | 0xd | 0x1a) {
        let (fort_main, fort_delayed) = topbar::with_tooltip_aggregate(m, |out| FORT_ZONE_TOOLTIP.call(m, [p.addr(), out]).map(|_| ()))?;
        main.extend_from_slice(&fort_main);
        delayed.extend_from_slice(&fort_delayed);
    }
    answer(main, delayed)
}

fn undiscovered(m: &Memory, ctx: &World, target: Country, tag: Tag) -> GResult<bool> {
    let viewer = ctx.player.seen_as();
    if !viewer.normal() || tag.index() < 0 {
        return Ok(false);
    }
    let Some(capital) = target.capital(m)? else { return Ok(false) };
    if domain::discovered(m, capital, viewer)? {
        return Ok(false);
    }
    let viewer = crate::country(m, ctx, viewer)?;
    lacks_contact(m, viewer, tag)
}

pub(in crate::domain) fn lacks_contact(m: &Memory, viewer: Country, tag: Tag) -> GResult<bool> {
    let Some(rel) = viewer.relations().get(m, tag.index() as usize, 32768)? else { return Ok(false) };
    let Some(diplomacy) = rel.diplomacy(m)? else { return Ok(false) };
    let index = rel.other(m)?.index();
    if index < 0 || index != tag.index() {
        return Ok(false);
    }
    let contacts = m.ptr(diplomacy.addr() + CONTACTS)?;
    Ok(contacts != 0 && m.i32(contacts + index as usize * 0x18 + CONTACT_COUNT)? <= 0)
}

fn shield(m: &Memory, ctx: &World, index: i32) -> GResult<Snapshot> {
    if index > 0 {
        if let Some(c) = ctx.countries.get(m, index as usize)? {
            let tag = c.tag(m)?;
            if tag.valid() {
                let main = country_name(m, ctx, tag)?.into_bytes();
                let delayed = if undiscovered(m, ctx, c, tag)? {
                    game_string::localized_with(m, c"INSTI_NOT_ACTIVE".as_ptr() as usize, &[(c"NAME", &main)])?
                } else {
                    vec![]
                };
                return answer(main, delayed);
            }
        }
    } else if index < 0 {
        let table = functions::REBEL_FACTIONS.call(m, [])?;
        if table != 0 {
            let start = m.ptr(table + 0x10)?;
            let count = eu4_harmony_core_native::containers::span(start, m.ptr(table + 0x18)?, 8, 32768)?;
            let i = (!index) as usize;
            if i < count {
                if let Some(rebel) = RebelFactionType::from_addr(m.ptr(start + i * 8)?) {
                    let main = game_string::written(m, |out| REBEL_NAME.call(m, [rebel.addr(), out]))?.1;
                    let key = format!("{}_desc", rebel.key().key(m)?);
                    return answer(main, game_string::unformatted(m, &key)?);
                }
            }
        }
    }
    answer(vec![], vec![])
}

fn named_key(name: &str) -> Option<(&'static str, Option<&'static str>)> {
    Some(match name {
        "closebutton" => ("CLOSE", None),
        "category_button_map" => ("CATEGORY_MAP", None),
        "category_button_political" => ("CATEGORY_POLITICAL", None),
        "category_button_economical" => ("CATEGORY_ECONOMICAL", None),
        "category_button_geographical" => ("CATEGORY_GEOGRAPHICAL", None),
        "add_mapmode_button" => ("ADD_MAPMODE_TT", None),
        "remove_mapmode_button" => ("REMOVE_MAPMODE_TT", None),
        "more_mapmodes_locked" => ("LOCK_MORE_MAPMODES", None),
        "zoom_in" => ("ZOOM_IN", None),
        "zoom_out" => ("ZOOM_OUT", None),
        "button_outliner" | "tablet_outliner_button" => ("BUTTON_OUTLINER_IRO", None),
        "button_outliner_options" => ("BUTTON_OUTLINER_OPTIONS", None),
        "ledger_relations" => ("LEDGER_RELATIONS", None),
        "button_home" => ("M_HOME_BUTTON", None),
        "button_gotofocus" => ("M_FOCUS_BUTTON", None),
        "button_goto" => ("M_GOTO_BUTTON", None),
        "msg_combat" => ("SIDEMENU_msg_combat", None),
        "msg_diplo" => ("SIDEMENU_msg_diplo", None),
        "msg_trade" => ("SIDEMENU_msg_trade", None),
        "msg_government" => ("SIDEMENU_msg_government", None),
        "msg_event" => ("SIDEMENU_msg_event", None),
        "ledger_button" => ("M_LEDGER_BUTTON", None),
        "history_button" => ("M_HISTORY_BUTTON", None),
        "menubar_modifiers_button" => ("MODIFIERS_STRATEGIC_EFFECTS", None),
        "observer_select_country" => ("OBSERVER_SELECT_COUNTRY", Some("OBSERVER_SELECT_COUNTRY_D")),
        "observer_unselect" => ("OBSERVER_UNSELECT", None),
        "hotjoin_request_check_accept" => ("ACCEPT", None),
        "hotjoin_request_check_decline" => ("DECLINE", None),
        "deselect_all" => ("DESELECT_ALL", Some("DESELECT_ALL_DESC")),
        "reinforcebutton" => ("REINFORCE_UNITS", Some("REINFORCE_UNITS_DRO")),
        "ledger_national_stastistics" => ("LEDGER_NATIONAL_STASTISTICS", None),
        "ledger_national_comparison" => ("LEDGER_NATIONAL_COMPARISON", None),
        "ledger_economics" => ("LEDGER_ECONOMICS", None),
        "ledger_military_statistics" => ("LEDGER_MILITARY_STATISTICS", None),
        "leader_maneuever" | "maneuver_icon" => ("MANEUEVER", None),
        "leader_siege" | "siege_icon" => ("SIEGE", None),
        "leader_fire" | "fire_icon" => ("FIRE", None),
        "leader_shock" | "shock_icon" => ("SHOCK", None),
        "OPENbutton" => ("OPEN_LOG", None),
        "logcat_combat" => ("LOGFILTER_logcat_combat", None),
        "logcat_diplomacy" => ("LOGFILTER_logcat_diplomacy", None),
        "logcat_government" => ("LOGFILTER_logcat_government", None),
        "logcat_trade" => ("LOGFILTER_logcat_trade", None),
        "logcat_events" => ("LOGFILTER_logcat_events", None),
        "msg_icons_filter_me" => ("FILTER_ME", None),
        "msg_icons_filter_interesting" => ("FILTER_INTERESTING", None),
        "msg_icons_filter_other" => ("FILTER_OTHER", None),
        "button_clear" => ("MESSAGE_CLEAR_BUTTON_TOOLTIP", None),
        "button_search" => ("MESSAGE_SEARCH_BUTTON_TOOLTIP", None),
        "search_edit" | "header_search" => ("MESSAGE_SEARCH_TOOLTIP", None),
        _ => return None,
    })
}

/// Fallback localisation key for country-view tab controls (`0xb7f2bb..0xb7f45b`),
/// consulted only when the element definition provides neither main nor delayed tooltip text.
pub fn tab_fallback_key(name: &str) -> Option<&'static str> {
    Some(match name {
        "tab_court" => "HEADER_COURT",
        "tab_gov" | "tab_government" => "HEADER_GOVERNMENT",
        "tab_diplomacy" => "HEADER_DIPLOMACY",
        "tab_economy" => "HEADER_ECONOMY",
        "tab_trade" => "HEADER_TRADE",
        "tab_technology" => "HEADER_TECHNOLOGY",
        "tab_ideas" => "HEADER_IDEAS",
        "tab_missions" => "HEADER_MISSION",
        "tab_decisions" => "HEADER_DECISIONS",
        "tab_stability" => "HEADER_STABILITY_EXPANSION",
        "tab_religion" => "HEADER_RELIGION",
        "tab_military" => "HEADER_MILITARY",
        "tab_natives" => "HEADER_NATIVES",
        "tab_subjects" => "HEADER_SUBJECTS",
        "tab_estates" => "HEADER_ESTATES",
        _ => return None,
    })
}

fn substitute_country(raw: &[u8], country: &[u8]) -> Vec<u8> {
    const PARAM: &[u8] = b"$COUNTRY$";
    let mut rest = raw;
    let mut result = Vec::with_capacity(raw.len());
    while let Some(i) = rest.windows(PARAM.len()).position(|w| w == PARAM) {
        result.extend_from_slice(&rest[..i]);
        result.extend_from_slice(country);
        rest = &rest[i + PARAM.len()..];
    }
    result.extend_from_slice(rest);
    result
}

/// Formats a country-view tab tooltip with the native dynamic suffixes and delayed explanations
/// in `0xb7f460..0xb7f800`:
/// - `tab_technology` (`0xb7f5a5..0xb7f6bb`): appends `" (<tech group>)"` via `0x32bd20` + slot `+0x40` (`0x84f010`);
/// - `tab_subjects` (`0xb7f6ce..0xb7f75b`): sets delayed `"NO_CURR_SUBJECTS_TT"` when `0x363860` (`country + 0x1a18`) is empty;
/// - `tab_estates` (`0xb7f76c..0xb7f7ec`): sets delayed `"NO_CURR_ESTATES_TT"` when `0x37be90` (`country + 0x21b0`) is empty.
fn tab_fallback_hover(m: &Memory, ctx: &World, name: &str, key: &'static str) -> GResult<Snapshot> {
    use eu4_harmony_core_native::objects::EstateEntry;
    let mut main = game_string::unformatted(m, key)?;
    let mut delayed = Vec::new();
    let tag = ctx.player.seen_as();
    let viewer_country = || -> GResult<Option<Country>> {
        let idx = tag.index();
        if idx < 0 {
            return Ok(None);
        }
        Ok(ctx.countries.get(m, idx as usize)?)
    };
    match name {
        "tab_technology" if tag.valid() => {
            if let Some(c) = viewer_country()? {
                if let Some(group) = c.tech_group(m)? {
                    let group_key = game_string::key(m, group.addr() + TECH_GROUP_KEY)?;
                    let group_name = game_string::unformatted(m, &group_key)?;
                    main.extend_from_slice(b" (");
                    main.extend_from_slice(&group_name);
                    main.push(b')');
                }
            }
        }
        "tab_subjects" => {
            if let Some(c) = viewer_country()? {
                let begin = c.subjects().begin(m)?;
                let end = c.subjects().end(m)?;
                if end.wrapping_sub(begin) < size_of::<Tag>() {
                    delayed = game_string::unformatted(m, "NO_CURR_SUBJECTS_TT")?;
                }
            }
        }
        "tab_estates" => {
            if let Some(c) = viewer_country()? {
                let (begin, end) = c.estates().bounds(m)?;
                if end.wrapping_sub(begin) < EstateEntry::SIZE {
                    delayed = game_string::unformatted(m, "NO_CURR_ESTATES_TT")?;
                }
            }
        }
        _ => {}
    }
    trimmed_answer(main, delayed)
}

fn control(m: &Memory, ctx: &World, name: &GameText, def_main: &GameText, def_delayed: &GameText) -> GResult<Snapshot> {
    let name = std::str::from_utf8(name.as_bytes()).unwrap_or_default();
    if let Some(tip) = topbar::read(m, ctx, name)? {
        return Ok(tip);
    }
    if name == "menu_button" {
        let mut main = game_string::unformatted(m, "M_MENU_BUTTON")?;
        line(&mut main, &game_string::localized_with(m, c"SHORTCUT".as_ptr() as usize, &[(c"KEY", b"Esc")])?);
        return trimmed_answer(main, vec![]);
    }
    if let Some((key, delayed_key)) = named_key(name) {
        let delayed = match delayed_key {
            Some(d) => game_string::unformatted(m, d)?,
            None => vec![],
        };
        return trimmed_answer(game_string::unformatted(m, key)?, delayed);
    }
    if def_main.as_bytes().is_empty() && def_delayed.as_bytes().is_empty() {
        if let Some(key) = tab_fallback_key(name) {
            return tab_fallback_hover(m, ctx, name, key);
        }
    }
    let tag = ctx.player.seen_as();
    let expand = |raw: &[u8]| -> GResult<Vec<u8>> {
        if !tag.normal() {
            return Ok(raw.to_vec());
        }
        let bytes = if raw.contains(&b'$') { substitute_country(raw, country_name(m, ctx, tag)?.as_bytes()) } else { raw.to_vec() };
        if bytes.contains(&b'[') {
            crate::scripted_gui::expand_text_in_country_scope(m, tag, &bytes)
        } else {
            Ok(bytes)
        }
    };
    trimmed_answer(expand(def_main.as_bytes())?, expand(def_delayed.as_bytes())?)
}

pub(super) fn read(m: &Memory, ctx: &World, target: &Hover, _modifiers: Modifiers) -> GResult<Snapshot> {
    match target {
        Hover::Map { target, mode, selected } => map(m, ctx, *target, *mode, *selected),
        Hover::Shield { index } => match shield(m, ctx, *index)? {
            Snapshot::Hover { main, delayed } => trimmed_answer(main.into_bytes(), delayed.into_bytes()),
            other => Ok(other),
        },
        Hover::Control { name, def_main, def_delayed } => control(m, ctx, name, def_main, def_delayed),
        Hover::Mode { number, shortcut } => {
            if !(0..=0x54).contains(number) {
                return answer(vec![], vec![]);
            }
            let get = |details| -> GResult<Vec<u8>> { Ok(game_string::written(m, |s| MODE_TEXT.target().call(m, [s, *number as usize, details]))?.1) };
            if !shortcut {
                return trimmed_answer(get(1)?, vec![]);
            }
            let mut main = get(0)?;
            line(&mut main, &game_string::unformatted(m, "MAPMODE_RIGHTCLICK")?);
            trimmed_answer(main, get(1)?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::{
            campaign::{classes, globals},
            CountryTable, Map, Province, Unit, World as NativeWorld,
        },
        test_image::{Image, Object},
    };

    fn inline_pair(value: u8, out: usize) -> usize {
        let m = Memory { base: 0 };
        for (at, byte) in [(out, value), (out + game_string::OBJECT, b'D')] {
            m.write(at, &[byte]).unwrap();
            m.write(at + game_string::SIZE, &1usize.to_le_bytes()).unwrap();
        }
        out
    }

    extern "C" fn destroy(_: usize) -> usize {
        0
    }

    fn observing(world: &Object, countries: &Object) -> World {
        World {
            world: NativeWorld::from_addr(world.at()).unwrap(),
            date: 0,
            countries: CountryTable::from_addr(countries.at()).unwrap(),
            player: crate::player::Player::Observes { own: Tag(0), in_view: None },
        }
    }

    #[test]
    fn only_the_matching_stack_supplies_both_parts_before_province_text() {
        extern "C" fn tooltip(unit: usize, out: usize) -> usize {
            inline_pair(Memory { base: 0 }.u8(unit + Unit::ID).unwrap(), out)
        }
        let image = Image::new();
        let m = image.memory();
        let unit = Object::new(Unit::ID + 8).u64(0, m.at(classes::ARMY) as u64).u64(Unit::ID, 65);
        let provinces = Object::new(2 * Province::SIZE).list(Province::SIZE + Province::UNITS, vec![(unit, false)]);
        let first = provinces.at();
        let table = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, first as u64).u64(Map::PROVINCES + 8, (first + 2 * Province::SIZE) as u64);
        image
            .u64(globals::MAP, table.at() as u64)
            .function(UNIT_STACK_TOOLTIP.rva(), tooltip as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let world = Object::new(NativeWorld::PROVINCES + 8).u64(NativeWorld::PROVINCES, first as u64);
        let countries = Object::new(8);
        let ctx = observing(&world, &countries);
        let hover = |unit, fleet| map(m, &ctx, MapTarget::Stack { province: ProvinceId::new(1).unwrap(), unit, fleet }, 1, None).unwrap();
        assert_eq!(hover(65, false), answer(b"A".to_vec(), b"D".to_vec()).unwrap());
        assert_eq!(hover(65, true), answer(vec![], vec![]).unwrap());
        assert_eq!(hover(66, false), answer(vec![], vec![]).unwrap());
    }

    #[test]
    fn observe_mode_uses_country_zero_only_for_supported_fields() {
        extern "C" fn tooltip(country: usize, out: usize) -> usize {
            inline_pair(Memory { base: 0 }.u8(country + Country::TAG).unwrap(), out)
        }
        let image = Image::new();
        image.function(topbar::CASH_TOOLTIP.rva(), tooltip as *const ()).function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let countries = Object::new(8).points_to(0, Object::new(Country::TAG + 8).u8(Country::TAG, b'G'));
        let world = Object::new(8);
        let ctx = observing(&world, &countries);
        let read = |name| topbar::read(image.memory(), &ctx, name).unwrap();
        assert_eq!(read("text_gold"), Some(answer(b"G".to_vec(), b"D".to_vec()).unwrap()));
        for name in ["great_power_button", "PlayerNationText", "government_reforms_button", "icon_leg", "text_ADM", "icon_merchant"] {
            assert_eq!(read(name), None);
        }
    }

    #[test]
    fn political_map_marks_occupation_and_terrain() {
        let fra = Tag(0x0100_0001_0041_5246);
        let eng = Tag(0x0100_0002_0047_4e45);
        let mut main = b"Paris".to_vec();
        assert!(!owner_line(&mut main, b"France", fra, fra));
        assert_eq!(main, b"Paris (France) - (@FRA)");
        main.truncate(5);
        assert!(owner_line(&mut main, b"France", fra, eng));
        assert_eq!(main, b"Paris (France) - ( @ENG @FRA )\n");
        assert!(shows_terrain(1) && shows_terrain(54));
        assert!(!shows_terrain(4) && !shows_terrain(-1));
    }

    #[test]
    fn only_explicit_control_names_override_definitions() {
        for name in ["next", "cancel", "close", "close_button", "back_button", "icon_score_rank", "GotoButton"] {
            assert_eq!(named_key(name), None);
            assert_eq!(tab_fallback_key(name), None);
        }
        assert_eq!(named_key("closebutton"), Some(("CLOSE", None)));
        assert_eq!(named_key("button_goto"), Some(("M_GOTO_BUTTON", None)));
        assert_eq!(named_key("observer_select_country"), Some(("OBSERVER_SELECT_COUNTRY", Some("OBSERVER_SELECT_COUNTRY_D"))));
        assert_eq!(named_key("deselect_all"), Some(("DESELECT_ALL", Some("DESELECT_ALL_DESC"))));
        assert_eq!(named_key("reinforcebutton"), Some(("REINFORCE_UNITS", Some("REINFORCE_UNITS_DRO"))));
        assert_eq!(named_key("logcat_government"), Some(("LOGFILTER_logcat_government", None)));
        for (tab, expected) in [
            ("tab_court", "HEADER_COURT"),
            ("tab_gov", "HEADER_GOVERNMENT"),
            ("tab_government", "HEADER_GOVERNMENT"),
            ("tab_diplomacy", "HEADER_DIPLOMACY"),
            ("tab_economy", "HEADER_ECONOMY"),
            ("tab_trade", "HEADER_TRADE"),
            ("tab_technology", "HEADER_TECHNOLOGY"),
            ("tab_ideas", "HEADER_IDEAS"),
            ("tab_missions", "HEADER_MISSION"),
            ("tab_decisions", "HEADER_DECISIONS"),
            ("tab_stability", "HEADER_STABILITY_EXPANSION"),
            ("tab_religion", "HEADER_RELIGION"),
            ("tab_military", "HEADER_MILITARY"),
            ("tab_natives", "HEADER_NATIVES"),
            ("tab_subjects", "HEADER_SUBJECTS"),
            ("tab_estates", "HEADER_ESTATES"),
        ] {
            assert_eq!(named_key(tab), None, "{tab} must defer to non-empty .gui definitions first");
            assert_eq!(tab_fallback_key(tab), Some(expected));
        }
        let image = Image::new();
        let world = Object::new(8);
        let countries = Object::new(8);
        let ctx = observing(&world, &countries);
        let custom =
            control(image.memory(), &ctx, &text(b"tab_gov".to_vec()).unwrap(), &text(b"Mod Government".to_vec()).unwrap(), &text(b"Delayed".to_vec()).unwrap())
                .unwrap();
        assert_eq!(custom, answer(b"Mod Government".to_vec(), b"Delayed".to_vec()).unwrap());
        assert_eq!(substitute_country(b"\xa7Y$COUNTRY$\xa7! $COUNTRY$ $OTHER$", b"F\x99"), b"\xa7YF\x99\xa7! F\x99 $OTHER$");
    }

    #[test]
    fn hover_storage_counts_only_copied_bytes() {
        let q = Query::Hover {
            target: Hover::Control { name: text(b"minimap".to_vec()).unwrap(), def_main: text(vec![1; 4]).unwrap(), def_delayed: text(vec![2; 5]).unwrap() },
            modifiers: Modifiers::default(),
        };
        assert_eq!(q.variable_bytes(), 16);
        let q = Query::Hover { target: Hover::Shield { index: -1 }, modifiers: Modifiers::default() };
        assert_eq!(q.variable_bytes(), 0);
        let q = Query::Hover {
            target: Hover::Map { target: MapTarget::Province(ProvinceId::new(183).unwrap()), mode: 1, selected: None },
            modifiers: Modifiers::default(),
        };
        assert_eq!(q.variable_bytes(), 0);
        assert_eq!(answer(vec![1; 12], vec![2; 7]).unwrap().variable_bytes(), 19);
    }

    #[test]
    fn fort_zone_tooltip_collects_both_main_and_delayed_strings() {
        extern "C" fn fort_tooltip(_province: usize, out: usize) -> usize {
            inline_pair(b'\n', out)
        }
        extern "C" fn country_name(_tag: usize, _a: usize, _b: usize, _c: usize) -> usize {
            static mut NAME: [usize; 4] = [usize::from_le_bytes(*b"Morocco\0"), 0, 7, 15];
            std::ptr::addr_of_mut!(NAME) as usize
        }
        let image = Image::new();
        let m = image.memory();
        let mor = Tag(0x0100_0001_0052_4f4d);
        let geom = Object::new(ProvinceGeometry::TERRAIN + 4).u8(ProvinceGeometry::TERRAIN, ProvinceGeometry::LAND);
        geom.set(ProvinceGeometry::NAME, b"Tangiers\0");
        geom.set(ProvinceGeometry::NAME + game_string::SIZE, &8usize.to_le_bytes());
        geom.set(ProvinceGeometry::NAME + game_string::CAPACITY, &15usize.to_le_bytes());
        let provinces = Object::new(2 * Province::SIZE)
            .u64(Province::SIZE + Province::GEOMETRY, geom.at() as u64)
            .u64(Province::SIZE + Province::OWNER, mor.0)
            .u64(Province::SIZE + Province::CONTROLLER, mor.0);
        let first = provinces.at();
        let table = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, first as u64).u64(Map::PROVINCES + 8, (first + 2 * Province::SIZE) as u64);
        image
            .u64(globals::MAP, table.at() as u64)
            .function(FORT_ZONE_TOOLTIP.rva(), fort_tooltip as *const ())
            .function(functions::COUNTRY_NAME.rva(), country_name as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let world = Object::new(NativeWorld::PROVINCES + 8).u64(NativeWorld::PROVINCES, first as u64);
        let countries = Object::new(16).points_to(8, Object::new(Country::TAG + 8).u64(Country::TAG, mor.0));
        let ctx = observing(&world, &countries);
        let tip = map(m, &ctx, MapTarget::Province(ProvinceId::new(1).unwrap()), 1, None).unwrap();
        assert_eq!(tip, answer(b"Tangiers (Morocco) - (@MOR)\n".to_vec(), b"D".to_vec()).unwrap());
    }

    #[test]
    fn terra_incognita_sea_hints_follow_native_exploration_precedence() {
        assert_eq!(terra_sea_hint(false, false, true, true, true, Some(7), true), TerraSeaHint::QuestForTheNewWorld);
        assert_eq!(terra_sea_hint(true, false, true, false, false, None, false), TerraSeaHint::NeedExplorer);
        assert_eq!(terra_sea_hint(false, true, true, false, false, None, false), TerraSeaHint::NeedExplorer);
        assert_eq!(terra_sea_hint(false, false, false, false, false, None, false), TerraSeaHint::None);
        assert_eq!(terra_sea_hint(false, true, true, true, true, Some(42), true), TerraSeaHint::ExploreRegion(42));
        assert_eq!(terra_sea_hint(false, true, false, true, true, None, true), TerraSeaHint::OutOfRange);
        assert_eq!(terra_sea_hint(false, true, true, true, false, None, true), TerraSeaHint::Blocked);
        assert_eq!(terra_sea_hint(false, true, true, true, false, None, false), TerraSeaHint::None);
    }

    #[test]
    fn dynamic_country_tab_tooltips_include_tech_group_and_empty_subjects_or_estates_delayed_text() {
        use eu4_harmony_core_native::objects::EstateEntry;
        const ARENA: &[u8] = b"HEADER_TECHNOLOGY\0Technology\0western\0Western\0HEADER_SUBJECTS\0Subjects\0NO_CURR_SUBJECTS_TT\0You do not currently have any subject nations.\0HEADER_ESTATES\0Estates\0NO_CURR_ESTATES_TT\0You do not currently have any estates.\0";
        fn fnv1(key: &[u8]) -> usize {
            key.iter().fold(0x811c_9dc5u32, |h, &b| h.wrapping_mul(0x0100_0193) ^ (b as i8 as i32 as u32)) as usize
        }
        fn val_offset(key: &[u8]) -> usize {
            let pos = ARENA.windows(key.len() + 1).position(|w| &w[..key.len()] == key && w[key.len()] == 0).unwrap();
            pos + key.len() + 1
        }
        extern "C" fn find_text(arena_base: usize, hash: usize) -> usize {
            for key in [&b"HEADER_TECHNOLOGY"[..], b"western", b"HEADER_SUBJECTS", b"NO_CURR_SUBJECTS_TT", b"HEADER_ESTATES", b"NO_CURR_ESTATES_TT"] {
                if fnv1(key) == hash {
                    return arena_base + val_offset(key);
                }
            }
            0
        }
        let image = Image::new();
        let m = image.memory();
        let arena_base = ARENA.as_ptr() as usize;
        let loc = Object::new(0x30)
            .u64(0, arena_base as u64)
            .u64(game_string::LOCALISATION_ARENA, arena_base as u64)
            .u64(game_string::LOCALISATION_ARENA_END, (arena_base + ARENA.len()) as u64);
        image.u64(game_string::LOCALISATION, loc.at() as u64).function(game_string::FIND_TEXT.rva(), find_text as *const ());

        let eng = Tag(0x0100_0001_0047_4e45);
        let group = Object::new(0x40);
        group.set(TECH_GROUP_KEY, b"western\0");
        group.set(TECH_GROUP_KEY + game_string::SIZE, &7usize.to_le_bytes());
        group.set(TECH_GROUP_KEY + game_string::CAPACITY, &15usize.to_le_bytes());

        // Country 1: Western tech group, 0 subjects, 0 estates.
        let country_empty = Object::new(Country::TECH_GROUP + 16)
            .u64(Country::TAG, eng.0)
            .points_to(Country::TECH_GROUP, group)
            .u64(Country::SUBJECTS, 0x1000)
            .u64(Country::SUBJECTS + 8, 0x1000)
            .u64(Country::ESTATES, 0x2000)
            .u64(Country::ESTATES + 8, 0x2000);

        // Country 2: 1 subject, 1 estate.
        let fra = Tag(0x0100_0002_0041_5246);
        let country_nonempty = Object::new(Country::TECH_GROUP + 16)
            .u64(Country::TAG, fra.0)
            .u64(Country::SUBJECTS, 0x1000)
            .u64(Country::SUBJECTS + 8, (0x1000 + size_of::<Tag>()) as u64)
            .u64(Country::ESTATES, 0x2000)
            .u64(Country::ESTATES + 8, (0x2000 + EstateEntry::SIZE) as u64);

        let countries = Object::new(24).points_to(8, country_empty).points_to(16, country_nonempty);
        let world = Object::new(8);
        let empty = GameText::empty();

        let ctx_eng = World {
            world: NativeWorld::from_addr(world.at()).unwrap(),
            date: 0,
            countries: CountryTable::from_addr(countries.at()).unwrap(),
            player: crate::player::Player::Plays(eng),
        };
        assert_eq!(
            control(m, &ctx_eng, &text(b"tab_technology".to_vec()).unwrap(), &empty, &empty).unwrap(),
            answer(b"Technology (Western)".to_vec(), vec![]).unwrap()
        );
        assert_eq!(
            control(m, &ctx_eng, &text(b"tab_subjects".to_vec()).unwrap(), &empty, &empty).unwrap(),
            answer(b"Subjects".to_vec(), b"You do not currently have any subject nations.".to_vec()).unwrap()
        );
        assert_eq!(
            control(m, &ctx_eng, &text(b"tab_estates".to_vec()).unwrap(), &empty, &empty).unwrap(),
            answer(b"Estates".to_vec(), b"You do not currently have any estates.".to_vec()).unwrap()
        );

        let ctx_fra = World { player: crate::player::Player::Plays(fra), ..ctx_eng };
        assert_eq!(control(m, &ctx_fra, &text(b"tab_subjects".to_vec()).unwrap(), &empty, &empty).unwrap(), answer(b"Subjects".to_vec(), vec![]).unwrap());
        assert_eq!(control(m, &ctx_fra, &text(b"tab_estates".to_vec()).unwrap(), &empty, &empty).unwrap(), answer(b"Estates".to_vec(), vec![]).unwrap());
    }
}
