use super::*;
use crate::{Country, CountryTable, NativeWorld};
use eu4_harmony_core_native::{
    objects::{campaign::globals, Culture, Map, ProvinceGeometry},
    test_image::{Image, Object},
};
use std::ffi::CStr;

const ACTOR: Tag = Tag(0x0100_0001_0041_5246);

#[test]
fn four_alphabetical_passes_keep_a_total_including_unavailable_provinces() {
    use Minority::*;
    let mut groups = Groups::default();
    for (id, name, available) in [
        (Religion(4), "C", false),
        (Culture(1), "Z", true),
        (Religion(1), "A", false),
        (Culture(2), "B", true),
        (Culture(3), "A", false),
        (Religion(1), "A", true),
    ] {
        groups.record(id, name.as_bytes().to_vec(), available, || Ok(id == Religion(1))).unwrap();
    }
    let ordered = groups.ordered().map(|(_, g)| (g.minority, g.total, g.extra())).collect::<Vec<_>>();
    let blocked = c"SELECT_MINORITY_TOOLTIP_EXTRA_UNVAILABLE";
    let accepted = c"SELECT_MINORITY_TOOLTIP_EXTRA_ACCEPTED";
    let other = c"SELECT_MINORITY_TOOLTIP_EXTRA_NOT_ACCEPTED";
    assert_eq!(ordered, [(Culture(2), 1, other), (Culture(1), 1, other), (Religion(1), 2, accepted), (Culture(3), 1, blocked), (Religion(4), 1, blocked)]);
}

fn image() -> Image {
    extern "C" fn yes(_: usize) -> usize {
        1
    }
    extern "C" fn accepted(_: usize, _: usize) -> usize {
        1
    }
    extern "C" fn tolerated(_: usize, _: usize, _: usize) -> usize {
        0
    }
    extern "C" fn destination(p: &usize) -> usize {
        *p
    }
    extern "C" fn available(p: &usize, out: usize) -> usize {
        if *p == 2 && out != 0 {
            unsafe { game_string::set_inline(out as *mut u8, b"blocked") };
        }
        usize::from(*p != 2)
    }
    extern "C" fn base(p: &i32, out: &mut i32, include: usize, _: usize) -> usize {
        *out = *p * 5000 * include as i32;
        out as *mut i32 as usize
    }
    extern "C" fn percent(out: *mut u8, value: &i32, decimals: usize, colored: usize) {
        if (*value, decimals, colored) == (30, 2, 1) {
            unsafe { game_string::set_inline(out, b"3.00%") };
        }
    }
    extern "C" fn lookup(out: *mut u8, key: *const std::ffi::c_char, values: usize, count: usize) {
        let value = |index| unsafe { game_string::text((values + index * game_string::VALUE + game_string::VALUE_TEXT) as *const u8) };
        let bytes = match (unsafe { CStr::from_ptr(key) }.to_bytes(), count) {
            (b"EXPEL_MINORITY" | b"EXPEL_MINORITIES_FROM", 1) => value(0usize),
            (b"SEND_COLONIST_TOOLTIP" | b"SEND_COLONIST_LABEL_TOOLTIP" | b"EXPEL_MINORITY_TOOLTIP", 1) => value(0),
            (b"SEND_COLONIST_TOOLTIP_EXTRA", 0) => b"extra",
            (b"SELECT_MINORITY_TOOLTIP", 2) => value(1),
            _ => b"",
        };
        unsafe { game_string::set_inline(out, bytes) };
    }
    let image = Image::new();
    image
        .function(MAY_EXPEL.target().rva(), yes as *const ())
        .function(DESTINATION.target().rva(), destination as *const ())
        .function(LISTED.target().rva(), yes as *const ())
        .function(AVAILABLE.target().rva(), available as *const ())
        .function(TOLERATED.target().rva(), tolerated as *const ())
        .function(ACCEPTED.target().rva(), accepted as *const ())
        .function(game_string::VALUE_NEW.rva(), yes as *const ())
        .function(game_string::VALUE_DESTROY.rva(), yes as *const ())
        .function(game_string::DESTROY_AT.rva(), yes as *const ())
        .function(game_string::LOCALIZE_AT.rva(), lookup as *const ())
        .function(PERCENT.target().rva(), percent as *const ())
        .i32(DEVELOPMENT, 100)
        .i32(SETTLERS, 1);
    for getter in [0xa0d6b0, 0xa0dff0, 0xa0db50] {
        image.function(getter, base as *const ());
    }
    image
}

