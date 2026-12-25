//! Military help in the province window. Supply writes both strings.
//! The other getters append to a single game string.
use super::*;
use crate::{domain::CheckedCall, economy::FORMAT_MODIFIER_BREAKDOWN, modifiers};
use eu4_harmony_core_native::{
    containers,
    objects::campaign::{functions::STATIC_MODIFIERS, globals::SPECIAL_COUNTRIES},
};
use std::ffi::CStr;

static SUPPLY: CheckedCall<3> = CheckedCall::direct(0x137f920, "e8 fb 30 00 00", "Province supply limit tooltip");
static LOCK: CheckedCall<3> = CheckedCall::direct(0x137a4ca, "e8 f1 14 26 ff", "Fort maintenance lock requirements");
static UPKEEP: CheckedCall<3> = CheckedCall::direct(0x137a42f, "e8 3c 45 6a ff", "Fort maintenance price");
pub(super) static NUMBER: CheckedCall<2> = CheckedCall::direct(0x137f57c, "e8 bf 45 38 00", "Garrison size text");
pub(super) static INTEGER: CheckedCall<2> = CheckedCall::direct(0x137f10f, "e8 8c 48 38 00", "Fort level text");
static LOCALIZE_AMOUNT: CheckedCall<4> = CheckedCall::direct(0x137ee66, "e8 65 ef e6 fe", "Localisation with one amount in thousandths");
static ADJECTIVE: CheckedCall<1> = CheckedCall::direct(0x137f089, "e8 72 a5 f0 fe", "Owner adjective for the total war score cost");
static MODIFIER: CheckedCall<1> = CheckedCall::direct(0x137f309, "e8 82 f5 d9 fe", "Fort defense modifier type");
static MODIFIER_NAME: CheckedCall<3> = CheckedCall::direct(0x137f31b, "e8 00 ba 56 ff", "Localized fort defense modifier name");
const REBEL_GARRISON: usize = 0x340;
const LOCAL_REINFORCEMENT: i32 = 0x71;
const NATIONAL_REINFORCEMENT: i32 = 0x72;
const FORT_LEVEL: i32 = 0x66;

pub(super) fn points() -> Vec<Point> {
    vec![
        SUPPLY.point(),
        LOCK.point(),
        UPKEEP.point(),
        NUMBER.point(),
        INTEGER.point(),
        LOCALIZE_AMOUNT.point(),
        ADJECTIVE.point(),
        MODIFIER.point(),
        MODIFIER_NAME.point(),
        Point::keep(0x137f4e7, "48 8d 88 40 03 00 00", "Rebel garrison modifier set").uses(&[REBEL_GARRISON]),
        Point::keep(0x137f51a, "41 b8 71 00 00 00", "Local garrison growth").uses(&[LOCAL_REINFORCEMENT as usize]),
        Point::keep(0x137f656, "41 b8 72 00 00 00", "National garrison growth").uses(&[NATIONAL_REINFORCEMENT as usize]),
        Point::keep(0x137ebfd, "41 b8 66 00 00 00", "Fort level modifier").uses(&[FORT_LEVEL as usize]),
    ]
}

fn local(m: &Memory, key: &CStr) -> GResult<Vec<u8>> {
    Ok(game_string::localized(m, key.as_ptr() as usize)?)
}

fn decimal(m: &Memory, amount: i32, digits: usize) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| reads::FORMAT_COST.target().call(m, [out, &raw const amount as usize, digits, 0]))?.1)
}

fn localized_amount(m: &Memory, key: &CStr, name: &CStr, raw: i32) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| LOCALIZE_AMOUNT.target().call(m, [out, key.as_ptr() as usize, name.as_ptr() as usize, &raw const raw as usize]))?.1)
}

fn breakdown(m: &Memory, values: usize, index: i32) -> GResult<Vec<u8>> {
    let scale = 1000i32;
    Ok(game_string::written(m, |out| FORMAT_MODIFIER_BREAKDOWN.call(m, [values, out, index as usize, &raw const scale as usize, 0, 0]))?.1)
}

fn supply(m: &Memory, p: Province, actor: Tag) -> GResult<Tip> {
    tooltip(m, |out| SUPPLY.target().call(m, [out, p.addr(), actor.0 as usize]))
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let tip = supply(m, p, page.actor)?;
    if !tip.main.is_empty() || !tip.delayed.is_empty() {
        page.explanations.push((Field::Supply, tip));
    }
    let (_, attrition) = game_string::written(m, |out| reads::ATTRITION.target().call(m, [p.addr(), 0, out]))?;
    page.explain_pair(Field::Attrition, attrition, local(m, c"PROV_MAX_ATTR")?)?;
    let controller = crate::country(m, ctx, page.controller)?;
    let national = modifiers::values(m, controller.addr())?;
    defense(m, p, national, page)?;
    garrison(m, p, national, page)?;
    fort(m, p, page)?;
    maintenance(m, p, page)?;
    war_score(m, ctx, p, page)
}

