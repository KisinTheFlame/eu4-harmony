use super::*;
use crate::{Country, CountryTable, NativeWorld};
use eu4_harmony_core_native::test_image::{Image, Object};
use RoyalAction::*;

const FRA: Tag = Tag(0x0100_0007_0041_5246);

fn context(country: &Object, world: &Object) -> Ctx {
    Ctx {
        country: Country::from_addr(country.at()).unwrap(),
        countries: CountryTable::from_addr(1).unwrap(),
        world: NativeWorld::from_addr(world.at()).unwrap(),
        player: FRA,
        date: 0,
    }
}

extern "C" fn yes(_: usize) -> usize {
    1
}

extern "C" fn no(_: usize) -> usize {
    0
}

fn image() -> Image {
    extern "C" fn setting(at: usize) -> usize {
        unsafe { *(at as *const u8) as usize }
    }
    extern "C" fn pending(world: usize, tag: usize) -> usize {
        usize::from(tag as u64 == FRA.0 && setting(world) != 0)
    }
    let image = Image::new();
    image
        .function(game_string::DESTROY_AT.rva(), no as *const ())
        .function(REFORMS.target().rva(), yes as *const ())
        .function(MONARCHY.target().rva(), yes as *const ())
        .function(HEREDITARY.target().rva(), yes as *const ())
        .function(ELECTIVE.target().rva(), no as *const ())
        .function(SETTING.rva(), setting as *const ())
        .function(PENDING.target().rva(), pending as *const ())
        .i32(RIGHTS, 1)
        .i32(PROVOKE_DLC, 1)
        .i32(LEVIATHAN, 0)
        .i32(DLC_RANK, 0)
        .i32(RES_PUBLICA, 0);
    image
}

#[test]
fn court_controls_follow_the_dlc_reforms_and_present_heir() {
    let image = image();
    let country = Object::new(Country::HEIR + 8);
    let world = Object::new(8);
    let c = context(&country, &world);
    let m = image.memory();
    let read = || RoyalRules::read(m, &c, 1).unwrap();
    let rules = read();
    assert!(rules.visible(Abdicate, false));
    assert!(rules.visible(Introduce, false));
    assert!(!rules.visible(Introduce, true));
    assert!(!rules.visible(Disinherit, false));
    assert!(rules.visible(Disinherit, true));
    assert!(!rules.visible(Support, true));

    image.function(ELECTIVE.target().rva(), yes as *const ());
    assert!(!read().visible(Support, true));
    assert!(read().visible(Disinherit, true));
    for dlc in [RES_PUBLICA, DLC_RANK] {
        image.i32(dlc, 1);
        assert!(read().visible(Support, true));
        assert!(!read().visible(Disinherit, true));
        image.i32(dlc, 0);
    }
    image.i32(RIGHTS, 0).i32(PROVOKE_DLC, 0);
    assert!(!read().visible(Abdicate, true));
    assert!(!read().visible(Disinherit, true));
    assert!(!read().visible(Introduce, false));
    image.i32(RIGHTS, 1).i32(PROVOKE_DLC, 1).function(HEREDITARY.target().rva(), no as *const ());
    assert!(!read().visible(Introduce, false));
    image.function(HEREDITARY.target().rva(), yes as *const ()).function(MONARCHY.target().rva(), no as *const ());
    assert!(!read().visible(Introduce, false));
    assert!(!read().visible(Abdicate, false));
}

#[test]
fn introduce_heir_collects_reasons_but_tests_eligibility_without_output() {
    extern "C" fn check(_: usize, out: usize) -> usize {
        if out == 0 {
            return 0;
        }
        unsafe { game_string::set_inline(out as *mut u8, b"requirements") };
        1
    }
    let image = image();
    let country = Object::new(Country::HEIR + 8);
    let world = Object::new(8);
    let c = context(&country, &world);
    let m = image.function(ASSIGN.rva(), check as *const ()).memory();
    let rules = RoyalRules::read(m, &c, 1).unwrap();
    let button = rules.action(m, &c, Introduce).unwrap();
    assert!(!button.enabled);
    assert_eq!(button.tooltip.as_bytes(), b"requirements");
    let Command::Succession(order) = button.command else { panic!() };
    assert_eq!(succession_order(m, &c, order).unwrap(), None);
}

