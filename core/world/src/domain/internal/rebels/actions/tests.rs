use super::*;
#[cfg(test)]
use crate::domain::internal::rebels::orders::OrderExt;
use crate::{conditions, player::Player, power, Country, CountryTable};
use eu4_harmony_core_domain::internal::rebels::actions::action_bytes;
use eu4_harmony_core_native::{
    game_heap,
    test_image::{Image, Object},
};

const FRA: Tag = Tag(0x0100_0001_0041_5246);
const ID: u64 = 0x1234_5678_0000_0059;
const SEED: u32 = 0xfedc_ba98;

extern "C" fn zero() -> usize {
    0
}
extern "C" fn yes() -> usize {
    1
}
extern "C" fn cost() -> usize {
    12
}
extern "C" fn size() -> usize {
    24
}
extern "C" fn lookup(out: usize, key: *const std::ffi::c_char) -> usize {
    let key = unsafe { std::ffi::CStr::from_ptr(key) }.to_bytes();
    unsafe { game_string::set_inline(out as *mut u8, &key[..key.len().min(game_string::INLINE)]) };
    out
}
extern "C" fn scope_init(at: usize, actor: usize, _: usize, seed: usize) -> usize {
    unsafe {
        ((at + scope::COUNTRY) as *mut usize).write_unaligned(actor);
        ((at + scope::SEED) as *mut u32).write_unaligned(seed as u32);
    }
    at
}
extern "C" fn veto(_: usize, _: usize, out: usize) -> usize {
    if out != 0 {
        unsafe { game_string::set_inline(out as *mut u8, b"refused") };
    }
    0
}

fn image() -> Image {
    let image = Image::new();
    image
        .i32(REDUCE, 30000)
        .i32(EXTRA, 500)
        .u64(power::NO_ID, 0)
        .function(game_string::DESTROY_AT.rva(), zero as *const ())
        .function(game_string::VALUE_NEW.rva(), zero as *const ())
        .function(game_string::VALUE_DESTROY.rva(), zero as *const ())
        .function(game_string::LOCALIZE_AT.rva(), lookup as *const ())
        .function(conditions::SCOPE.rva(), scope_init as *const ())
        .function(conditions::SCOPE_DESTROY.rva(), zero as *const ())
        .function(conditions::EVALUATE.rva(), yes as *const ())
        .function(expansion::MAY_TREAT_HARSHLY.rva(), yes as *const ())
        .function(expansion::MAY_PROVOKE.rva(), yes as *const ())
        .function(power::COST.rva(), cost as *const ())
        .function(ARMY.target().rva(), size as *const ())
        .function(PERCENTAGE.target().rva(), zero as *const ())
        .function(CAN_CONVERT.target().rva(), veto as *const ())
        .function(CAN_CORE.target().rva(), zero as *const ())
        .function(HAS_MISSIONARY.target().rva(), zero as *const ())
        .function(missionaries::MAY_SEND.rva(), yes as *const ())
        .function(DURATION.target().rva(), zero as *const ());
    image
}

fn faction() -> Object {
    let kind = Object::new(CHANGE_CULTURE + 1).u8(ALLOW_DEMANDS, 1).u8(STABILITY, 1).u8(BUILD_CORE, 1).u8(MISSIONARY, 1).u8(CHANGE_CULTURE, 1);
    Object::new(0x200)
        .points_to(RebelFaction::TYPE, kind)
        .u64(RebelFaction::ID, ID)
        .u32(RebelFaction::SEED, SEED)
        .u64(RebelFaction::OWNER, FRA.0)
        .string(RebelFaction::DISPLAY, "Faction")
}