fn defense(m: &Memory, p: Province, national: usize, page: &mut Page) -> GResult<()> {
    use reads::{COUNTRY_DEFENSE, PROVINCE_DEFENSE};
    let provincial = p.modifiers().addr();
    let total = modifiers::value(m, provincial, PROVINCE_DEFENSE)?.wrapping_add(modifiers::value(m, national, COUNTRY_DEFENSE)?);
    let level = p.fort_level(m)?;
    let (_, number) = game_string::written(m, |out| INTEGER.target().call(m, [out, level as usize]))?;
    let kind = MODIFIER.target().call(m, [COUNTRY_DEFENSE as usize])?;
    // Supplying the acting tag skips the modifier formatter's default player lookup.
    let (_, name) = game_string::written(m, |out| MODIFIER_NAME.target().call(m, [kind, out, page.actor.0 as usize]))?;
    let mut main = local(m, c"FORT_LEVEL")?;
    main.extend(b": \xa7Y");
    main.extend(number);
    main.extend(b"\xa7!\n");
    main.extend(name);
    main.extend(if total < 0 { b": \xa7R" } else { b": \xa7G" });
    main.extend(decimal(m, total.wrapping_mul(100), 1)?);
    main.extend(b"%\xa7!\n");
    let mut delayed = breakdown(m, provincial, PROVINCE_DEFENSE)?;
    delayed.extend(breakdown(m, national, COUNTRY_DEFENSE)?);
    page.explain_pair(Field::Defense, main, delayed)
}

fn fort(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    let values = p.modifiers().addr();
    let level = modifiers::value(m, values, FORT_LEVEL)?;
    let mut main = Vec::new();
    if level > 0 {
        main.extend(b"\xa7Y");
        main.extend(local(m, c"FORT_LEVEL")?);
        main.extend(b"\xa7!\n");
        main.extend(breakdown(m, values, FORT_LEVEL)?);
    }
    if page.overview.fort {
        main.push(b'\n');
        main.extend(local(m, c"FORT_DESCRIPTION")?);
    } else if level <= 0 {
        main.extend(local(m, c"NO_FORT")?);
    }
    page.explain(Field::Fort, main)
}

fn maintenance(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    let Some(mode) = page.overview.maintenance else { return Ok(()) };
    let actor = page.actor;
    let id = page.province.get();
    let change = |verb| write(verb, Block::new().word("province", id).tag("country", actor.letters()));
    let check = |test: &CheckedCall<3>| game_string::written(m, |out| test.target().call(m, [actor.0 as usize, id as usize, out]));
    let mothballed = mode == Province::MOTHBALLED;
    let (allowed, why) = check(&details::MOTHBALL)?;
    if allowed as u8 == 0 {
        page.choice(Action::Mothball(mothballed), why, None)?;
    } else {
        let main = if mothballed && page.owner.index() != page.controller.index() {
            local(m, c"FORT_CURRENTLY_WITHOUT_MAIN")?
        } else {
            let mut price = 0i32;
            UPKEEP.target().call(m, [p.addr(), &raw mut price as usize, 0])?;
            let key = if mothballed { c"FORT_CURRENTLY_HALF_MAIN" } else { c"FORT_CURRENTLY_WITH_MAIN" };
            let cash = decimal(m, if mothballed { price / 2 } else { price }, 2)?;
            game_string::localized_with(m, key.as_ptr() as usize, &[(c"CASH", &cash)])?
        };
        page.choice_pair(Action::Mothball(mothballed), main, local(m, c"FORT_MAIN_DRO")?, Some(change("mothball_fort")))?;
    }
    let (allowed, why) = check(&LOCK)?;
    if allowed as u8 == 0 {
        return page.choice(Action::LockFort(mode), why, None);
    }
    let (main, delayed) = if mode == 0 {
        (c"FORT_MAINTENANCE_LOCK_ON", c"FORT_MAINTENANCE_LOCK_ON_ACTION")
    } else {
        (c"FORT_MAINTENANCE_LOCK_OFF", c"FORT_MAINTENANCE_LOCK_OFF_ACTION")
    };
    page.choice_pair(Action::LockFort(mode), local(m, main)?, local(m, delayed)?, Some(change("set_fort_active_locked")))
}

fn scaled(value: i32, scale: i32) -> i32 {
    (i64::from(value) * i64::from(scale) / 1000) as i32
}

