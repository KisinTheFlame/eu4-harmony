use super::*;
use crate::{power, CountryTable, NativeWorld};
use eu4_harmony_core_native::{
    objects::{
        campaign::{functions::COUNTRY_NAME, globals},
        Map, ProvinceGeometry,
    },
    test_image::{Image, Object},
};

const ACTOR: Tag = Tag(0x0100_0001_0041_5246);
const SENDER: Tag = Tag(0x0100_0002_0047_4e45);

fn image() -> Image {
    extern "C" fn no() -> usize {
        0
    }
    extern "C" fn yes() -> usize {
        1
    }
    extern "C" fn lookup(out: usize, key: *const std::ffi::c_char, values: usize, count: usize) -> usize {
        let key = unsafe { CStr::from_ptr(key) }.to_bytes();
        let value = |i: usize| unsafe { game_string::text((values + i * game_string::VALUE + game_string::VALUE_TEXT) as *const u8) };
        let result: &[u8] = match (key, count) {
            (b"MINORITY_EXPULSION_WORKING" | b"COLONIST_ARRIVAL_DATE" | b"PROVINCE_MIGRATE_TOOLTIP", 1) => value(0),
            (b"COLONIST_TRAVELING" | b"COLONIST_WORKINGNAME", 3) if value(0) == b"Colonist" && value(1) == b"England" && value(2) == b"Target" => {
                if key == b"COLONIST_TRAVELING" {
                    b"\tTraveling "
                } else {
                    b"\rWorking\n"
                }
            }
            (b"COLONIST_WORKING", 0) => b"working",
            (b"CONFIRM_ABANDON_COLONY", 0) => b"Abandon Colony",
            (b"CONFIRM_ABANDON_COLONY_DESC", 0) => b"Lose progress?",
            (b"CONFIRM_MIGRATE_TEXT", 1) => b"move?",
            (b"MIGRATE_PROVINCE_COST", 2) => b"cost",
            (b"ADD_TRIBAL_LAND_DESC", 2) => b"details",
            (b"CONFIRM_CANCEL_ADD_TRIBAL_LAND_ABANDON_DESC", 2) => b"lose land",
            (b"CONFIRM_CANCEL_ADD_TRIBAL_LAND_DESC", 2) => b"claim",
            _ => b"",
        };
        unsafe { game_string::set_inline(out as *mut u8, result) };
        out
    }
    let image = Image::new();
    image
        .function(game_string::LOCALIZE_AT.rva(), lookup as *const ())
        .function(game_string::VALUE_NEW.rva(), no as *const ())
        .function(game_string::VALUE_DESTROY.rva(), no as *const ())
        .function(game_string::DESTROY_AT.rva(), no as *const ())
        .function(SETTLED.target().rva(), no as *const ())
        .function(REFORMS.target().rva(), yes as *const ())
        .function(MIGRATORY.target().rva(), no as *const ())
        .function(NOMAD.target().rva(), no as *const ())
        .function(ADD.target().rva(), yes as *const ())
        .function(DISCONNECTED.target().rva(), no as *const ())
        .function(power::ABOUT_PROVINCE.rva(), no as *const ())
        .function(power::COST.rva(), yes as *const ());
    image
}

fn page(p: Province) -> Page {
    let query = Query::selected(View::Colony, p.addr()).unwrap();
    let mut page = Page::new(query, ACTOR, ProvinceId::new(2).unwrap(), Tag::NONE, Tag::NONE);
    page.put(Field::Name, b"Target").unwrap();
    page
}

fn context(country: &Object, world: &Object) -> Ctx {
    Ctx {
        country: Country::from_addr(country.at()).unwrap(),
        countries: CountryTable::from_addr(country.at()).unwrap(),
        world: NativeWorld::from_addr(world.at()).unwrap(),
        date: 0,
        player: ACTOR,
    }
}

