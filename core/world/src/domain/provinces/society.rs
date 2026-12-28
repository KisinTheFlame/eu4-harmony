//! Province social values and their native descriptions. Only owned game text
//! leaves the simulation.
use super::*;
use crate::{
    domain::{development::modifier_lines, internal::missionaries, mechanics::SIGNED_BALANCE, CheckedCall, NOMAD, REFORMS},
    economy::{
        localized,
        Value::{Fixed, Text},
        FORMAT_MODIFIER_BREAKDOWN,
    },
    modifiers, Country,
};
use eu4_harmony_core_native::{
    containers, game_heap,
    objects::{campaign::globals, Construction, RebelFaction, Religion, RouteOptions},
};

static RECALL: CheckedCall<3> = CheckedCall::direct(0x137976a, "e8 a1 2d fd fe", "Recall the province missionary");
pub(super) static DURATION: CheckedCall<5> = CheckedCall::direct(0x13799a2, "e8 29 b6 fd fe", "Missionary conversion time and progress");
static CONSTRUCTION: CheckedCall<2> = CheckedCall::direct(0x13799cf, "e8 1c 21 6a ff", "Ongoing construction in the province");
static COPY_FAITH: CheckedCall<2> = CheckedCall::direct(0x1379c3c, "e8 1f 68 00 00", "Copy province religion modifiers");
static ADD_FAITH: CheckedCall<2> = CheckedCall::direct(0x1379c5c, "e8 bf 07 57 ff", "Add country religion modifiers");
static FORMAT_SET: CheckedCall<7> = CheckedCall::direct(0x1379c87, "e8 14 e1 56 ff", "List modifier effects");
static DROP_FAITH: CheckedCall<1> = CheckedCall::direct(0x1379cac, "e8 ff 4b da fe", "Release copied religion modifiers");
static ACCEPTED: CheckedCall<3> = CheckedCall::direct(0x1379dba, "e8 41 45 ff fe", "Tolerance of province religion");
static RELIGION_EFFECTS: CheckedCall<2> = CheckedCall::direct(0x1379edc, "e8 1f 72 fe ff", "Province religious effects");
static FAITH_DESCRIPTION: CheckedCall<2> = CheckedCall::direct(0x1379f01, "e8 ca 5e 70 ff", "Religion description");
static CULTURE: CheckedCall<3> = CheckedCall::direct(0x137a96e, "e8 dd 38 66 ff", "Culture acceptance and modifiers");
static UNREST: CheckedCall<3> = CheckedCall::direct(0x137ac93, "e8 a8 79 00 00", "Unrest and modifiers");
static LOCAL: CheckedCall<1> = CheckedCall::direct(0x137acef, "e8 fc 63 fe ff", "Local autonomy effects");
static NATIONAL: CheckedCall<1> = CheckedCall::direct(0x137ad08, "e8 23 49 e6 fe", "National autonomy effects");
pub(super) static COPY_SET: CheckedCall<2> = CheckedCall::direct(0x137acfe, "e8 0d 02 07 ff", "Copy autonomy modifiers");
pub(super) static DROP_SET: CheckedCall<1> = CheckedCall::direct(0x137b1d0, "e8 db 92 d1 fe", "Release copied autonomy modifiers");
static MINIMUM: CheckedCall<3> = CheckedCall::direct(0x137b0fd, "e8 ee f6 69 ff", "Local autonomy floor");
static LIMIT: CheckedCall<4> = CheckedCall::direct(0x137b154, "e8 47 f8 69 ff", "Local autonomy ceiling");
static REASONS: CheckedCall<2> = CheckedCall::direct(0x137b236, "e8 75 bb 72 ff", "Rebel demands");
static SPREADING: CheckedCall<1> = CheckedCall::direct(0x137b290, "e8 3b b8 69 ff", "Religion spreading in the province");
static SPREAD: CheckedCall<2> = CheckedCall::direct(0x137b29b, "e8 c0 4e a3 ff", "Religious conversion state");
static CONVERSION: CheckedCall<3> = CheckedCall::direct(0x137b2ab, "e8 60 2a a3 ff", "Religious conversion progress");
static LOOT: CheckedCall<3> = CheckedCall::direct(0x137dad5, "e8 d6 f2 67 ff", "Available loot");
pub(super) static MAX_LOOT: CheckedCall<3> = CheckedCall::direct(0x137dae5, "e8 f6 f0 67 ff", "Maximum loot");
static LOOTERS: CheckedCall<3> = CheckedCall::direct(0x137db1f, "e8 1c a4 67 ff", "Monthly loot by country");
static DECIMAL: CheckedCall<4> = CheckedCall::direct(0x137dbbc, "e8 7f 60 38 00", "Loot amount");
pub(super) static UNITY: CheckedCall<5> = CheckedCall::direct(0x137dc87, "e8 74 f5 13 00", "Horde unity from looting");
static LAST_LOOT: CheckedCall<1> = CheckedCall::direct(0x137ddea, "e8 31 56 ea ff", "Date of last looting");
static DATE: CheckedCall<3> = CheckedCall::direct(0x137de71, "e8 ba 79 36 ff", "Loot recovery date");
static MONTHLY: CheckedCall<3> = CheckedCall::direct(0x137e05f, "e8 5c da 6a ff", "Monthly devastation change");
static IMPACT: CheckedCall<1> = CheckedCall::direct(0x137e173, "e8 78 f9 aa ff", "Devastation effects");

