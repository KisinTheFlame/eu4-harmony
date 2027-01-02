use super::*;
use crate::{
    domain::{BIT_COUNT, DISCOVERY, WORD_CAPACITY, WORD_COUNT},
    Country, CountryTable, NativeWorld, ProvinceArray,
};
use eu4_harmony_core_native::test_image::{Image, Object};
use std::ffi::CStr;

const ACTOR: Tag = Tag(0x0100_0001_0041_5246);

fn context(world: &Object) -> Ctx {
    Ctx {
        country: Country::from_addr(world.at()).unwrap(),
        countries: CountryTable::from_addr(world.at()).unwrap(),
        world: NativeWorld::from_addr(world.at()).unwrap(),
        date: 10,
        player: ACTOR,
    }
}

fn page(node: &Object) -> Page {
    Page::new(Query::selected(View::Trade, node.at()).unwrap(), ACTOR, ProvinceId::new(1).unwrap(), ACTOR, ACTOR)
}

fn image() -> Image {
    extern "C" fn unused(_: usize) {}
    extern "C" fn localize(out: *mut u8, key: *const std::ffi::c_char, args: usize, count: usize) {
        let arg = |i: usize| unsafe { game_string::text((args + i * game_string::VALUE + game_string::VALUE_TEXT) as *const u8) };
        let result: &[u8] = match (unsafe { CStr::from_ptr(key) }.to_bytes(), count) {
            (b"TRADE_NODE_NOT_YET_DISCOVERED", 0) => b"node",
            (b"TRADE_NODE_LOCATION_NOT_YET_DISCOVERED", 0) => b"location",
            (b"TRADE_SHIPS_IN_NODE", 2) if arg(0) == b"4" => b"protect",
            (b"PRIVATEERS_IN_NODE", 2) if arg(0) == b"2" => b"privateer",
            (b"PIRATE_HUNT_TOOLTIP", 4) if arg(0) == b"22" && arg(1) == b"22" && arg(2) == b"11" => arg(3),
            _ => b"",
        };
        unsafe { game_string::set_inline(out, result) };
    }
    let image = Image::new();
    image
        .function(game_string::DESTROY_AT.rva(), unused as *const ())
        .function(game_string::VALUE_NEW.rva(), unused as *const ())
        .function(game_string::VALUE_DESTROY.rva(), unused as *const ())
        .function(game_string::LOCALIZE_AT.rva(), localize as *const ());
    image
}

#[test]
fn definitions_keep_upstream_order_and_separate_node_knowledge_from_discovery() {
    extern "C" fn known(_: usize, definition: &usize) -> usize {
        *definition
    }
    let image = image();
    image.function(KNOWN.target().rva(), known as *const ());
    let target = |index, name, known| Object::new(0x100).u64(0, known).i32(t::INDEX, index).i32(merchants::LOCATION, index).string(t::NAME, name);
    let a = target(1, "a", 1);
    let b = target(2, "b", 0);
    let c = target(3, "c", 1);
    let source = Object::new(0x100).vector(INCOMING_DEFINITIONS, &[c.at() as u64, b.at() as u64, a.at() as u64]);
    let nodes = Object::new(4 * t::NODE_SIZE)
        .points_to(t::NODE_SIZE + t::DEFINITION, a)
        .points_to(2 * t::NODE_SIZE + t::DEFINITION, b)
        .points_to(3 * t::NODE_SIZE + t::DEFINITION, c);
    let world = Object::new(t::NODE_COUNT + 4).points_to(t::NODES, nodes).i32(t::NODE_COUNT, 4);
    let mut storage = Object::new(4 * Province::SIZE);
    for i in [2, 3] {
        let at = i * Province::SIZE;
        storage = storage
            .u8(at + Province::FOGGED, Province::UNDISCOVERED_BIT)
            .points_to(at + Province::DISCOVERED_BY, Object::new(4))
            .i32(at + DISCOVERY + WORD_CAPACITY, 1)
            .i32(at + DISCOVERY + WORD_COUNT, 1)
            .i32(at + DISCOVERY + BIT_COUNT, 32);
    }
    let rows = incoming(image.memory(), &context(&world), source.at(), 4, ProvinceArray { first: storage.at(), count: 4 }).unwrap();
    assert_eq!(rows.iter().map(|r| r.node.slot_index()).collect::<Vec<_>>(), [3, 2, 1]);
    assert_eq!(rows[0].name.as_bytes(), b"c");
    assert_eq!(rows[0].tip.main.as_bytes(), b"location");
    assert_eq!(rows[0].location, None);
    assert_eq!(rows[1].name.as_bytes(), b"?????");
    assert_eq!(rows[1].tip.main.as_bytes(), b"node");
    assert_eq!(rows[1].location, None);
    assert_eq!(rows[2].location, ProvinceId::new(1));
    assert_eq!(rows[2].tip, Tip::default());
}