#[test]
fn support_posts_directly_and_refuses_a_replaced_candidate() {
    extern "C" fn check(_: usize, out: usize) -> usize {
        if out != 0 {
            unsafe { game_string::set_inline(out as *mut u8, b"cost") };
        }
        1
    }
    extern "C" fn candidate(country: usize, tag: usize) -> usize {
        if tag as u64 != FRA.0 {
            return 0;
        }
        unsafe { *(country as *const usize) }
    }
    extern "C" fn id(person: usize) -> usize {
        person + 8
    }
    let image = image();
    image
        .i32(RES_PUBLICA, 1)
        .function(ELECTIVE.target().rva(), yes as *const ())
        .function(SUPPORT.target().rva(), check as *const ())
        .function(CANDIDATE.target().rva(), candidate as *const ())
        .function(PERSON_ID.target().rva(), id as *const ());
    for action in [Abdicate, Disinherit, Introduce, Extend] {
        image.function(action.condition().rva(), check as *const ());
    }
    let own = Object::new(16).u64(8, 22);
    let country = Object::new(Country::HEIR + 8).u64(0, own.at() as u64);
    let world = Object::new(8).u8(0, 1);
    let c = context(&country, &world);
    let m = image.memory();
    let rules = RoyalRules::read(m, &c, 1).unwrap();
    for action in [Abdicate, Disinherit, Introduce, Extend] {
        assert!(!rules.enabled(m, &c, action).unwrap());
    }
    let button = rules.button(m, &c, Support, false).unwrap().unwrap();
    assert!(button.enabled);
    assert_eq!(button.tooltip.as_bytes(), b"cost");
    assert!(button.delayed.is_empty());
    assert!(button.confirm.is_none());
    let Command::Succession(order) = button.command else { panic!() };
    assert_eq!(succession_order(m, &c, order).unwrap().as_deref(), Some(r#"support_own_heir={ country="FRA" }"#));
    image.i32(RES_PUBLICA, 0);
    assert_eq!(succession_order(m, &c, order).unwrap(), None);
    image.i32(RES_PUBLICA, 1);
    own.set(8, &23u64.to_le_bytes());
    assert_eq!(succession_order(m, &c, order).unwrap(), None);
}

#[test]
fn native_titles_use_gender_and_only_an_elective_heir_can_show_a_sponsor() {
    extern "C" fn name(_: usize, out: usize) -> usize {
        unsafe { game_string::set_inline(out as *mut u8, b"Ren\xe9") };
        out
    }
    extern "C" fn heir(_: usize, out: usize, female: usize) -> usize {
        unsafe { game_string::set_inline(out as *mut u8, if female == 0 { b"H" } else { b"h" }) };
        out
    }
    extern "C" fn consort(_: usize, out: usize, female: usize) -> usize {
        unsafe { game_string::set_inline(out as *mut u8, if female == 0 { b"C" } else { b"c" }) };
        out
    }
    extern "C" fn ruler(_: usize, out: usize, _: usize) -> usize {
        unsafe { game_string::set_inline(out as *mut u8, b"King") };
        out
    }
    let image = image();
    let m = image
        .function(TITLE.target().rva(), ruler as *const ())
        .function(HEIR_TITLE.target().rva(), heir as *const ())
        .function(CONSORT_TITLE.target().rva(), consort as *const ())
        .function(FULL_NAME.target().rva(), name as *const ())
        .memory();
    let country = Object::new(8);
    let world = Object::new(8);
    let c = context(&country, &world);
    let vtable = Object::new(HAS_SPONSOR + 8).u64(HAS_SPONSOR, yes as *const () as u64);
    let person = Object::new(SPONSOR + 8).u64(0, vtable.at() as u64).u64(SPONSOR, FRA.0);
    let p = NativePerson::from_addr(person.at()).unwrap();
    assert_eq!(family_name(m, &c, p, 0, false, true).unwrap().as_bytes(), b"King Ren\xe9");
    assert_eq!(family_name(m, &c, p, 1, false, true).unwrap().as_bytes(), b"H: Ren\xe9 - @FRA");
    assert_eq!(family_name(m, &c, p, 1, true, false).unwrap().as_bytes(), b"h: Ren\xe9");
    assert_eq!(family_name(m, &c, p, 2, true, true).unwrap().as_bytes(), b"c: Ren\xe9");
    vtable.set(HAS_SPONSOR, &(no as *const () as u64).to_le_bytes());
    assert_eq!(family_name(m, &c, p, 1, true, true).unwrap().as_bytes(), b"h: Ren\xe9");
}

#[test]
fn crown_moves_to_the_heir_on_the_configured_birthday() {
    assert_eq!(crown(None, 16, true), None);
    assert_eq!(crown(Some(15), 16, false), None);
    assert_eq!(crown(Some(15), 16, true), Some(Crown::Consort));
    assert_eq!(crown(Some(16), 16, true), Some(Crown::Heir));
    assert_eq!(crown(Some(17), 16, false), Some(Crown::Heir));
}

#[test]
fn regency_council_ruler_uses_short_name_and_clears_age_label() {
    extern "C" fn short(_: usize, out: usize) -> usize {
        unsafe { game_string::set_inline(out as *mut u8, b"(Bakufu)") };
        out
    }
    let image = image();
    let m = image.function(REGENCY_NAME.target().rva(), short as *const ()).memory();
    let country = Object::new(8);
    let world = Object::new(8);
    let c = context(&country, &world);
    let vtable = Object::new(royal::PERSONALITIES_ALLOWED + 8).u64(royal::PERSONALITIES_ALLOWED, no as *const () as u64);
    let person = Object::new(royal::PERSONALITY_EXCLUSION + 8).u64(0, vtable.at() as u64).u64(royal::PERSONALITY_EXCLUSION, 1);
    let p = NativePerson::from_addr(person.at()).unwrap();
    let (regency, name, age) = person_identity(m, &c, p, 0, false, false, 51).unwrap();
    assert!(regency);
    assert_eq!(name.as_bytes(), b"(Bakufu)");
    assert!(age.is_empty());
    assert!(!regency_council_ruler(m, p, 1).unwrap());
    person.set(royal::PERSONALITY_EXCLUSION, &0u64.to_le_bytes());
    assert!(!regency_council_ruler(m, p, 0).unwrap());
    person.set(royal::PERSONALITY_EXCLUSION, &1u64.to_le_bytes());
    vtable.set(royal::PERSONALITIES_ALLOWED, &(yes as *const () as u64).to_le_bytes());
    assert!(!regency_council_ruler(m, p, 0).unwrap());
}
