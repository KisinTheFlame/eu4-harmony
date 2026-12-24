use super::*;
use crate::domain::{self, ProvinceId, ProvinceVisibility};
use eu4_harmony_core_native::{
    objects::{ProvinceGeometry, RebelFactionType, Terrain},
    points::GameFunction,
};
pub(in crate::domain) mod topbar;

const UNIT_STACK_TOOLTIP: GameFunction<2> = GameFunction::at(0xd47780);
const REBEL_NAME: GameFunction<2> = GameFunction::at(0xa91150);
const SELECTABLE: usize = 0x10;
const REBEL_CONTROLLER: usize = 0x128;
const REBEL_DISPLAY: usize = eu4_harmony_core_native::objects::RebelFaction::DISPLAY;
const CONTACTS: usize = 0x38;
const CONTACT_COUNT: usize = 0x14;

pub(super) fn points() -> Vec<Point> {
    let mut points = topbar::points();
    points.extend([
        Point::keep(UNIT_STACK_TOOLTIP, "48 8b c4 48 89 58 18 48 89 50 10 48 89 48 08 55", "Map unit stack tooltip"),
        Point::keep(REBEL_NAME, "40 53 48 83 ec 50 48 8b da 33 c0 89 44 24 20 48", "Rebel type name tooltip"),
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
    Map { target: MapTarget, mode: i32 },
    Shield { index: i32 },
    Control { name: GameText, def_main: GameText, def_delayed: GameText },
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

fn map(m: &Memory, ctx: &World, target: MapTarget, mode: i32) -> GResult<Snapshot> {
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
    if g.terrain(m)? & ProvinceGeometry::LAND != 0 {
        let owner = p.owner(m)?;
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
    answer(main, vec![])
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
        Hover::Map { target, mode } => map(m, ctx, *target, *mode),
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
        let hover = |unit, fleet| map(m, &ctx, MapTarget::Stack { province: ProvinceId::new(1).unwrap(), unit, fleet }, 1).unwrap();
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
        let q = Query::Hover { target: Hover::Map { target: MapTarget::Province(ProvinceId::new(183).unwrap()), mode: 1 }, modifiers: Modifiers::default() };
        assert_eq!(q.variable_bytes(), 0);
        assert_eq!(answer(vec![1; 12], vec![2; 7]).unwrap().variable_bytes(), 19);
    }
}
