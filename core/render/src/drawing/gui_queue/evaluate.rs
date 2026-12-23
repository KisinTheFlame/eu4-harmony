//! The event scope is a private copy. Evaluate scripts and resolve destinations
//! here, leaving sprite lookup and control layout to the GUI thread.
use super::{game_string, GameFunction, Memory, Point, Result};
use crate::drawing::publication::{GameText, HoverContent, ProvinceId};
use eu4_harmony_core_native::objects::{
    campaign::{
        event_text,
        functions::{EVENT_DESCRIPTION_KEY, EVENT_OPTION_OPEN},
    },
    world::scope,
    Country, Event, EventWindow,
};
use eu4_harmony_core_world::{
    domain::dialogs::finder::{self, Destination},
    province_array, world_context_any, World,
};

const EFFECTS: GameFunction<4> = GameFunction::at(0x6ee110);
const WINDOW_PROVINCE: GameFunction<2> = GameFunction::at(0x6effd0);
const HAS_PROVINCE: GameFunction<2> = GameFunction::at(0x10b9a30);
const OPTION_PROVINCE: GameFunction<2> = GameFunction::at(0x6f6d00);
const GOTO: usize = 0x854;
const PICTURES: usize = 0x820;
const PICTURE_COUNT: usize = 0x82c;
const PICTURE_NAME: usize = 0x10;
const PICTURE_CATEGORY: usize = 0x830;
const TRIGGERS: usize = 0x38;
const TRIGGER_COUNT: usize = 0x44;
const TEST: usize = 0x30;
const CULTURE_NAME: usize = 0x48;
const COUNTRY_GRAPHICS: usize = 0x1898;
const CULTURE_GRAPHICS: usize = 0x3d0;
const CULTURE_ALTERNATE: usize = 0x3d8;
const RELIGION_NAME: usize = 0x90;
const CULTURE_GROUP: usize = 0x88;
const GROUP_NAME: usize = 0x38;
const GROUP_GRAPHICS: usize = 0x28;
const GROUP_ALTERNATE: usize = 0x30;
const RELIGION_GROUP: usize = 0xd8;
const GRAPHICS_NAME: usize = 0x18;

const MAX_OPTIONS: usize = 256;
const MAX_PICTURES: i32 = 4096;
const MAX_TRIGGERS: i32 = 65536;
const MAX_PICTURE_CANDIDATES: usize = 13;
const MISSING: &[u8] = b"Missing Localisation!";

#[derive(Clone, Copy)]
pub(super) struct Target {
    pub(super) province: ProvinceId,
    pub(super) dest: Destination,
}

pub(super) struct EvaluatedOption {
    pub(super) option_index: u32,
    pub(super) label: Vec<u8>,
    pub(super) has_goto: bool,
    pub(super) option_goto: Option<Target>,
    pub(super) tooltip: Option<HoverContent>,
}

pub(super) struct EvaluatedEvent {
    pub(super) title: Vec<u8>,
    pub(super) picture_candidates: Box<[Vec<u8>]>,
    pub(super) description: Vec<u8>,
    pub(super) window_goto: Option<Target>,
    pub(super) options: Box<[EvaluatedOption]>,
    pub(super) first_visible_option: i32,
}

fn target(m: &Memory, world: &World, raw: usize) -> Option<Target> {
    let province = ProvinceId::new(raw as u32)?;
    let p = province_array(m, world.world).ok()?.get(province.get() as usize)?;
    let dest = finder::position(m, world, p).ok()??;
    Some(Target { province, dest })
}

fn picture(m: &Memory, event: Event, scope: usize) -> Result<Vec<u8>> {
    let count = m.i32(event.addr() + PICTURE_COUNT)?;
    if count == 0 {
        return Ok(Vec::new());
    }
    if !(1..=MAX_PICTURES).contains(&count) {
        return Err("invalid event picture count".into());
    }
    let pictures = m.ptr(event.addr() + PICTURES)?;
    'picture: for i in 0..count as usize {
        let entry = m.ptr(pictures + i * 8)?;
        let triggers = m.ptr(entry + TRIGGERS)?;
        let len = m.i32(entry + TRIGGER_COUNT)?;
        if !(0..=MAX_TRIGGERS).contains(&len) {
            return Err("invalid event picture trigger count".into());
        }
        for j in 0..len as usize {
            let trigger = m.ptr(triggers + j * 8)?;
            if m.call(m.vslot(trigger, TEST)?, &[trigger, scope])? as u8 == 0 {
                continue 'picture;
            }
        }
        return game_string::read(m, entry + PICTURE_NAME);
    }
    game_string::read(m, m.ptr(pictures)? + PICTURE_NAME)
}