#[test]
fn ship_counts_come_from_missions_and_only_positive_privateer_power_adds_a_delay() {
    extern "C" fn protecting(_: usize, actor: u64) -> i32 {
        if actor == ACTOR.0 {
            4
        } else {
            0
        }
    }
    extern "C" fn privateers(_: usize, _: u64) -> i32 {
        2
    }
    extern "C" fn power(_: usize, out: &mut i32, _: u64, _: usize) {
        *out = 4500;
    }
    let image = image();
    image
        .function(PROTECTING.target().rva(), protecting as *const ())
        .function(PRIVATEERS.target().rva(), privateers as *const ())
        .function(SHIPS.target().rva(), power as *const ());
    let node = Object::new(t::NODE_SIZE);
    for amount in [-1, 0, 1250] {
        let entry = Object::new(t::ENTRY_SIZE).i32(LIGHT_SHIPS, 99).i32(PRIVATEER_POWER, amount);
        let mut page = page(&node);
        ships(image.memory(), ACTOR, node.at(), entry.at(), &mut page).unwrap();
        assert_eq!(page.values, [(Field::Ships, text(b"4").unwrap())]);
        let delayed = if amount > 0 { text(b"privateer").unwrap() } else { GameText::empty() };
        assert_eq!(page.explanations, [(Field::Ships, Tip::new(text(b"protect").unwrap(), delayed))]);
    }
}

#[test]
fn piracy_uses_the_node_penalty_and_indexes_both_gun_tables() {
    extern "C" fn percentage(out: *mut u8, n: &i32, digits: usize, sign: usize, flag: usize) {
        if (*n, digits, sign, flag) == (-125, 2, 0, 1) {
            unsafe { game_string::set_inline(out, b"-12.50%") };
        }
    }
    extern "C" fn decimal(out: *mut u8, n: &i32, digits: usize, trim: usize) {
        if (*n, digits, trim) == (-12500, 2, 0) {
            unsafe { game_string::set_inline(out, b"-12.50") };
        }
    }
    extern "C" fn guns(out: *mut u8, n: i32, _: usize) {
        unsafe { game_string::set_inline(out, n.to_string().as_bytes()) };
    }
    let image = image();
    image
        .function(PERCENTAGE.target().rva(), percentage as *const ())
        .function(DECIMAL.target().rva(), decimal as *const ())
        .function(GUNS.target().rva(), guns as *const ());
    let world = Object::new(HUNTER_GUNS + 8).points_to(PIRATE_GUNS, Object::new(12).i32(8, 11)).points_to(HUNTER_GUNS, Object::new(12).i32(8, 22));
    let node = Object::new(t::NODE_SIZE).i32(merchants::INDEX, 2).i32(PIRATE_HUNT, 125);
    let mut page = page(&node);
    piracy(image.memory(), &context(&world), node.at(), 3, &mut page).unwrap();
    assert_eq!(page.values, [(Field::Privateering, text(b"-12.50%").unwrap())]);
    assert_eq!(page.explanations[0].1.main.as_bytes(), b"\xa7R-12.50\xa7!");
}

#[test]
fn modifiers_keep_distinct_rows_for_the_same_country_and_skip_zero_pairs() {
    extern "C" fn tip(row: &ModifierRow, out: *mut u8) {
        if row.tag == ACTOR.0 && row.node != 0 {
            unsafe { game_string::set_inline(out, &[(row.modifier as *const u8).read()]) };
        }
    }
    let image = image();
    image.function(MODIFIER_TIP.target().rva(), tip as *const ());
    let item = |id, flat, percent| (Object::new(0x40).u8(0, id).i32(FLAT, flat).i32(PERCENT, percent), false);
    let entry = Object::new(t::ENTRY_SIZE).list(MODIFIERS, vec![item(b'a', -2, 0), item(b'b', 0, 0), item(b'c', 0, 2)]);
    let node = Object::new(t::NODE_SIZE);
    let mut details = TradeDetails::default();
    details.modifiers(image.memory(), node.at(), entry.at(), ACTOR).unwrap();
    assert_eq!(details.modifiers.len(), 2);
    assert_eq!(details.modifiers[0].tip.main.as_bytes(), b"a");
    assert_eq!(details.modifiers[1].tip.main.as_bytes(), b"c");
    assert_eq!(details.bytes(), details.modifiers.capacity() * size_of::<PowerModifier>() + 2);
}
