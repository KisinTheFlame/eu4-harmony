//! Read the siege under simulation ownership. Only the actor's ordered unit
//! identities, the artwork selection and the choice text cross to the GUI.
use super::*;
use crate::{
    commands::movement,
    domain::{units, CheckedCall, MapUnitId},
    Country,
};
use eu4_harmony_core_native::objects::{
    campaign::{
        functions::{REBEL_FACTIONS, YES},
        globals::SPECIAL_COUNTRIES,
    },
    list, Battle, BattleCountry, BattleSide, RebelFaction, RebelFactionType, Siege, Unit,
};

const GRAPHICS_VALID: usize = 0x48;
const MERGE_COMMAND: usize = 0x1d1dbd8;
const DISPLAY: usize = units::CAN_DISPLAY.rva();
const SIDE_MORALE: usize = 0x98;
const DEFENDER_MORALE: usize = 0x50;
const DEFENDER_STATUS: usize = 0x70;
const UNIT_CONDOTTIERI: usize = 0x90;
const UNIT_CONDOTTIERI_DATA: usize = 0x60;
const REBEL_TYPES_BEGIN: usize = 0x10;
static SIDE_MAX_MORALE: CheckedCall<2> = CheckedCall::direct(0x13b03db, "e8 a0 31 9c ff", "Maximum morale on the besieging side");
static HIRED_TAG: CheckedCall<2> = CheckedCall::direct(0x13afe2b, "e8 40 8d df fe", "Hiring country tag");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x13acbee, "48 8b 90 68 04 00 00", "Siege artwork owner").uses(&[Province::OWNER]),
        Point::keep(0x13ad1f2, "48 8b 98 90 18 00 00", "Siege graphical culture").uses(&[Country::GRAPHICAL_CULTURE]),
        Point::keep(0x13ad208, "ff 50 48", "Check the siege graphical culture").uses(&[GRAPHICS_VALID]),
        Point::method(0x1cb4928, GRAPHICS_VALID, YES, "A defined graphical culture"),
        Point::keep(0x13ad213, "48 83 c3 18", "Siege graphical culture key").uses(&[Country::GRAPHICS_KEY]),
        Point::keep(0x13adcc8, "44 39 a1 e0 2d 00 00", "Siege wall visibility").uses(&[Province::FORT_LEVEL]),
        Point::keep(0x13b072f, "80 79 74 00", "Assault overlay").uses(&[Siege::ASSAULT]),
        Point::keep(0x13b078a, "83 79 60 00", "Breach overlay").uses(&[reads::BREACH]),
        Point::keep(0x13af57c, "e8 9f b1 e7 fe", "Visible combat before merging").uses(&[DISPLAY]),
        Point::keep(0x13af5a6, "48 8b 58 20 48 8b 9b e8 00 00 00", "Attacking units in siege order").uses(&[Battle::SIDES, BattleSide::UNITS]),
        Point::keep(0x21aa81, "48 83 c0 20", "Siege participant stride").uses(&[BattleCountry::SIZE]),
        Point::keep(0x13af5d0, "4c 8b 33 48 8b 5b 10", "Next besieging unit").uses(&[list::ITEM, list::NEXT]),
        Point::keep(0x13af5f9, "49 8b 86 d0 00 00 00", "Besieging unit owner").uses(&[Unit::OWNER]),
        Point::keep(0x13af61d, "48 89 68 08 4c 89 60 10 c6 40 18 00", "Merge list links").uses(&[list::PREVIOUS, list::NEXT, list::REMOVED]),
        Point::keep(0x13af6b8, "c7 40 44 cf 29 00 00", "Merge units command token").uses(&[0x29cf]),
        Point::keep(0x13af6c7, "48 8d 05 0a e5 96 00", "Merge units command class").uses(&[MERGE_COMMAND]),
        Point::method(MERGE_COMMAND, 0x10, 0xd60a80, "Write merge members in order"),
        Point::method(MERGE_COMMAND, 0x20, 0xd60b70, "Read successive merge members"),
        Point::keep(0x13af6f5, "48 8b 40 20", "Besieging unit identity").uses(&[Unit::ID]),
        SIDE_MAX_MORALE.point(),
        HIRED_TAG.point(),
        Point::keep(0x13b0403, "ff 90 98 00 00 00", "Current morale on the besieging side").uses(&[SIDE_MORALE]),
        Point::keep(0x13b0457, "66 0f 6e 78 50", "Defending garrison morale").uses(&[DEFENDER_MORALE]),
        Point::keep(0x13b07a5, "48 63 48 70", "Last siege roll status").uses(&[DEFENDER_STATUS]),
        Point::keep(0x13afe0e, "ff 90 90 00 00 00", "Condottieri unit check").uses(&[UNIT_CONDOTTIERI]),
        Point::keep(0x13afe1e, "ff 50 60", "Condottieri contract").uses(&[UNIT_CONDOTTIERI_DATA]),
        Point::keep(0x13afe3b, "3b 05 63 da f8 00", "Rebel country index").uses(&[SPECIAL_COUNTRIES[0]]),
        Point::keep(0x10b456c, "49 8b 80 88 01 00 00", "Besieging rebel faction").uses(&[Unit::REBEL_FACTION]),
        Point::keep(0x13aff9a, "48 8b 81 38 01 00 00", "Occupying rebel faction").uses(&[Province::REBEL_FACTION]),
    ]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SiegeArt {
    #[default]
    Default,
    Native,
    Asian,
    Muslim,
    Indian,
    Polynesian,
    African,
}