#[test]
fn only_the_owner_can_abandon_with_a_country_message_confirmation() {
    let id = ProvinceId::new(2).unwrap();
    assert!(abandon(ACTOR, Tag::NONE, id).is_none());
    assert!(abandon(ACTOR, Tag(ACTOR.0 + (1 << 32)), id).is_none());
    let written = abandon(ACTOR, Tag(ACTOR.0 ^ 1), id);
    assert_eq!(written.as_deref(), Some(r#"abandon_colony={ country="FRA" location=2 }"#));
    let mut result = page(Province::from_addr(1).unwrap());
    for action in [Action::AbandonColony, Action::Migrate, Action::AddTribalLand] {
        assert!(result.choice(action, [], Some("order".into())).is_err());
    }
    let prompt = ConfirmPrompt::country_message(text("Abandon Colony").unwrap(), text("Lose progress?").unwrap());
    result.offer(Action::AbandonColony, Tip::default(), written, Some(prompt.clone())).unwrap();
    assert_eq!(result.choices[0].confirm.as_ref(), Some(&prompt));
    assert!(result.choices[0].confirm.as_ref().unwrap().is_country_message());
}

#[test]
fn the_home_link_requires_arrival_and_an_exact_live_slot() {
    extern "C" fn home(province: &usize) -> usize {
        *province
    }
    extern "C" fn remaining() -> usize {
        7
    }
    extern "C" fn progress(_: usize, value: &mut i32) -> usize {
        *value = 500;
        value as *mut i32 as usize
    }
    extern "C" fn progress_tip(_: usize, out: usize, _: usize) -> usize {
        unsafe {
            game_string::set_inline(out as *mut u8, b"\r\nHalf way ");
            game_string::set_inline((out + game_string::OBJECT) as *mut u8, b" \tDay\n2\r\n");
        }
        out
    }
    extern "C" fn country_name(tag: &u64, _: usize, _: usize, _: usize) -> usize {
        thread_local! {
            static ENGLAND: Object = Object::new(game_string::OBJECT).string(0, "England");
        }
        if *tag == SENDER.0 {
            ENGLAND.with(Object::at)
        } else {
            0
        }
    }
    let image = image();
    image
        .function(HOME.target().rva(), home as *const ())
        .function(REMAINING.target().rva(), remaining as *const ())
        .function(COUNTRY_NAME.rva(), country_name as *const ());
    let provinces = Object::new(3 * Province::SIZE).points_to(Province::SIZE + Province::GEOMETRY, Object::new(64).string(ProvinceGeometry::NAME, "Home"));
    let first = provinces.at();
    let map = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, first as u64).u64(Map::PROVINCES + 8, (first + 3 * Province::SIZE) as u64);
    image.u64(globals::MAP, map.at() as u64);
    let world = Object::new(NativeWorld::PROVINCES + 8).u64(NativeWorld::PROVINCES, first as u64);
    let ctx = context(&world, &world);
    let job = Object::new(ENVOY + 8)
        .points_to(0, Object::new(construction::COMPLETION + 8).u64(construction::COMPLETION, progress as *const () as u64))
        .points_to(Construction::DESCRIPTION, Object::new(construction::PROGRESS_TIP + 8).u64(construction::PROGRESS_TIP, progress_tip as *const () as u64))
        .u64(Construction::COUNTRY, SENDER.0)
        .points_to(ENVOY, Object::new(NAME + 32).string(NAME, "Colonist"));
    let p = Province::from_addr(first + 2 * Province::SIZE).unwrap();
    let m = image.memory();
    let home = first + Province::SIZE;
    for (arrived, reference, expected, status) in [
        (false, home, None, "7"),
        (true, 0, None, "working"),
        (true, first, None, "working"),
        (true, home + 1, None, "working"),
        (true, first + 3 * Province::SIZE, None, "working"),
        (true, home, ProvinceId::new(1), "Home"),
    ] {
        provinces.set(2 * Province::SIZE, &reference.to_ne_bytes());
        let mut result = page(p);
        envoy(m, &ctx, p, &mut result, Construction::from_addr(job.at()).unwrap(), arrived).unwrap();
        assert_eq!(result.colony.home, expected);
        assert_eq!(result.colony.progress, Some(50));
        assert!(result.values.iter().any(|(f, v)| *f == Field::ColonistName && v.as_bytes() == b"Colonist"));
        assert!(result.values.iter().any(|(f, v)| *f == Field::ColonistStatus && v.as_bytes() == status.as_bytes()));
        let tip = |field| &result.explanations.iter().find(|(f, _)| *f == field).unwrap().1;
        assert_eq!(tip(Field::ColonistName).main.as_bytes(), if arrived { "Working" } else { "Traveling" }.as_bytes());
        assert_eq!(tip(Field::ColonistProgress).main.as_bytes(), b"Half way");
        assert_eq!(tip(Field::ColonistProgress).delayed.as_bytes(), b"Day\n2");
    }
}

#[test]
fn migration_writes_province_before_tag_and_shows_each_nonzero_cost() {
    extern "C" fn costs(_: usize, _: usize, adm: &mut i32, _: usize, mil: &mut i32, _: usize) {
        *adm = 3;
        *mil = 9;
    }
    extern "C" fn allowed(_: usize, _: usize, a: usize, b: usize, c: usize, out: usize) -> usize {
        usize::from((a, b, c) == (0, 0, 0) && out != 0)
    }
    let image = image();
    image.function(MIGRATION_COST.target().rva(), costs as *const ()).function(MIGRATE.target().rva(), allowed as *const ());
    let country = Object::new(Country::STATES + 16);
    let provinces = Object::new(3 * Province::SIZE);
    let first = provinces.at();
    let map = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, first as u64).u64(Map::PROVINCES + 8, (first + 3 * Province::SIZE) as u64);
    image.u64(globals::MAP, map.at() as u64);
    let world = Object::new(NativeWorld::PROVINCES + 8).u64(NativeWorld::PROVINCES, first as u64);
    let ctx = context(&country, &world);
    let p = Province::from_addr(first + 2 * Province::SIZE).unwrap();
    let mut result = page(p);
    migrate(image.memory(), &ctx, p, &mut result, 1).unwrap();
    let choice = result.choices.pop().unwrap();
    assert_eq!(choice.action, Action::Migrate);
    assert_eq!(choice.tip.as_bytes(), b"Target");
    assert_eq!(choice.delayed.as_bytes(), b"costcost");
    assert_eq!(choice.confirm.unwrap().body.as_bytes(), b"move?costcost");
    assert_eq!(choice.command.unwrap().order, Order::Written(text(r#"migrate={ members={ dummy=2 dummy="FRA" } }"#).unwrap()));
}

#[test]
fn claiming_disconnected_land_requires_the_alternate_warning() {
    extern "C" fn disconnected(_: usize, id: usize) -> usize {
        usize::from(id == 2)
    }
    extern "C" fn blocked(_: usize, _: usize, out: usize) -> usize {
        unsafe { game_string::set_inline(out as *mut u8, b"blocked") };
        0
    }
    let image = image();
    let country = Object::new(Country::NATIVE + 8).u64(Country::NATIVE, 1);
    let ctx = context(&country, &country);
    let province = Object::new(Province::TRIBAL_OWNER + 8);
    let p = Province::from_addr(province.at()).unwrap();
    let m = image.memory();
    let read = || {
        let mut result = page(p);
        capture(m, &ctx, p, &mut result, None, false).unwrap();
        result.choices.into_iter().find(|c| c.action == Action::AddTribalLand)
    };
    let choice = read().unwrap();
    assert_eq!(choice.delayed.as_bytes(), b"details");
    assert_eq!(choice.confirm.unwrap().body.as_bytes(), b"claim");
    assert_eq!(choice.command.unwrap().order, Order::Written(text(r#"spend_power_command={ country="FRA" power={ data=2 category=41 skill=0 } }"#).unwrap()));
    image.function(DISCONNECTED.target().rva(), disconnected as *const ());
    assert_eq!(read().unwrap().confirm.unwrap().body.as_bytes(), b"lose land");
    image.function(ADD.target().rva(), blocked as *const ());
    let denied = read().unwrap();
    assert_eq!(denied.delayed.as_bytes(), b"blocked");
    assert!(denied.command.is_none() && denied.confirm.is_none());
    country.set(Country::NATIVE, &0usize.to_le_bytes());
    assert!(read().is_none());
}