const UNITY_PER_DUCAT: usize = 0x233f478;
const LOOT_RATE: usize = 0x233f170;
const RECOVERY_DAYS: usize = 0x233f178;
const RECOVERY_RATE: usize = 0x233f16c;

pub(super) fn points() -> Vec<Point> {
    vec![
        RECALL.point(),
        DURATION.point(),
        CONSTRUCTION.point(),
        COPY_FAITH.point(),
        ADD_FAITH.point(),
        FORMAT_SET.point(),
        DROP_FAITH.point(),
        ACCEPTED.point(),
        RELIGION_EFFECTS.point(),
        FAITH_DESCRIPTION.point(),
        CULTURE.point(),
        UNREST.point(),
        LOCAL.point(),
        NATIONAL.point(),
        COPY_SET.point(),
        DROP_SET.point(),
        MINIMUM.point(),
        LIMIT.point(),
        REASONS.point(),
        SPREADING.point(),
        SPREAD.point(),
        CONVERSION.point(),
        LOOT.point(),
        MAX_LOOT.point(),
        LOOTERS.point(),
        DECIMAL.point(),
        UNITY.point(),
        LAST_LOOT.point(),
        DATE.point(),
        MONTHLY.point(),
        IMPACT.point(),
        Point::keep(0x1376929, "8b 90 30 08 00 00", "Progress of religious spread").uses(&[Province::RELIGIOUS_CONVERSION_PROGRESS]),
        Point::keep(0x1379892, "48 63 90 88 00 00 00", "Active missionary maintenance").uses(&[Construction::MISSIONARY_UPKEEP_FACTOR]),
        Point::keep(0x137dc66, "48 8d 0d 0b 18 fc 00", "Unity per ducat looted").uses(&[UNITY_PER_DUCAT]),
        Point::keep(0x137dd3c, "48 8d 15 2d 14 fc 00", "Loot per regiment").uses(&[LOOT_RATE]),
        Point::keep(0x137ddfa, "8b 15 78 13 fc 00", "Days until loot recovers").uses(&[RECOVERY_DAYS]),
        Point::keep(0x137de44, "48 8d 0d 21 13 fc 00", "Monthly loot recovery").uses(&[RECOVERY_RATE]),
    ]
}

