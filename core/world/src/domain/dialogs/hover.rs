use super::*;
use crate::domain::{self, MapUnitId, MapUnitKind, ProvinceId, ProvinceVisibility};
use eu4_harmony_core_native::{
    objects::{Adjacency, Province, ProvinceGeometry, RebelFactionType, RouteOptions, Terrain, Unit},
    points::GameFunction,
};
pub(in crate::domain) mod topbar;

const UNIT_STACK_TOOLTIP: GameFunction<2> = GameFunction::at(0xd47780);
const REBEL_NAME: GameFunction<2> = GameFunction::at(0xa91150);
const FORT_ZONE_TOOLTIP: GameFunction<2> = GameFunction::at(0x9deb40);
const ARRIVAL_DATE: GameFunction<4> = GameFunction::at(0xd51470);
pub(super) const FORMAT_DATE: GameFunction<3> = GameFunction::at(0x6e5830);
const PROVINCE_UNIT_WEIGHT: GameFunction<3> = GameFunction::at(0xd4dfe0);
const UNIT_SELF_WEIGHT: GameFunction<2> = GameFunction::at(0xd46d50);
const LEADER_REDUCES_WEIGHT: GameFunction<1> = GameFunction::at(0xd40780);
const SELECTABLE: usize = 0x10;
const REBEL_CONTROLLER: usize = 0x128;
const REBEL_DISPLAY: usize = eu4_harmony_core_native::objects::RebelFaction::DISPLAY;
const CONTACTS: usize = 0x38;
const CONTACT_COUNT: usize = 0x14;
const PORT_SEA_ZONE: usize = 0x28;
const COUNTRY_CORES: usize = 0x1378;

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
    ]);
    points
}

pub(super) static MODE_TEXT: domain::CheckedCall<3> = domain::CheckedCall::direct(0x82395f, "e8 1c ec ff ff", "map mode title or description");
pub(super) static RANK_TEXT: domain::CheckedCall<3> = domain::CheckedCall::direct(0xb83d01, "e8 4a b4 83 ff", "country rank and government tooltip");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MapTarget {
    Province(ProvinceId),
    Stack { province: ProvinceId, unit: u64, fleet: bool },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Hover {
    Mode { number: i32, shortcut: bool },
    Map { target: MapTarget, mode: i32, selected: Option<MapUnitId> },
    Shield { index: i32 },
    Control { name: GameText, def_main: GameText, def_delayed: GameText },
}

impl Hover {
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
}

fn trim_tooltip_bytes(bytes: &[u8]) -> &[u8] {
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
                denied.extend_from_slice(b"\xa7!");
                line(main, &denied);
            } else {
                line(main, &game_string::unformatted(m, "ARMY_ACCESS")?);
            }
            main.extend_from_slice(&reason);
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
        return answer(game_string::unformatted(m, "TERRA_INCOGNITA")?, vec![]);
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
        return answer(game_string::unformatted(m, "IMPASSABLE")?, vec![]);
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

fn named_key(name: &str) -> Option<&'static str> {
    Some(match name {
        "closebutton" => "CLOSE",
        "category_button_map" => "CATEGORY_MAP",
        "category_button_political" => "CATEGORY_POLITICAL",
        "category_button_economical" => "CATEGORY_ECONOMICAL",
        "category_button_geographical" => "CATEGORY_GEOGRAPHICAL",
        "add_mapmode_button" => "ADD_MAPMODE_TT",
        "remove_mapmode_button" => "REMOVE_MAPMODE_TT",
        "more_mapmodes_locked" => "LOCK_MORE_MAPMODES",
        "zoom_in" => "ZOOM_IN",
        "zoom_out" => "ZOOM_OUT",
        "button_outliner" | "tablet_outliner_button" => "BUTTON_OUTLINER_IRO",
        "button_outliner_options" => "BUTTON_OUTLINER_OPTIONS",
        "ledger_relations" => "LEDGER_RELATIONS",
        "button_home" => "M_HOME_BUTTON",
        "button_gotofocus" => "M_FOCUS_BUTTON",
        "button_goto" => "M_GOTO_BUTTON",
        "GotoButton" => "GOTO",
        "msg_combat" => "SIDEMENU_msg_combat",
        "msg_diplo" => "SIDEMENU_msg_diplo",
        "msg_trade" => "SIDEMENU_msg_trade",
        "msg_government" => "SIDEMENU_msg_government",
        "msg_event" => "SIDEMENU_msg_event",
        "menu_button" => "M_MENU_BUTTON",
        "ledger_button" => "M_LEDGER_BUTTON",
        "history_button" => "M_HISTORY_BUTTON",
        "observer_select_country" => "OBSERVER_SELECT_COUNTRY",
        "observer_unselect" => "OBSERVER_UNSELECT",
        "hotjoin_request_check_accept" => "ACCEPT",
        "hotjoin_request_check_decline" => "DECLINE",
        "button_clear" => "MESSAGE_CLEAR_BUTTON_TOOLTIP",
        "button_search" => "MESSAGE_SEARCH_BUTTON_TOOLTIP",
        "search_edit" | "header_search" => "MESSAGE_SEARCH_TOOLTIP",
        "tab_court" => "HEADER_COURT",
        "tab_government" => "HEADER_GOVERNMENT",
        "tab_diplomacy" => "HEADER_DIPLOMACY",
        "tab_economy" => "HEADER_ECONOMY",
        "tab_trade" => "HEADER_TRADE",
        "tab_technology" => "HEADER_TECHNOLOGY",
        "tab_ideas" => "HEADER_IDEAS",
        "tab_missions" => "HEADER_MISSIONS",
        "tab_decisions" => "HEADER_DECISIONS",
        "tab_stability" => "HEADER_STABILITY",
        "tab_religion" => "HEADER_RELIGION",
        "tab_military" => "HEADER_MILITARY",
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

fn control(m: &Memory, ctx: &World, name: &GameText, def_main: &GameText, def_delayed: &GameText) -> GResult<Snapshot> {
    let name = std::str::from_utf8(name.as_bytes()).unwrap_or_default();
    if let Some(tip) = topbar::read(m, ctx, name)? {
        return Ok(tip);
    }
    if let Some(key) = named_key(name) {
        let delayed = if name == "observer_select_country" { game_string::unformatted(m, "OBSERVER_SELECT_COUNTRY_D")? } else { vec![] };
        return trimmed_answer(game_string::unformatted(m, key)?, delayed);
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
        for name in ["next", "cancel", "close", "close_button", "back_button", "icon_score_rank"] {
            assert_eq!(named_key(name), None);
        }
        assert_eq!(named_key("closebutton"), Some("CLOSE"));
        assert_eq!(named_key("GotoButton"), Some("GOTO"));
        assert_eq!(named_key("button_goto"), Some("M_GOTO_BUTTON"));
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
}