fn garrison(m: &Memory, p: Province, national: usize, page: &mut Page) -> GResult<()> {
    if i32::from(page.controller.index()) == m.i32(m.at(SPECIAL_COUNTRIES[0]))? {
        let set = m.ptr(STATIC_MODIFIERS.call(m, [])? + REBEL_GARRISON)?;
        return page.explain(Field::Garrison, breakdown(m, set, LOCAL_REINFORCEMENT)?);
    }
    let mut maximum = 0i32;
    let (_, reasons) = game_string::written(m, |out| reads::GARRISON.target().call(m, [p.addr(), &raw mut maximum as usize, out]))?;
    if maximum == 0 {
        return page.explain(Field::Garrison, local(m, c"NO_GARRISON")?);
    }
    let (_, number) = game_string::written(m, |out| NUMBER.target().call(m, [out, &raw const maximum as usize]))?;
    let mut main = game_string::localized_with(m, c"MAX_GARRISON".as_ptr() as usize, &[(c"VALUE", &number)])?;
    main.push(b'\n');
    main.extend(reasons);
    main.push(b'\n');
    let provincial = p.modifiers().addr();
    let rate = modifiers::value(m, provincial, LOCAL_REINFORCEMENT)?.wrapping_add(modifiers::value(m, national, NATIONAL_REINFORCEMENT)?);
    let mut growth = scaled(rate, maximum);
    if page.owner.index() != page.controller.index() {
        growth /= 2;
    }
    main.extend(localized_amount(m, c"GARRISON_MODIFIERS", c"VAL", growth.max(0))?);
    main.extend(b":\n");
    main.extend(breakdown(m, national, NATIONAL_REINFORCEMENT)?);
    main.extend(breakdown(m, provincial, LOCAL_REINFORCEMENT)?);
    page.explain(Field::Garrison, main)
}

fn end_line(body: &mut Vec<u8>) {
    if !body.is_empty() && !body.ends_with(b"\n") {
        body.push(b'\n');
    }
}

fn war_score(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let scale = m.i32(m.at(reads::WAR_SCALE))?;
    let mut raw = 0i32;
    let actor = page.actor.0 as usize;
    let (_, mut delayed) = game_string::written(m, |out| reads::WAR_COST.target().call(m, [p.addr(), &raw mut raw as usize, actor, out, 1, 0]))?;
    let value = decimal(m, scaled(raw, scale), 2)?;
    let main = game_string::localized_with(m, c"WARSCORE_COST_VAL".as_ptr() as usize, &[(c"VALUE", &value)])?;
    end_line(&mut delayed);
    delayed.push(b'\n');
    delayed.extend(localized_amount(m, c"WARSCORE_COST_DEMAND_PROVINCE_FACTOR", c"PERCENT", scale.wrapping_sub(1000))?);
    end_line(&mut delayed);
    let map = crate::province_array(m, ctx.world)?;
    let owner = crate::country(m, ctx, page.owner)?;
    let ids = owner.owned(m)?;
    let count = containers::bounded(owner.owned_count(m)?, map.count)?;
    let mut total = 0i32;
    for i in 0..count {
        let id = m.i32(ids + i * size_of::<i32>())?;
        let Some(province) = map.get(id as usize) else { continue };
        reads::WAR_COST.target().call(m, [province.addr(), &raw mut raw as usize, actor, 0, 1, 0])?;
        total = total.wrapping_add(scaled(raw, scale));
    }
    delayed.push(b'\n');
    delayed.extend(local(m, c"WARSCORE_COST_DESC")?);
    delayed.extend(b"\n\n");
    let adj = game_string::read(m, ADJECTIVE.target().call(m, [&raw const page.owner.0 as usize])?)?;
    let value = decimal(m, total, 0)?;
    delayed.extend(game_string::localized_with(m, c"WARSCORE_COST_TOTAL".as_ptr() as usize, &[(c"ADJ", &adj), (c"VALUE", &value)])?);
    page.explain_pair(Field::WarScore, main, delayed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Image;

    #[test]
    fn supply_writes_main_and_delayed_into_distinct_initialized_strings() {
        extern "C" fn format_supply(pair: &mut [[usize; game_string::OBJECT / 8]; 2], province: usize, actor: usize) -> usize {
            if *pair == [game_string::empty(); 2] {
                pair[0][0] = province;
                pair[0][2] = 1;
                pair[1][0] = actor;
                pair[1][2] = 1;
            }
            0
        }
        extern "C" fn destroy(_: usize) -> usize {
            0
        }
        let image = Image::new();
        image.function(SUPPLY.target().rva(), format_supply as *const ()).function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let tip = supply(image.memory(), Province::from_addr(b'P' as usize).unwrap(), Tag(u64::from(b'A'))).unwrap();
        assert_eq!(tip.main.as_bytes(), b"P");
        assert_eq!(tip.delayed.as_bytes(), b"A");
    }
}