pub(super) fn colony(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    devastation(m, p, page)?;
    let Some(faith) = p.religion(m)? else { return Ok(()) };
    if m.call(m.vslot(faith.addr(), Province::VALID)?, &[faith.addr()])? as u8 == 0 {
        return Ok(());
    }
    page.overview.religion = faith.icon(m)?;
    let main = faith.name().read(m)?;
    let describe_set = |set: usize| -> GResult<Vec<u8>> {
        let method = m.vslot(set, crate::economy::STATIC_MODIFIER_DESCRIBE_SLOT)?;
        Ok(game_string::written(m, |out| m.call(method, &[set, out, 0, 0, 0, RouteOptions::NO_TAG as usize, 0]))?.1)
    };
    let country_mod = describe_set(faith.country_modifiers().addr())?;
    let prov_mod = describe_set(faith.province_modifiers().addr())?;
    let mut delayed = Vec::new();
    if !country_mod.is_empty() {
        delayed.extend(country_mod);
        delayed.push(b'\n');
    }
    if !prov_mod.is_empty() {
        delayed.extend(prov_mod);
        delayed.push(b'\n');
    }
    let desc = game_string::written(m, |out| FAITH_DESCRIPTION.target().call(m, [faith.addr(), out]))?.1;
    delayed.push(b'\n');
    delayed.extend(desc);
    page.explain_pair(Field::Religion, main, delayed)
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    for (field, key) in [
        (Field::ReligionTitle, c"RELIGION_DESC"),
        (Field::CultureTitle, c"CULTURE_DESC"),
        (Field::ClaimsTitle, c"PROVVIEW_CLAIM_CORE_DESC"),
        (Field::UnrestTitle, c"PROV_REVOLT_INSTANT"),
        (Field::AutonomyTitle, c"PROVINCE_LOCAL_AUTONOMY_DESC"),
    ] {
        page.explain(field, game_string::localized(m, key.as_ptr() as usize)?)?;
    }
    // Both native writers use the second string, at byte 32.
    let unrest = tooltip(m, |out| UNREST.target().call(m, [out, p.addr(), page.actor.0 as usize]))?;
    page.explain_pair(Field::Unrest, unrest.main.as_bytes(), unrest.delayed.as_bytes())?;
    if p.culture(m)?.is_some() && page.controller.valid() {
        culture(m, p, page)?;
    }
    if page.rebel_shield.is_some() {
        if let Some(faction) = RebelFaction::from_addr(hover::FACTION.target().call(m, [p.addr()])?) {
            let (_, reason) = game_string::written(m, |out| REASONS.target().call(m, [faction.addr(), out]))?;
            page.explain_pair(Field::Faction, faction.display().read(m)?, reason)?;
        }
    }
    let owner = crate::country(m, ctx, page.owner)?;
    if let Some(faith) = p.religion(m)? {
        religion(m, ctx, p, faith, page)?;
    }
    autonomy(m, owner, p, page)?;
    devastation(m, p, page)?;
    loot(m, ctx, p, page)
}

fn culture(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    let acceptance = |tag: Tag| tooltip(m, |out| CULTURE.target().call(m, [p.addr(), tag.0 as usize, out]));
    let controller = acceptance(page.controller)?;
    let mut main = controller.main.into_bytes();
    let mut delayed = controller.delayed.into_bytes();
    if page.actor.index() != page.controller.index() {
        let actor = acceptance(page.actor)?;
        main.push(b'\n');
        main.extend(actor.main.into_bytes());
        if !actor.delayed.is_empty() {
            let name = details::country_name(m, page.actor)?;
            let header = localized(m, c"WHO_CONTROL_PROVINCE_EFFECTS", [(c"WHO", Text(&name)), (c"PROV", Text(details::province_name(page)))])?;
            delayed.push(b'\n');
            delayed.extend(header.into_bytes());
            delayed.push(b'\n');
            delayed.extend(actor.delayed.into_bytes());
        }
    }
    page.explain_pair(Field::Culture, main, delayed)
}