fn candidate(mut prefix: Vec<u8>, base: &[u8]) -> Vec<u8> {
    if !prefix.is_empty() {
        prefix.push(b'_');
    }
    prefix.extend_from_slice(base);
    prefix
}

// The native search tries each prefix separately. An empty prefix is a
// lookup of the base name, including when it occurs before the final entry.
fn pictures(m: &Memory, world: &World, event: Event, base: Vec<u8>) -> Result<Box<[Vec<u8>]>> {
    let mut out = Vec::with_capacity(MAX_PICTURE_CANDIDATES);
    let mut add = |prefix| out.push(candidate(prefix, &base));
    add(event.number(m)?.to_string().into_bytes());
    let category = game_string::read(m, event.addr() + PICTURE_CATEGORY)?;
    if !category.is_empty() {
        add(category);
    }
    let tag = world.player.seen_as();
    add(tag.letters().to_vec());
    let country = match usize::try_from(tag.index()) {
        Ok(i) => world.countries.get(m, i)?,
        Err(_) => None,
    };
    if let Some(country) = country {
        let culture = country.primary_culture(m)?;
        if let Some(c) = culture {
            add(game_string::read(m, c.addr() + CULTURE_NAME)?);
        }
        add(game_string::read(m, country.addr() + COUNTRY_GRAPHICS)?);
        if let Some(c) = culture {
            add_graphics(m, c.addr(), &[CULTURE_GRAPHICS, CULTURE_ALTERNATE], &mut add)?;
        }
        let religion = country.state_religion(m)?;
        if let Some(r) = religion {
            add(game_string::read(m, r.addr() + RELIGION_NAME)?);
        }
        if let Some(c) = culture {
            let group = m.ptr(c.addr() + CULTURE_GROUP)?;
            if group != 0 {
                add(game_string::read(m, group + GROUP_NAME)?);
                add_graphics(m, group, &[GROUP_GRAPHICS, GROUP_ALTERNATE], &mut add)?;
            }
        }
        if let Some(r) = religion {
            add_graphics(m, r.addr(), &[RELIGION_GROUP], &mut add)?;
        }
    }
    out.push(base);
    Ok(out.into_boxed_slice())
}

fn add_graphics(m: &Memory, at: usize, fields: &[usize], mut add: impl FnMut(Vec<u8>)) -> Result<()> {
    for field in fields {
        let graphics = m.ptr(at + field)?;
        if graphics != 0 {
            add(game_string::read(m, graphics + GRAPHICS_NAME)?);
        }
    }
    Ok(())
}

fn localized(m: &Memory, scope: usize, key: &[u8], missing: &[u8]) -> Result<Vec<u8>> {
    let text = event_text(m, scope, key)?;
    Ok(if text == key { missing.to_vec() } else { text })
}

fn reset_cursors(m: &Memory, at: usize) -> Result<()> {
    let seed = m.u32(at + scope::SEED)?.to_le_bytes();
    m.write(at + scope::FIRST_CURSOR, &seed)?;
    m.write(at + scope::SECOND_CURSOR, &seed)
}

fn effects(m: &Memory, event: Event, scope: usize, index: u32) -> Result<Vec<u8>> {
    game_string::written(m, |out| EFFECTS.call(m, [event.addr(), out, scope, index as usize])).map(|(_, text)| text)
}

fn description(mut text: Vec<u8>, mut immediate: Vec<u8>) -> Vec<u8> {
    fn recolor(bytes: &mut [u8], codes: &[u8]) {
        for i in 1..bytes.len() {
            if bytes[i - 1] == 0xa7 && codes.contains(&bytes[i]) {
                bytes[i] = b'b';
            }
        }
    }
    recolor(&mut text, b"W");
    if immediate.len() > 1 {
        recolor(&mut immediate, b"WRGY");
        text.extend_from_slice(b"\n\n");
        text.append(&mut immediate);
    }
    text
}

fn tooltip(m: &Memory, event: Event, scope: usize, index: u32) -> Result<Option<HoverContent>> {
    reset_cursors(m, scope)?;
    reset_cursors(m, m.ptr(scope + scope::FROM)?)?;
    let tip = effects(m, event, scope, index)?;
    Ok(GameText::from_vec(tip).ok().filter(|text| !text.is_empty()).map(|text| HoverContent::new(text, GameText::empty())))
}

