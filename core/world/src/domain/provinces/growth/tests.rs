use super::*;
use crate::{commands::movement::SETTING, Country, CountryTable, NativeWorld};
use eu4_harmony_core_native::test_image::{Image, Object};
use std::ffi::CStr;

const ACTOR: Tag = Tag(0x0100_0001_0041_5246);

extern "C" fn lookup(out: usize, key: *const std::ffi::c_char, values: usize, count: usize) -> usize {
    let value = |i| unsafe { game_string::text((values + i * game_string::VALUE + game_string::VALUE_TEXT) as *const u8) };
    let result: &[u8] = match (unsafe { CStr::from_ptr(key) }.to_bytes(), count) {
        (b"START_SETTLEMENT_GROWTH", 0) => b"start",
        (b"STOP_SETTLEMENT_GROWTH", 0) => b"stop",
        (b"SETTLEMENT_GROWTH_DESC", 2) if value(0usize) == b"12.3%" && value(1) == b"2" => b"chance",
        (b"CONFIRM_SETTLEMENT_GROWTH", 0) => b"send?",
        (b"CONFIRM_CANCEL_SETTLEMENT_GROWTH", 0) => b"cancel?",
        (b"CONFIRM_SETTLEMENT_GROWTH_DESC" | b"CONFIRM_CANCEL_SETTLEMENT_GROWTH_DESC", 1) => value(0),
        _ => b"",
    };
    unsafe { game_string::set_inline(out as *mut u8, result) };
    out
}

fn image() -> Image {
    extern "C" fn no(_: usize) -> usize {
        0
    }
    extern "C" fn setting(at: *const u8) -> usize {
        unsafe { *at as usize }
    }
    extern "C" fn construction(p: &usize, kind: usize) -> usize {
        if kind == Construction::SETTLEMENT_GROWTH {
            *p
        } else {
            0
        }
    }
    extern "C" fn may(country: &usize, _: usize, out: usize) -> usize {
        if out != 0 && *country == 0 {
            unsafe { game_string::set_inline(out as *mut u8, b"blocked\n") };
        }
        *country
    }
    extern "C" fn chance(out: &mut i32, _: usize) {
        *out = 123;
    }
    extern "C" fn percent(out: usize, chance: &i32, digits: usize, positive: usize) {
        if (*chance, digits, positive) == (123, 1, 1) {
            unsafe { game_string::set_inline(out as *mut u8, b"12.3%") };
        }
    }
    extern "C" fn progress(_: usize, out: usize, _: usize) {
        unsafe {
            game_string::set_inline(out as *mut u8, b"working");
            game_string::set_inline((out + game_string::OBJECT) as *mut u8, b"unused");
        }
    }
    let image = Image::new();
    image
        .function(SETTING.rva(), setting as *const ())
        .function(CONSTRUCTION.target().rva(), construction as *const ())
        .function(MAY_GROW.target().rva(), may as *const ())
        .function(CHANCE.target().rva(), chance as *const ())
        .function(PERCENT.target().rva(), percent as *const ())
        .function(game_string::LOCALIZE_AT.rva(), lookup as *const ())
        .function(game_string::VALUE_NEW.rva(), no as *const ())
        .function(game_string::VALUE_DESTROY.rva(), no as *const ())
        .function(game_string::DESTROY_AT.rva(), no as *const ())
        .u64(PROGRESS_CLASS + construction::PROGRESS_TIP, progress as *const () as u64)
        .i32(INCREASE, 2)
        .i32(DHARMA, 1);
    image
}

fn choices(m: &Memory, country: &Object, province: &Object, owner: Tag) -> Vec<Choice> {
    let ctx = Ctx {
        country: Country::from_addr(country.at()).unwrap(),
        countries: CountryTable::from_addr(country.at()).unwrap(),
        world: NativeWorld::from_addr(country.at()).unwrap(),
        date: 10,
        player: ACTOR,
    };
    let query = Query::selected(View::Province, province.at()).unwrap();
    let mut page = Page::new(query, ACTOR, ProvinceId::new(183).unwrap(), owner, ACTOR);
    page.put(Field::Name, b"Paris").unwrap();
    capture(m, &ctx, Province::from_addr(province.at()).unwrap(), &mut page).unwrap();
    page.choices
}

#[test]
fn growth_requires_dharma_and_a_non_native_owner_matching_the_actor_index() {
    let image = image();
    let m = image.memory();
    let p = Object::new(8);
    let country = Object::new(Country::NATIVE + 8);
    assert!(choices(m, &country, &p, Tag(ACTOR.0 + (1 << 32))).is_empty());
    image.i32(DHARMA, 0);
    assert!(choices(m, &country, &p, ACTOR).is_empty());
    image.i32(DHARMA, 1);
    country.set(Country::NATIVE, &1usize.to_le_bytes());
    assert!(choices(m, &country, &p, ACTOR).is_empty());
    country.set(Country::NATIVE, &0usize.to_le_bytes());
    let disabled = choices(m, &country, &p, Tag(ACTOR.0 ^ 1)).pop().unwrap();
    assert!(disabled.confirm.is_none() && disabled.command.is_none());
    assert_eq!(disabled.tip.as_bytes(), b"start");
    assert_eq!(disabled.delayed.as_bytes(), b"blocked\nchance");
}

#[test]
fn settlement_growth_confirms_the_published_direction_and_assignment() {
    let image = image();
    let m = image.memory();
    let p = Object::new(8);
    let country = Object::new(Country::NATIVE + 8).u64(0, 1);
    let start = choices(m, &country, &p, ACTOR).pop().unwrap();
    assert_eq!(start.action, Action::SettlementGrowth { start: None });
    assert_eq!(start.delayed.as_bytes(), b"chance");
    assert_eq!(start.confirm.as_ref().unwrap().title.as_bytes(), b"send?");
    assert_eq!(start.confirm.unwrap().body.as_bytes(), b"Paris");
    assert_eq!(
        start.command.unwrap().order,
        Order::Written(text(r#"send_colonist={ country="FRA" location=183 settlement_growth_construction=yes }"#).unwrap())
    );

    let task = Object::new(Construction::START + 8).u64(Construction::DESCRIPTION, m.at(PROGRESS_CLASS) as u64).i32(Construction::START, 5);
    p.set(0, &task.at().to_le_bytes());
    country.set(0, &0usize.to_le_bytes());
    let stop = choices(m, &country, &p, ACTOR).pop().unwrap();
    assert_eq!(stop.action, Action::SettlementGrowth { start: Some(5) });
    assert_eq!(stop.tip.as_bytes(), b"stop");
    assert_eq!(stop.delayed.as_bytes(), b"\nworking\n");
    assert_eq!(stop.confirm.as_ref().unwrap().title.as_bytes(), b"cancel?");
    assert_eq!(stop.confirm.unwrap().body.as_bytes(), b"Paris");
    assert_eq!(
        stop.command.as_ref().unwrap().order,
        Order::Written(text(r#"cancel_colonist={ country="FRA" location=183 settlement_growth_construction=yes }"#).unwrap())
    );
    task.set(Construction::START, &6i32.to_le_bytes());
    assert_ne!(stop.command, choices(m, &country, &p, ACTOR).pop().unwrap().command);
}