fn religion(m: &Memory, ctx: &Ctx, p: Province, faith: Religion, page: &mut Page) -> GResult<()> {
    let tag = if !page.controller.valid() || i32::from(page.controller.index()) == m.i32(m.at(globals::SPECIAL_COUNTRIES[0]))? {
        page.owner
    } else {
        page.controller
    };
    let country = crate::country(m, ctx, tag)?;
    if let Some(state) = country.state_religion(m)? {
        let key = if ACCEPTED.target().call(m, [country.addr(), faith.addr(), 0])? as u8 != 0 {
            c"PROV_RELIGION_TYPE_BELIEVERS"
        } else if faith.group(m)? == state.group(m)? {
            c"PROV_RELIGION_TYPE_HERETICS"
        } else {
            c"PROV_RELIGION_TYPE_HEATHENS"
        };
        let main = localized(
            m,
            c"PROV_RELIGION",
            [
                (c"PROVINCE", Text(details::province_name(page))),
                (c"PROVRELIGION", Text(&faith.name().read(m)?)),
                (c"TYPE", Text(&game_string::localized(m, key.as_ptr() as usize)?)),
                (c"STATERELIGION", Text(&state.name().read(m)?)),
                (c"COUNTRY", Text(&details::country_name(m, tag)?)),
            ],
        )?;
        let (_, mut delayed) = game_string::written(m, |out| RELIGION_EFFECTS.target().call(m, [p.addr(), out]))?;
        delayed.extend_from_slice(b"\n\n");
        delayed.extend(game_string::written(m, |out| FAITH_DESCRIPTION.target().call(m, [faith.addr(), out]))?.1);
        page.explain_pair(Field::Religion, main.as_bytes(), delayed)?;
    }
    let spreading = SPREADING.target().call(m, [p.addr()])?;
    let progress = p.religious_conversion_progress(m)?;
    if spreading != 0 && progress < 100_000 {
        page.overview.conversion = true;
        page.overview.conversion_percent = (progress.max(0) / 1000) as u8;
        if let Some(states) = ctx.world.religion_states(m)? {
            let state = SPREAD.target().call(m, [states.addr(), spreading])?;
            let (_, progress) = game_string::written(m, |out| CONVERSION.target().call(m, [state, out, p.addr()]))?;
            page.explain(Field::ReligiousConversion, progress)?;
        }
    }
    Ok(())
}