pub(super) fn evaluate(m: &Memory, event: usize, scope: usize) -> Result<EvaluatedEvent> {
    let event = Event::from_addr(event).ok_or("missing event")?;
    let world = world_context_any(m).map_err(|e| e.message)?;
    let title = localized(m, scope, &event.title().read(m)?, MISSING)?;
    let picture_candidates = pictures(m, &world, event, picture(m, event, scope)?)?;
    let (_, key) = game_string::written(m, |out| EVENT_DESCRIPTION_KEY.call(m, [event.addr(), out, scope]))?;
    let text = localized(m, scope, &key, MISSING)?;
    reset_cursors(m, scope)?;
    let description = description(text, effects(m, event, scope, u32::MAX)?);
    let window_goto = if m.i32(event.addr() + GOTO)? != 0 { target(m, &world, WINDOW_PROVINCE.call(m, [event.addr(), scope])?) } else { None };

    let mut options = Vec::new();
    for (index, slot) in event.options().slots(m, MAX_OPTIONS)?.into_iter().enumerate() {
        let option = slot.ok_or("missing event option")?;
        if EVENT_OPTION_OPEN.call(m, [option.addr(), scope])? as u8 == 0 {
            continue;
        }
        let label = localized(m, scope, &option.name().read(m)?, b"Missing Localization!")?;
        let has_goto = HAS_PROVINCE.call(m, [option.addr(), scope])? as u8 != 0;
        let option_goto = if has_goto { target(m, &world, OPTION_PROVINCE.call(m, [option.addr(), scope])?) } else { None };
        options.push(EvaluatedOption { option_index: index as u32, label, has_goto, option_goto, tooltip: None });
    }
    // Hover resets the two scopes' cursors. Finish all visibility and label
    // evaluation first so an earlier option cannot affect the following one.
    for option in &mut options {
        option.tooltip = tooltip(m, event, scope, option.option_index)?;
    }
    let first_visible_option = options.first().map_or(-1, |option| option.option_index as i32);
    Ok(EvaluatedEvent { title, picture_candidates, description, window_goto, options: options.into_boxed_slice(), first_visible_option })
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(EFFECTS, "40 53 48 81 ec 90 00 00 00 48 8b da 45 85 c9 79 5f", "format immediate or option effects"),
        Point::keep(WINDOW_PROVINCE, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "resolve event province"),
        Point::keep(HAS_PROVINCE, "48 83 ec 28 e8 c7 d2 63 ff 85 c0 0f 95 c0 48 83 c4 28 c3", "check option province"),
        Point::keep(OPTION_PROVINCE, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55 41 56", "resolve event option province"),
        Point::keep(0x10bb3c2, "83 b8 54 08 00 00 00", "event province selector").uses(&[GOTO]),
        Point::keep(0x10ba3e6, "49 63 85 2c 08 00 00", "event picture count").uses(&[PICTURE_COUNT]),
        Point::keep(0x10ba420, "49 8b 85 20 08 00 00 48 8b 0c f0 48 8b 59 38 48 63 41 44", "event pictures and their triggers").uses(&[
            PICTURES,
            TRIGGERS,
            TRIGGER_COUNT,
        ]),
        Point::keep(0x10ba449, "ff 50 30", "evaluate a picture trigger").uses(&[TEST]),
        Point::keep(0x10ba472, "48 83 c2 10", "event picture name").uses(&[PICTURE_NAME]),
        Point::keep(0x10ba598, "48 81 c2 30 08 00 00", "event picture category").uses(&[PICTURE_CATEGORY]),
        Point::keep(0x10ba75e, "48 8b 81 28 12 00 00", "event picture culture").uses(&[Country::PRIMARY_CULTURE]),
        Point::keep(0x10ba76a, "48 83 c0 48", "event picture culture name").uses(&[CULTURE_NAME]),
        Point::keep(0x10ba7e7, "49 81 c0 98 18 00 00", "event picture country graphics").uses(&[COUNTRY_GRAPHICS]),
        Point::keep(0x10ba83b, "48 8b 80 d0 03 00 00 48 85 c0 74 33 4c 8d 40 18", "event picture culture graphics").uses(&[CULTURE_GRAPHICS, GRAPHICS_NAME]),
        Point::keep(0x10ba898, "48 8b 80 d8 03 00 00 48 85 c0 74 33 4c 8d 40 18", "event picture alternate culture graphics")
            .uses(&[CULTURE_ALTERNATE, GRAPHICS_NAME]),
        Point::keep(0x10ba8e9, "4c 8b 81 30 0f 00 00", "event picture religion").uses(&[Country::STATE_RELIGION]),
        Point::keep(0x10ba8f5, "49 81 c0 90 00 00 00", "event picture religion name").uses(&[RELIGION_NAME]),
        Point::keep(0x10ba949, "48 8b 80 88 00 00 00 48 85 c0 74 33 4c 8d 40 38", "event picture culture group").uses(&[CULTURE_GROUP, GROUP_NAME]),
        Point::keep(0x10ba9b2, "48 8b 40 28 48 85 c0 74 33 4c 8d 40 18", "event picture group graphics").uses(&[GROUP_GRAPHICS, GRAPHICS_NAME]),
        Point::keep(0x10baa18, "48 8b 40 30 48 85 c0 74 33 4c 8d 40 18", "event picture alternate group graphics").uses(&[GROUP_ALTERNATE, GRAPHICS_NAME]),
        Point::keep(0x10baa72, "48 8b 80 d8 00 00 00 48 85 c0 74 33 4c 8d 40 18", "event picture religion group").uses(&[RELIGION_GROUP, GRAPHICS_NAME]),
        Point::keep(0x10bad52, "41 8b 87 88 00 00 00 41 89 87 8c 00 00 00 41 89 87 90 00 00 00", "restart event scope cursors before immediate effects")
            .uses(&[EventWindow::SCOPE + scope::SEED, EventWindow::SCOPE + scope::FIRST_CURSOR, EventWindow::SCOPE + scope::SECOND_CURSOR]),
        Point::keep(0x10bfda1, "8b 46 38 89 46 3c 89 46 40 48 8b 4e 18 8b 41 38 89 41 3c 89 41 40", "restart option tooltip scope cursors").uses(&[
            scope::SEED,
            scope::FIRST_CURSOR,
            scope::SECOND_CURSOR,
            scope::FROM,
        ]),
        Point::keep(0x10bad84, "83 fb 01 0f 8e 89 02 00 00", "minimum length for immediate effects"),
        Point::keep(0x1c44a6c, "a7 57 00", "event text white"),
        Point::keep(0x1c420dc, "a7 52 00", "event effects red"),
        Point::keep(0x1c420d8, "a7 47 00", "event effects green"),
        Point::keep(0x1c32a10, "a7 59 00", "event effects yellow"),
        Point::keep(0x1cb7ac0, "a7 62 00", "event text replacement color"),
        Point::keep(0x1c49e70, "0a 0a 00", "event effects paragraph break"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_effects_use_a_separate_paragraph_and_color_rules() {
        assert_eq!(description(b"\xa7WTitle\xa7Y".to_vec(), b"x".to_vec()), b"\xa7bTitle\xa7Y");
        assert_eq!(description(b"\xa7R".to_vec(), b"\xa7W\xa7R\xa7G\xa7Y\xa7!".to_vec()), b"\xa7R\n\n\xa7b\xa7b\xa7b\xa7b\xa7!");
    }

    #[test]
    fn picture_prefixes_follow_native_priority_through_the_plain_name() {
        use eu4_harmony_core_native::test_image::Object;
        use eu4_harmony_core_world::{player::Player, CountryTable, NativeWorld, Tag};
        let m = &Memory { base: 0 };
        let event = Object::new(GOTO).u32(Event::NUMBER, 77).string(PICTURE_CATEGORY, "category");
        let graphics = |name| Object::new(GRAPHICS_NAME + 32).string(GRAPHICS_NAME, name);
        let group = Object::new(GROUP_NAME + 32).string(GROUP_NAME, "cg").points_to(GROUP_GRAPHICS, graphics("g1")).points_to(GROUP_ALTERNATE, graphics("g2"));
        let culture = Object::new(CULTURE_ALTERNATE + 8)
            .string(CULTURE_NAME, "culture")
            .points_to(CULTURE_GROUP, group)
            .points_to(CULTURE_GRAPHICS, graphics("c1"))
            .points_to(CULTURE_ALTERNATE, graphics("c2"));
        let religion = Object::new(RELIGION_GROUP + 8).string(RELIGION_NAME, "faith").points_to(RELIGION_GROUP, graphics("rg"));
        let country = Object::new(COUNTRY_GRAPHICS + 32)
            .string(COUNTRY_GRAPHICS, "country")
            .points_to(Country::PRIMARY_CULTURE, culture)
            .points_to(Country::STATE_RELIGION, religion);
        let table = Object::new(16).points_to(8, country);
        let world = Object::new(8);
        let ctx = World {
            world: NativeWorld::from_addr(world.at()).unwrap(),
            date: 0,
            countries: CountryTable::from_addr(table.at()).unwrap(),
            player: Player::Observes { own: Tag::default(), in_view: Some(Tag(u64::from_le_bytes(*b"FRA\0\x01\0\0\x01"))) },
        };
        let names = pictures(m, &ctx, Event::from_addr(event.at()).unwrap(), b"x".to_vec()).unwrap();
        let expected = ["77_x", "category_x", "FRA_x", "culture_x", "country_x", "c1_x", "c2_x", "faith_x", "cg_x", "g1_x", "g2_x", "rg_x", "x"];
        assert_eq!(names.len(), MAX_PICTURE_CANDIDATES);
        assert!(names.iter().map(Vec::as_slice).eq(expected.map(str::as_bytes)));
    }
}