#[test]
fn send_opens_the_picker_before_any_order_and_only_the_chosen_group_supplies_homes() {
    let image = image();
    let m = image.memory();
    let culture = Object::new(0x90).u32(Culture::TOKEN, 3).string(cultures::culture::NAME, "Z");
    let faith = Object::new(Religion::ICON + 8).u32(Religion::TOKEN, 6).string(Religion::NAME, "A").i32(Religion::ICON, 9);
    let target = Object::new(8);
    let mut provinces = Object::new(3 * Province::SIZE);
    for (id, name) in [(1, "First"), (2, "Second")] {
        let offset = id * Province::SIZE;
        provinces = provinces
            .u64(offset, id as u64)
            .u64(offset + Province::OWNER, ACTOR.0)
            .u64(offset + Province::CULTURE, culture.at() as u64)
            .u64(offset + Province::RELIGION, faith.at() as u64)
            .points_to(offset + Province::GEOMETRY, Object::new(0x30).string(ProvinceGeometry::NAME, name));
    }
    let first = provinces.at() as u64;
    let map = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, first).u64(Map::PROVINCES + 8, first + (3 * Province::SIZE) as u64);
    image.u64(globals::MAP, map.at() as u64);
    let world = Object::new(NativeWorld::PROVINCES + 8).u64(NativeWorld::PROVINCES, first);
    let country = Object::new(Country::OWNED_COUNT + 8).points_to(Country::OWNED, Object::new(8).u32(0, 1).u32(4, 2)).i32(Country::OWNED_COUNT, 2);
    let ctx = Ctx {
        country: Country::from_addr(country.at()).unwrap(),
        countries: CountryTable::from_addr(country.at()).unwrap(),
        world: NativeWorld::from_addr(world.at()).unwrap(),
        date: 0,
        player: ACTOR,
    };
    let capture = |picker, may_send| {
        let mut query = Query::selected(View::Colony, target.at()).unwrap();
        query.minorities = picker;
        let mut page = Page::new(query, ACTOR, ProvinceId::new(41).unwrap(), Tag::NONE, Tag::NONE);
        page.put(Field::Name, b"Target").unwrap();
        send(m, &ctx, Province::from_addr(target.at()).unwrap(), &mut page, may_send, b"outer".to_vec()).unwrap();
        page
    };
    let plain = Order::Written(text(r#"send_colonist={ country="FRA" location=41 }"#).unwrap());
    let direct = capture(MinorityPicker::Closed, true);
    assert!(direct.expulsions.is_none());
    assert_eq!(direct.choices[0].command.as_ref().unwrap().order, plain);
    target.set(0, &1usize.to_le_bytes());
    assert!(capture(MinorityPicker::Closed, false).expulsions.is_none());
    let closed = capture(MinorityPicker::Closed, true);
    assert!(closed.expulsions.unwrap().groups.is_empty());
    assert!(closed.choices[0].command.is_none());
    assert_eq!(closed.choices[0].tip.as_bytes(), b"outer");
    let groups = capture(MinorityPicker::Groups, true);
    assert_eq!(groups.choices[0].command.as_ref().unwrap().order, plain);
    let data = groups.expulsions.unwrap();
    assert_eq!(data.groups.len(), 2);
    assert_eq!(data.send_tip.as_bytes(), b"Target");
    assert_eq!(data.colonize_label.delayed.as_bytes(), b"extra");
    assert!(data.homes.is_empty());
    assert_eq!(data.groups[0].label.as_bytes(), b"Z");
    assert_eq!(data.groups[0].tip.main.as_bytes(), b"Target");
    assert_eq!(data.groups[1].label.as_bytes(), b"A");
    let selected = MinorityPicker::Provinces(Minority::Religion(6));
    let page = capture(selected, true);
    let data = page.expulsions.unwrap();
    assert_eq!(data.homes.len(), 2);
    assert_eq!(data.homes[0].label.as_bytes(), b"Second");
    assert_eq!(data.homes[0].chance.as_bytes(), b"3.00%");
    assert_eq!(data.homes[0].faith, 9);
    let blocked = &page.choices[2];
    assert!(blocked.command.is_none());
    assert_eq!(blocked.tip.as_bytes(), b"blocked");
    let command = page.choices[1].command.as_ref().unwrap();
    assert_eq!(command.order, Order::Written(text(r#"send_colonist={ country="FRA" location=41 expulsion_province=1 }"#).unwrap()));
    country.set(Country::STATE_RELIGION, &faith.at().to_le_bytes());
    let stale = capture(selected, true);
    assert!(stale.expulsions.unwrap().homes.is_empty());
    assert!(stale.choices.iter().all(|choice| choice.command.as_ref() != Some(command)));
    assert_eq!(scaled(26_999, 100) / 1000, 2);
}