pub(super) fn missionary(m: &Memory, ctx: &Ctx, p: Province, page: &Page) -> GResult<Tip> {
    let Some(faith) = p.religion(m)? else { return Ok(Tip::default()) };
    let mut main = faith.name().read(m)?;
    let mission = missionaries::CONSTRUCTION.call(m, [p.addr()])?;
    let actor = ctx.country.addr();
    let active = mission != 0;
    let (country, factor, key) = if active {
        let sender = Tag(m.u64(mission + missionaries::SENDER)?);
        if sender.index() == page.actor.index() {
            main = game_string::written(m, |out| RECALL.target().call(m, [actor, out, p.addr()]))?.1;
        } else {
            let name = details::country_name(m, sender)?;
            main.push(b'\n');
            main.extend(localized(m, c"HAVE_MISSIONARY_IN_LOCATION", [(c"NATION", Text(&name))])?.into_bytes());
            main.push(b' ');
            main.extend(
                localized(m, c"MISSIONARY_PROGRESS_OTHER", [(c"COUNTRY", Text(&name)), (c"PROVINCE", Text(details::province_name(page)))])?.into_bytes(),
            );
        }
        main.push(b'\n');
        main.extend(localized(m, c"MISSIONARY_PROGRESS", [(c"VAL", Fixed(p.missionary_progress(m)? / 100))])?.into_bytes());
        (crate::country(m, ctx, sender)?, m.i32(mission + Construction::MISSIONARY_UPKEEP_FACTOR)?, c"PROVINCEMISSION_MAINTENANCE_COST")
    } else if CONSTRUCTION.target().call(m, [p.addr(), 0])? as u8 != 0 {
        main.push(b'\n');
        let (_, reason) = game_string::written(m, |out| {
            game_string::append_checked(m, out, &main)?;
            CONSTRUCTION.target().call(m, [p.addr(), out])
        })?;
        return Ok(text(reason)?.into());
    } else if crate::country(m, ctx, page.owner)?.state_religion(m)? == Some(faith) {
        let effects = copied_modifiers(m, faith.province_modifiers().addr(), Some(faith))?;
        return Ok(Tip::new(text(main)?, text(effects)?));
    } else if missionaries::MAY_SEND.call(m, [actor, p.addr()])? as u8 != 0 {
        main.push(b'\n');
        main.extend(game_string::localized(m, c"CLICK_TO_SEND_MISSIONARY".as_ptr() as usize)?);
        (ctx.country, ctx.country.missionary_maintenance(m)?, c"CONFIRMMISSION_MAINTENANCE_COST")
    } else {
        let (_, reason) = game_string::written(m, |out| missionaries::WHY_NOT.call(m, [actor, out, p.addr()]))?;
        return Ok(text(reason)?.into());
    };
    let mut upkeep = 0i32;
    missionaries::UPKEEP.call(m, [actor, &raw mut upkeep as usize, p.addr()])?;
    let monthly = (i64::from(upkeep) * i64::from(factor) / 1000) as i32 / 12;
    let cost = localized(m, key, [(c"COST", Fixed(monthly))])?;
    let mut duration = 0i32;
    let (_, delayed) = game_string::written(m, |out| {
        game_string::append_checked(m, out, cost.as_bytes())?;
        game_string::append_checked(m, out, b" ")?;
        DURATION.target().call(m, [country.addr(), &raw mut duration as usize, p.addr(), out, usize::from(active)])
    })?;
    Ok(Tip::new(text(main)?, text(delayed)?))
}

// Autonomy uses two named sets. The religion button adds the country
// modifiers to a private copy of the province set before formatting.
fn copied_modifiers(m: &Memory, source: usize, faith: Option<Religion>) -> GResult<Vec<u8>> {
    #[repr(align(16))]
    struct Storage([u8; 0x180]);
    let mut storage = Storage([0; 0x180]);
    let at = storage.0.as_mut_ptr() as usize;
    let (copy, release) = if faith.is_some() { (&COPY_FAITH, &DROP_FAITH) } else { (&COPY_SET, &DROP_SET) };
    copy.target().call(m, [at, source])?;
    let result = game_string::written(m, |out| {
        if let Some(faith) = faith {
            ADD_FAITH.target().call(m, [at, faith.country_modifiers().addr()])?;
        }
        FORMAT_SET.target().call(m, [at, out, 0, 0, 0, RouteOptions::NO_TAG as usize, 0])
    });
    release.target().call(m, [at])?;
    Ok(result?.1)
}

fn signed(m: &Memory, amount: i32, places: usize) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| SIGNED_BALANCE.call(m, [out, &raw const amount as usize, places, 0, 0]))?.1)
}