#[test]
fn template_order_and_permissions_include_two_distinct_confirmations() {
    use Kind::*;
    let image = image();
    let world = Object::new(NativeWorld::AGE + 8);
    let country = Object::new(Country::PRIMARY_CULTURE + 8).i32(Country::STABILITY, stability::MOST).u64(Country::STATE_RELIGION, 1);
    let ctx = Ctx {
        player: FRA,
        country: Country::from_addr(country.at()).unwrap(),
        world: NativeWorld::from_addr(world.at()).unwrap(),
        countries: CountryTable::from_addr(1).unwrap(),
        date: 0,
    };
    let f = faction();
    let faction = RebelFaction::from_addr(f.at()).unwrap();
    let p = Object::new(Province::SIZE).i32(Province::ID, 7).u64(Province::OWNER, FRA.0).u64(Province::CULTURE, 2);
    let targets = [Province::from_addr(p.at()).unwrap()];
    let rows = |emperor| capture(image.memory(), &ctx, faction, &targets, &GameText::empty(), emperor, &[]).unwrap();
    let all = rows(true);
    assert_eq!(
        all.iter().map(|row| row.kind).collect::<Vec<_>>(),
        [AcceptDemands, Stability, HarshTreatment, ProvokeRevolt, BuildCore, SendMissionary, ChangeCulture]
    );
    assert_eq!(all.iter().map(|row| row.choice.command.is_some()).collect::<Vec<_>>(), [true, false, true, true, false, true, false]);
    assert_eq!(all[6].choice.title.as_bytes(), b"refused");
    for row in &all {
        if let Some(Command::Rebel(order)) = &row.choice.command {
            assert_eq!((order.faction, order.seed), (ID, SEED));
            assert_eq!(matches!(order.kind, HarshTreatment | ProvokeRevolt), row.confirmation.as_ref().is_some_and(ConfirmPrompt::is_country_message));
            assert_eq!(order.province, row.province);
        }
    }
    assert_eq!(all[2].confirmation.as_ref().unwrap().title.as_bytes(), b"CONFIRMHARSHTRE");
    assert_eq!(all[3].confirmation.as_ref().unwrap().title.as_bytes(), b"PROVOKE_REVOLT");
    assert_eq!(all[5].province, ProvinceId::new(7));
    assert!(action_bytes(&all) > std::mem::size_of_val(&*all));
    f.set(RebelFaction::PERSISTENT, &[1]);
    p.set(Province::RELIGION, &1usize.to_ne_bytes());
    let filtered = rows(false);
    assert!(filtered[0].choice.command.is_none());
    assert_eq!(filtered.iter().map(|row| row.kind).collect::<Vec<_>>(), [AcceptDemands, Stability, HarshTreatment, BuildCore, ChangeCulture]);
}

#[test]
fn acceptance_rebuilds_the_seeded_scope_and_refuses_a_stale_faction() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static MATCHES: AtomicBool = AtomicBool::new(false);
    extern "C" fn make(size: usize) -> usize {
        if size != orders::ACCEPT_SIZE {
            return 0;
        }
        Box::into_raw(Box::new([0usize; orders::ACCEPT_SIZE / 8])) as usize
    }
    extern "C" fn destroy(at: usize, _: usize) -> usize {
        unsafe { drop(Box::from_raw(at as *mut [usize; orders::ACCEPT_SIZE / 8])) };
        0
    }
    static TABLE: [extern "C" fn(usize, usize) -> usize; 1] = [destroy];
    extern "C" fn constructor(at: usize, scope: usize) -> usize {
        unsafe {
            *(at as *mut usize) = TABLE.as_ptr() as usize;
            MATCHES.store(
                ((scope + scope::REBEL_FACTION) as *const u64).read_unaligned() == ID
                    && ((scope + scope::COUNTRY) as *const u64).read_unaligned() == FRA.0
                    && ((scope + scope::SEED) as *const u32).read_unaligned() == SEED,
                Ordering::SeqCst,
            );
        }
        at
    }
    let image = image();
    image.function(game_heap::NEW.rva(), make as *const ()).function(orders::ACCEPT.target().rva(), constructor as *const ());
    let f = faction();
    let country = Object::new(Country::REBEL_FACTIONS + 24).u64(Country::TAG, FRA.0).vector(Country::REBEL_FACTIONS, &[f.at() as u64]);
    let countries = Object::new(16).u64(8, country.at() as u64);
    let world =
        World { world: NativeWorld::from_addr(1).unwrap(), countries: CountryTable::from_addr(countries.at()).unwrap(), player: Player::Plays(FRA), date: 0 };
    let order = Order { faction: ID, seed: SEED, kind: Kind::AcceptDemands, province: None, owner: FRA, confirmed_amount: 0 };
    let build = || order.build(image.memory(), &world, FRA);
    drop(build().unwrap());
    assert!(MATCHES.load(Ordering::SeqCst));
    f.set(RebelFaction::SEED, &1u32.to_ne_bytes());
    assert!(build().is_none());
    f.set(RebelFaction::SEED, &SEED.to_ne_bytes());
    f.set(RebelFaction::ID, &(ID + 1).to_ne_bytes());
    assert!(build().is_none());
    f.set(RebelFaction::ID, &ID.to_ne_bytes());
    f.set(RebelFaction::OWNER, &0u64.to_ne_bytes());
    assert!(build().is_none());
}