impl SiegeArt {
    fn from_key(key: &[u8]) -> Self {
        match key {
            b"northamericagfx" | b"southamericagfx" => Self::Native,
            b"muslimgfx" => Self::Muslim,
            b"asiangfx" => Self::Asian,
            b"indiangfx" => Self::Indian,
            b"polynesiangfx" => Self::Polynesian,
            b"africangfx" => Self::African,
            _ => Self::Default,
        }
    }

    fn owner(m: &Memory, ctx: &Ctx, owner: Tag) -> GResult<Self> {
        if !owner.valid() {
            return Ok(Self::Default);
        }
        let graphics = crate::country(m, ctx, owner)?.graphical_culture(m)?;
        if graphics == 0 || m.vslot(graphics, GRAPHICS_VALID)? != m.at(YES) {
            return Ok(Self::Default);
        }
        Ok(Self::from_key(&game_string::read(m, graphics + Country::GRAPHICS_KEY)?))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SiegeView {
    pub art: SiegeArt,
    pub town_frame: Option<i32>,
    pub assault: bool,
    pub breach: bool,
    pub attacker_rebel_shield: Option<i32>,
    pub defender_rebel_shield: Option<i32>,
    pub attacker_morale: u8,
    pub defender_morale: u8,
    pub defender_status: i32,
    pub attacker_units: Box<[MapUnitId]>,
}

fn town_frame(level: i32, progress: i32) -> Option<i32> {
    (level > 0).then_some((progress / 1000 + 1).min(8) / 2)
}

fn defender_status_frame(status: u32) -> i32 {
    match status {
        1 => 6,
        2 => 2,
        3 => 3,
        4 => 4,
        5 => 5,
        6 => 7,
        _ => 1,
    }
}

fn morale_percent(value: i32, ceiling: f32) -> u8 {
    if ceiling <= 0.0 {
        return 0;
    }
    (((value as f32 / 1000.0) / ceiling) * 100.0).clamp(0.0, 100.0) as u8
}

fn rebel_shield_from_faction(m: &Memory, faction_addr: usize) -> GResult<Option<i32>> {
    let Some(faction) = RebelFaction::from_addr(faction_addr) else { return Ok(None) };
    let Some(kind) = faction.r#type(m)? else { return Ok(None) };
    Ok(Some(!m.i32(kind.addr() + RebelFactionType::IMAGE)?))
}

fn first_besieging_unit(m: &Memory, side: BattleSide) -> GResult<Option<Unit>> {
    if m.i32(side.addr() + BattleSide::COUNT)? <= 0 {
        return Ok(None);
    }
    let head = m.ptr(side.addr() + BattleSide::UNITS + list::HEAD)?;
    if head == 0 {
        return Ok(None);
    }
    Ok(Unit::from_addr(m.ptr(head + list::ITEM)?))
}

fn effective_attacker_tag(m: &Memory, base: Tag, first_unit: Option<Unit>) -> GResult<Tag> {
    let Some(unit) = first_unit else { return Ok(base) };
    if m.call(m.vslot(unit.addr(), UNIT_CONDOTTIERI)?, &[unit.addr()])? as u8 == 0 {
        return Ok(base);
    }
    let contract = m.call(m.vslot(unit.addr(), UNIT_CONDOTTIERI_DATA)?, &[unit.addr()])?;
    if contract == 0 {
        return Ok(base);
    }
    let mut hired = 0u64;
    let out = HIRED_TAG.target().call(m, [contract, &raw mut hired as usize])?;
    Ok(if out == 0 { base } else { Tag(m.u64(out)?) })
}

fn attackers(m: &Memory, side: BattleSide, actor: Tag) -> GResult<Vec<(MapUnitId, Unit)>> {
    let mut result = Vec::new();
    for unit in side.units().read(m, movement::MAX_UNITS)? {
        if unit.owner(m)?.index() == actor.index() {
            let id = movement::identity(m, unit)?.ok_or_else(|| "invalid besieging unit".to_string())?;
            result.push((id, unit));
        }
    }
    Ok(result)
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, combat: usize, page: &mut Page) -> GResult<()> {
    let siege = Siege::from_addr(combat).ok_or_else(|| "missing siege".to_string())?;
    let side = Battle::from_addr(combat).unwrap().sides().get(m, 0)?.ok_or_else(|| "missing siege attackers".to_string())?;
    let selected = attackers(m, side, page.actor)?;
    let first_unit = first_besieging_unit(m, side)?;
    let base_attacker = page.attacker.or_else(|| side.countries().read(m, 1).ok()?.first().and_then(|c| c.tag(m).ok())).unwrap_or_default();
    let attacker_tag = effective_attacker_tag(m, base_attacker, first_unit)?;
    page.attacker = Some(attacker_tag);
    let rebel_index = m.i32(m.at(SPECIAL_COUNTRIES[0]))?;
    let attacker_rebel_shield = if i32::from(attacker_tag.index()) == rebel_index {
        match first_unit {
            Some(unit) => rebel_shield_from_faction(m, m.ptr(unit.addr() + Unit::REBEL_FACTION)?)?,
            None => None,
        }
    } else {
        None
    };
    let defender_rebel_shield = if i32::from(page.controller.index()) == rebel_index {
        let faction = m.ptr(p.addr() + Province::REBEL_FACTION)?;
        if faction != 0 {
            rebel_shield_from_faction(m, faction)?
        } else {
            let db = REBEL_FACTIONS.call(m, [])?;
            let list = if db == 0 { 0 } else { m.ptr(db + REBEL_TYPES_BEGIN)? };
            let first_type = if list == 0 { 0 } else { m.ptr(list)? };
            if first_type == 0 {
                None
            } else {
                Some(!m.i32(first_type + RebelFactionType::IMAGE)?)
            }
        }
    } else {
        None
    };
    let mut max_morale = 0i32;
    SIDE_MAX_MORALE.target().call(m, [side.addr() + BattleSide::UNITS, &raw mut max_morale as usize])?;
    let mut current_morale = 0i32;
    m.call(m.vslot(side.addr(), SIDE_MORALE)?, &[side.addr(), &raw mut current_morale as usize])?;
    let ceiling = (current_morale as f32 / 1000.0).max(max_morale as f32 / 1000.0);
    let defender_raw_morale = m.i32(combat + DEFENDER_MORALE)?;
    page.siege = SiegeView {
        art: SiegeArt::owner(m, ctx, page.owner)?,
        town_frame: town_frame(p.fort_level(m)?, m.i32(p.addr() + reads::SIEGE_GAIN)?),
        assault: siege.assault(m)?,
        breach: m.i32(combat + reads::BREACH)? > 0,
        attacker_rebel_shield,
        defender_rebel_shield,
        attacker_morale: morale_percent(current_morale, ceiling),
        defender_morale: morale_percent(defender_raw_morale, ceiling),
        defender_status: defender_status_frame(m.u32(combat + DEFENDER_STATUS)?),
        attacker_units: selected.iter().map(|&(id, _)| id).collect(),
    };
    if first_unit.is_some() && attacker_tag.valid() {
        page.explain(Field::AttackerName, details::country_name(m, attacker_tag)?)?;
    }
    if page.controller.valid() {
        page.explain(Field::DefenderName, details::country_name(m, page.controller)?)?;
    }
    let local = |key: &std::ffi::CStr| game_string::localized(m, key.as_ptr() as usize);
    page.explain(Field::OpenSiegeProvince, local(c"OPEN_PROVINCE_VIEW")?)?;
    page.explain(Field::OpenSiegeUnits, local(c"OPEN_UNIT_VIEW")?)?;
    let action = Action::MergeSiegeUnits;
    if selected.len() < 2 {
        // The participant list can still include a country with no armies left.
        let mut participating = false;
        for country in side.countries().read(m, movement::MAX_UNITS)? {
            if country.tag(m)?.index() == page.actor.index() {
                participating = true;
                break;
            }
        }
        let key = if participating { c"SIEGE_MERGE_UNITS_MERGED" } else { c"SIEGE_MERGE_UNITS_DEFENDER" };
        page.choice(action, local(key)?, None)
    } else if let Some(reason) = units::merge_refusal(m, ctx.country, &selected)? {
        page.choice(action, reason, None)
    } else {
        page.choice(action, local(c"SIEGE_MERGE_UNITS")?, Some(units::merge_order(&page.siege.attacker_units)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CountryTable, NativeWorld};
    use eu4_harmony_core_native::{
        objects::campaign::classes,
        test_image::{Image, Object},
    };
    use std::ffi::CStr;

    #[test]
    fn regional_art_and_progress_match_the_siege_view() {
        for (key, expected) in [
            (b"northamericagfx".as_slice(), SiegeArt::Native),
            (b"southamericagfx", SiegeArt::Native),
            (b"asiangfx", SiegeArt::Asian),
            (b"muslimgfx", SiegeArt::Muslim),
            (b"indiangfx", SiegeArt::Indian),
            (b"polynesiangfx", SiegeArt::Polynesian),
            (b"africangfx", SiegeArt::African),
            (b"other", SiegeArt::Default),
        ] {
            assert_eq!(SiegeArt::from_key(key), expected);
        }
        assert_eq!(town_frame(0, 5000), None);
        for (progress, frame) in [(999, 0), (1000, 1), (2999, 1), (3000, 2), (6999, 3), (7000, 4), (12000, 4)] {
            assert_eq!(town_frame(1, progress), Some(frame));
        }
        assert_eq!(defender_status_frame(0), 1);
        assert_eq!(defender_status_frame(1), 6);
        assert_eq!(defender_status_frame(2), 2);
        assert_eq!(defender_status_frame(6), 7);
        assert_eq!(morale_percent(2500, 2.5), 100);
        assert_eq!(morale_percent(1250, 2.5), 50);
        assert_eq!(morale_percent(1000, 0.0), 0);
    }

    #[test]
    fn siege_commands_keep_the_actors_attacking_order_and_native_refusal() {
        use eu4_harmony_core_native::objects::campaign::functions::COUNTRY_NAME;
        const ACTOR: Tag = Tag(0x0100_0001_0041_5246);
        const OWNER: Tag = Tag(0x0100_0002_0047_4e45);
        thread_local! {
            static NAME: std::cell::UnsafeCell<[usize; game_string::OBJECT / 8]> = std::cell::UnsafeCell::new(game_string::empty());
        }
        extern "C" fn country_name(tag: &u64, _: usize, _: usize, _: usize) -> usize {
            NAME.with(|slot| {
                let ptr = slot.get() as *mut u8;
                let bytes: &[u8] = if Tag(*tag).index() == ACTOR.index() { b"France" } else { b"England" };
                unsafe { game_string::set_inline(ptr, bytes) };
                ptr as usize
            })
        }
        extern "C" fn max_morale(_: usize, out: &mut i32) -> *mut i32 {
            *out = 2000;
            out
        }
        extern "C" fn current_morale(_: usize, out: &mut i32) -> *mut i32 {
            *out = 1500;
            out
        }
        extern "C" fn not_condottieri(_: usize) -> usize {
            0
        }
        extern "C" fn localize(out: usize, key: *const std::ffi::c_char, _: usize, _: usize) -> usize {
            let translated: &[u8] = match unsafe { CStr::from_ptr(key) }.to_bytes() {
                b"OPEN_PROVINCE_VIEW" => b"province",
                b"OPEN_UNIT_VIEW" => b"units",
                b"SIEGE_MERGE_UNITS_DEFENDER" => b"defender",
                b"SIEGE_MERGE_UNITS_MERGED" => b"single",
                b"SIEGE_MERGE_UNITS" => b"merge",
                _ => b"",
            };
            unsafe { game_string::set_inline(out as *mut u8, translated) };
            out
        }
        extern "C" fn may_merge(country: &usize, list: usize, out: usize, flags: usize) -> usize {
            let m = Memory { base: 0 };
            let items = eu4_harmony_core_native::containers::items(&m, list, 4).unwrap();
            if flags != 0 || items.len() != 2 || m.u64(items[0] + Unit::ID) != Ok((9 << 32) | 54) {
                return 0;
            }
            if out != 0 {
                unsafe { game_string::set_inline(out as *mut u8, b"refusal") };
            }
            *country
        }
        extern "C" fn destroy(_: usize) {}
        let image = Image::new();
        let m = image.memory();
        image
            .i32(SPECIAL_COUNTRIES[0], 99)
            .u64(classes::ARMY + UNIT_CONDOTTIERI, m.at(0x8f450usize) as u64)
            .function(0x8f450, not_condottieri as *const ())
            .function(COUNTRY_NAME.rva(), country_name as *const ())
            .function(SIDE_MAX_MORALE.target().rva(), max_morale as *const ())
            .function(0x342f60, may_merge as *const ())
            .function(game_string::LOCALIZE_AT.rva(), localize as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let actor = Object::new(8).u64(0, 1);
        let gfx = Object::new(64).points_to(0, Object::new(80).u64(GRAPHICS_VALID, m.at(YES) as u64)).string(Country::GRAPHICS_KEY, "indiangfx");
        let owner = Object::new(Country::GRAPHICAL_CULTURE + 8).u64(Country::TAG, OWNER.0).points_to(Country::GRAPHICAL_CULTURE, gfx);
        let table = Object::new(24).points_to(16, owner);
        let ctx = Ctx {
            country: Country::from_addr(actor.at()).unwrap(),
            countries: CountryTable::from_addr(table.at()).unwrap(),
            world: NativeWorld::from_addr(table.at()).unwrap(),
            player: ACTOR,
            date: 0,
        };
        let p = Object::new(Province::SIZE).i32(Province::FORT_LEVEL, 1).i32(reads::SIEGE_GAIN, 3000);
        let participant = Object::new(BattleCountry::SIZE).u64(BattleCountry::TAG, ACTOR.0);
        let side_vtable = Object::new(SIDE_MORALE + 8).u64(SIDE_MORALE, current_morale as *const () as usize as u64);
        let capture_view = |members: &[(Tag, u64)]| {
            let armies = members
                .iter()
                .map(|&(tag, id)| {
                    let army = Object::new(Unit::REBEL_FACTION + 8).u64(0, m.at(classes::ARMY) as u64).u64(Unit::OWNER, tag.0).u64(Unit::ID, (id << 32) | 54);
                    (army, false)
                })
                .collect();
            let side = Object::new(BattleSide::COUNTRIES + 24)
                .u64(0, side_vtable.at() as u64)
                .list(BattleSide::UNITS, armies)
                .i32(BattleSide::COUNT, members.len() as i32)
                .u64(BattleSide::COUNTRIES, participant.at() as u64)
                .u64(BattleSide::COUNTRIES + 8, (participant.at() + BattleCountry::SIZE) as u64);
            let siege =
                Object::new(128).points_to(Battle::SIDES, side).i32(DEFENDER_MORALE, 2000).i32(reads::BREACH, 2).u32(DEFENDER_STATUS, 1).u8(Siege::ASSAULT, 1);
            let query = Query::selected(View::Siege, siege.at()).unwrap();
            let mut page = Page::new(query, ACTOR, ProvinceId::new(183).unwrap(), OWNER, ACTOR);
            capture(m, &ctx, Province::from_addr(p.at()).unwrap(), siege.at(), &mut page).unwrap();
            page
        };
        let members = [(ACTOR, 9), (OWNER, 2), (ACTOR, 3)];
        let page = capture_view(&members);
        assert_eq!(page.siege.art, SiegeArt::Indian);
        assert_eq!(page.siege.town_frame, Some(2));
        assert!(page.siege.breach && page.siege.assault);
        assert_eq!(page.siege.attacker_morale, 75);
        assert_eq!(page.siege.defender_morale, 100);
        assert_eq!(page.siege.defender_status, 6);
        assert_eq!(page.siege.attacker_units.len(), 2);
        assert_eq!(page.explanations[0].1.main.as_bytes(), b"France");
        assert_eq!(page.explanations[1].1.main.as_bytes(), b"France");
        assert_eq!(page.explanations[2].1.main.as_bytes(), b"province");
        assert_eq!(page.explanations[3].1.main.as_bytes(), b"units");
        assert_eq!(page.choices[0].tip.as_bytes(), b"merge");
        let command = page.choices[0].command.as_ref().unwrap();
        assert_eq!(command.action, Action::MergeSiegeUnits);
        assert_eq!(command.order, Order::Written(text("merge_units={ unit={ id=9 type=54 } unit={ id=3 type=54 } }").unwrap()));
        actor.set(0, &0usize.to_ne_bytes());
        let refused = capture_view(&members);
        assert!(refused.choices[0].command.is_none());
        assert_eq!(refused.choices[0].tip.as_bytes(), b"refusal");
        assert_eq!(capture_view(&members[..2]).choices[0].tip.as_bytes(), b"single");
        participant.set(BattleCountry::TAG, &OWNER.0.to_ne_bytes());
        let defender = capture_view(&members[1..2]);
        assert!(defender.siege.attacker_units.is_empty());
        assert_eq!(defender.choices[0].tip.as_bytes(), b"defender");
    }
}