fn autonomy(m: &Memory, owner: Country, p: Province, page: &mut Page) -> GResult<()> {
    let local = copied_modifiers(m, LOCAL.target().call(m, [p.addr()])?, None)?;
    let national = copied_modifiers(m, NATIONAL.target().call(m, [p.addr()])?, None)?;
    let name = Text(details::province_name(page));
    let main = if local.is_empty() && national.is_empty() {
        localized(m, c"NO_LOCAL_AUTONOMY_EFFECTS", [(c"NAME", name)])?
    } else {
        let effects = [local.as_slice(), b"\n", national.as_slice()].concat();
        localized(m, c"LOCAL_AUTONOMY_EFFECTS", [(c"NAME", name), (c"EFFECT", Text(&effects))])?
    };
    let mut sources = Vec::new();
    let mut total = 0i32;
    let scale = 1000i32;
    for (set, index) in [(modifiers::values(m, owner.addr())?, 0xb3), (p.modifiers().addr(), 0xb5)] {
        sources.extend(game_string::written(m, |out| FORMAT_MODIFIER_BREAKDOWN.call(m, [set, out, index, &raw const scale as usize, 0, 0]))?.1);
        total = total.wrapping_add(modifiers::value(m, set, index as i32)?);
    }
    let mut delayed = Vec::new();
    if !sources.is_empty() {
        let change = signed(m, total, if total % 10 == 0 { 2 } else { 3 })?;
        delayed.extend(localized(m, c"LOCAL_AUTO_CHANGE", [(c"DECREASE", Text(&change)), (c"DESC", Text(&sources))])?.into_bytes());
    }
    let mut limit = 0i32;
    for line in [
        game_string::written(m, |out| MINIMUM.target().call(m, [p.addr(), &raw mut limit as usize, out]))?.1,
        game_string::written(m, |out| LIMIT.target().call(m, [p.addr(), &raw mut limit as usize, 0, out]))?.1,
    ] {
        if !line.is_empty() {
            delayed.push(b'\n');
            delayed.extend(line);
        }
    }
    page.explain_pair(Field::Autonomy, main.as_bytes(), delayed)
}

fn devastation(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    let mut main = game_string::localized(m, c"DEVASTATION_TITLE".as_ptr() as usize)?;
    main.push(b'\n');
    let mut monthly = 0i32;
    let (_, sources) = game_string::written(m, |out| MONTHLY.target().call(m, [p.addr(), &raw mut monthly as usize, out]))?;
    if sources.is_empty() {
        main.extend(game_string::localized(m, c"DEVASTATION_NO_CHANGE".as_ptr() as usize)?);
    } else {
        main.extend(localized(m, c"DEVASTATION_CHANGES_MONTHLY", [(c"VAL", Text(&signed(m, monthly, 2)?)), (c"WHY", Text(&sources))])?.into_bytes());
    }
    main.push(b'\n');
    let effects = modifier_lines(m, IMPACT.target().call(m, [p.addr()])?, false)?;
    if !effects.is_empty() {
        if !sources.is_empty() {
            main.push(b'\n');
        }
        main.extend(localized(m, c"DEVASTATION_EFFECTS", [(c"WHY", Text(effects.as_bytes()))])?.into_bytes());
    }
    page.explain(Field::Devastation, main)
}

// The game returns a vector of packed tags and thousandths. It searches
// backward, using the last matching country.
#[repr(C, packed)]
struct LootShare {
    country: u64,
    monthly: i32,
}

fn monthly_loot(m: &Memory, p: Province, actor: Tag) -> GResult<i32> {
    let mut vector = [0usize; 3];
    let mut sum = 0i32;
    let result = (|| -> GResult<i32> {
        LOOTERS.target().call(m, [p.addr(), &raw mut sum as usize, vector.as_mut_ptr() as usize])?;
        let [start, end, _] = vector;
        let count = containers::span(start, end, size_of::<LootShare>(), 0x8000)?;
        for i in (0..count).rev() {
            let at = start + i * size_of::<LootShare>();
            if Tag(m.u64(at)?).index() == actor.index() {
                return Ok(m.i32(at + std::mem::offset_of!(LootShare, monthly))?);
            }
        }
        Ok(0)
    })();
    game_heap::free_vector(m, vector)?;
    result
}

fn decimal(m: &Memory, amount: i32, places: usize) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| DECIMAL.target().call(m, [out, &raw const amount as usize, places, 0]))?.1)
}

fn loot(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let mut available = 0i32;
    let mut maximum = 0i32;
    LOOT.target().call(m, [p.addr(), &raw mut available as usize, page.actor.0 as usize])?;
    MAX_LOOT.target().call(m, [p.addr(), &raw mut maximum as usize, page.actor.0 as usize])?;
    let mut delayed = Vec::new();
    let main = if available < 1 {
        game_string::localized(m, c"LOOT_EMPTY".as_ptr() as usize)?
    } else {
        let rate = decimal(m, m.i32(m.at(LOOT_RATE))?, 2)?;
        delayed.extend(localized(m, c"LOOT_DESC", [(c"AMT", Text(&rate))])?.into_bytes());
        let total = decimal(m, available, 2)?;
        let monthly = monthly_loot(m, p, page.actor)?;
        if monthly < 1 {
            localized(m, c"LOOT_NOT_LOOTING", [(c"TOTAL", Text(&total))])?.into_bytes()
        } else {
            let mut main = localized(m, c"LOOT_LOOTING", [(c"TOTAL", Text(&total)), (c"MONTHLY", Text(&decimal(m, monthly, 2)?))])?.into_bytes();
            let reforms = REFORMS.target().call(m, [ctx.country.addr()])?;
            if NOMAD.target().call(m, [reforms])? as u8 != 0 {
                let unity = (i64::from(m.i32(m.at(UNITY_PER_DUCAT))?) * i64::from(monthly) / 1000) as i32;
                let (_, change) = game_string::written(m, |out| UNITY.target().call(m, [out, &raw const unity as usize, 2, 1, 0]))?;
                main.push(b' ');
                main.extend(localized(m, c"LOOT_HORDE_UNITY", [(c"CHANGE", Text(&change))])?.into_bytes());
            }
            main
        }
    };
    if available < maximum {
        let last = m.i32(LAST_LOOT.target().call(m, [p.addr()])?)?;
        let recovery = last.wrapping_add(m.i32(m.at(RECOVERY_DAYS))?.wrapping_mul(24));
        let (_, date) = game_string::written(m, |out| DATE.target().call(m, [&raw const last as usize, out, 0]))?;
        let percentage = decimal(m, m.i32(m.at(RECOVERY_RATE))?.wrapping_mul(100), 1)?;
        let start = (c"LAST_LOOT_DATE", Text(&date));
        let rate = (c"PERCENTAGE", Text(&percentage));
        let explanation = if recovery < ctx.date {
            localized(m, c"LOOT_RECOVERY_DATE_AFTER", [start, rate])?
        } else {
            let (_, future) = game_string::written(m, |out| DATE.target().call(m, [&raw const recovery as usize, out, 0]))?;
            localized(m, c"LOOT_RECOVERY_DATE", [start, rate, (c"FUTURE_LOOT_DATE", Text(&future))])?
        };
        delayed.extend_from_slice(b"\n\n");
        delayed.extend(explanation.into_bytes());
    }
    page.explain_pair(Field::Loot, main, delayed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn culture_retains_both_strings_and_releases_both_after_reading() {
        static RELEASES: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn write_pair(_: usize, _: usize, out: *mut u8) -> usize {
            // The province passes a fully initialized pair to the native writer.
            unsafe {
                game_string::set_inline(out, b"culture");
                game_string::set_inline(out.add(game_string::OBJECT), b"modifiers");
            }
            0
        }
        extern "C" fn release(_: usize) -> usize {
            RELEASES.fetch_add(1, Ordering::Relaxed)
        }
        let image = Image::new();
        image.function(CULTURE.target().rva(), write_pair as *const ()).function(game_string::DESTROY_AT.rva(), release as *const ());
        let object = Object::new(Province::SIZE);
        let p = Province::from_addr(object.at()).unwrap();
        let actor = Tag(1);
        let mut page = Page::new(Query::selected(View::Province, p.addr()).unwrap(), actor, ProvinceId::new(1).unwrap(), actor, actor);
        culture(image.memory(), p, &mut page).unwrap();
        assert_eq!(page.explanations, [(Field::Culture, Tip::new(text("culture").unwrap(), text("modifiers").unwrap()))]);
        assert_eq!(RELEASES.load(Ordering::Relaxed), 2);
    }
}
