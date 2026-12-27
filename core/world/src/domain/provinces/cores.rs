//! Resolve core and claim text without entering the shield handler, which
//! also changes temporary map highlights.
use super::{
    details::{country_name, province_name},
    *,
};
use crate::{
    domain::{date_text, governance::cultures::culture, mechanics::empire::MEMBER_INDEX},
    flags::WORLD_OPTIONS,
    modifiers, Country,
};
use eu4_harmony_core_native::{
    objects::{
        campaign::{functions::RELATION_AT_WAR, tag},
        gui::functions::ADD_MONTHS,
        Culture, HistoryEntry, NamedModifier,
    },
    points::GameFunction,
};

const CLAIM_ENTRY: GameFunction<3> = GameFunction::at(0x9fa090);
pub(in crate::domain) const IS_PERMANENT_CLAIM: GameFunction<2> = GameFunction::at(0xa07290);
const CLAIM_DURATION_YEARS: GameFunction<1> = GameFunction::at(0x3f93e0);
const DATE_DAY: GameFunction<1> = GameFunction::at(0x14c8120);
const SET_DATE_DAY: GameFunction<2> = GameFunction::at(0x14c7d10);
const AT_WAR: GameFunction<1> = GameFunction::at(RELATION_AT_WAR);
const LAST_OWNED: GameFunction<3> = GameFunction::at(0x9fa410);
const LAST_CONTROL: GameFunction<6> = GameFunction::at(0x9fa230);
const LAST_CORE: GameFunction<3> = GameFunction::at(0x9fa1a0);
const START_DATE: usize = 0x1fc2354;
const WAR_CLAIM_YEARS: usize = 0x233ddac;
const PRIMARY_YEARS: usize = 0x233e264;
const GROUP_YEARS: usize = 0x233e25c;
const OTHER_YEARS: usize = 0x233e260;
const REVOLTER_CAPITAL: usize = 0x14bc;
const ALTERNATE_CAPITAL: usize = 0x14d4;
const LAST_WAR: usize = 0x34;
const WORLD_MODE: usize = 0x34;
const CORE_DURATION: i32 = 0x114;
const YEAR: i32 = 365 * 24;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x136f52d, "49 8b 9e b0 04 00 00 49 8b b6 a8 04 00 00", "Territorial cores in the province shield box")
            .uses(&[Province::TERRITORIAL_CORES + 8, Province::TERRITORIAL_CORES]),
        Point::keep(0x136f7b9, "81 78 10 f8 77 9c 02 40 0f 9e c7", "Permanent claim shield date threshold")
            .uses(&[HistoryEntry::DATE, NamedModifier::NEVER as usize]),
        Point::keep(CLAIM_ENTRY, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 48", "Find claim in province history"),
        Point::keep(IS_PERMANENT_CLAIM, "48 83 ec 28 48 8b 81 c0 04 00 00 4c 8b c2 48 85", "Permanent claim"),
        Point::keep(CLAIM_DURATION_YEARS, "48 89 5c 24 18 57 48 83 ec 20 69 1d 70 48 f4 01", "Claim duration in years"),
        Point::keep(DATE_DAY, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "Zero-based day within month"),
        Point::keep(SET_DATE_DAY, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "Set zero-based day within month"),
        Point::keep(0x1363317, "69 05 8b aa fd 00 38 22 00 00", "War extension threshold for claims").uses(&[WAR_CLAIM_YEARS, YEAR as usize]),
        Point::keep(LAST_OWNED, "48 83 ec 28 c7 02 f8 77 9c 02 4c 8b d2 4c 8b 89", "Most recent province ownership"),
        Point::keep(LAST_CONTROL, "40 57 41 54 41 55 41 57 48 83 ec 38 48 8b 81 68", "Province control history"),
        Point::keep(LAST_CORE, "48 83 ec 28 c7 02 f8 77 9c 02 4c 8b d2 4c 8b 89", "Most recent province core"),
        Point::keep(0x1362c7d, "8b 82 bc 14 00 00", "Potential capital").uses(&[REVOLTER_CAPITAL]),
        Point::keep(0x1362c87, "8b 82 d4 14 00 00", "Alternate capital").uses(&[ALTERNATE_CAPITAL]),
        Point::keep(0x1362c91, "8b 82 b8 14 00 00", "Last capital").uses(&[MEMBER_INDEX]),
        Point::keep(0x1362d3f, "4d 8d 46 30", "Province history for core loss").uses(&[Province::HISTORY]),
        Point::keep(0x1362d98, "8b 5c c8 34", "Last war with the owner").uses(&[LAST_WAR]),
        Point::keep(0x1362d9c, "8b 3d b2 f5 c5 00", "Earliest core retention date").uses(&[START_DATE]),
        Point::keep(0x1362da2, "44 8b 25 b7 b4 fd 00", "Years to retain a foreign culture core").uses(&[OTHER_YEARS]),
        Point::keep(0x1362dbf, "48 8b 88 88 00 00 00", "Country culture group").uses(&[Culture::GROUP]),
        Point::keep(0x1362dd6, "49 8b 81 50 21 00 00 8b 40 34", "World mode for culture primary nation").uses(&[WORLD_OPTIONS, WORLD_MODE]),
        Point::keep(0x1362de8, "48 8b 42 14", "Culture primary nation").uses(&[Culture::PRIMARY_TAG]),
        Point::keep(0x1362e0d, "44 8b 25 48 b4 fd 00", "Years to retain a culture group core").uses(&[GROUP_YEARS]),
        Point::keep(0x1362e18, "44 0f 44 25 44 b4 fd 00", "Years to retain a primary nation core").uses(&[PRIMARY_YEARS]),
        Point::keep(0x1362e35, "41 b8 14 01 00 00", "Owner modifier for core duration").uses(&[CORE_DURATION as usize]),
        Point::keep(0x1362e9d, "41 69 d4 38 22 00 00", "Core duration in hours").uses(&[YEAR as usize]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShieldKind {
    Core,
    TerritorialCore,
    Claim,
    PermanentClaim,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreShield {
    pub tag: Tag,
    pub kind: ShieldKind,
    pub active: bool,
    pub tip: Tip,
}

fn includes(tags: &[Tag], tag: Tag) -> bool {
    tags.iter().any(|t| t.index() == tag.index())
}

fn claim_kind(date: Option<i32>) -> ShieldKind {
    if date.is_some_and(|d| d <= NamedModifier::NEVER) {
        ShieldKind::PermanentClaim
    } else {
        ShieldKind::Claim
    }
}

pub(super) fn shields(m: &Memory, ctx: &Ctx, p: Province, page: &Page) -> GResult<Vec<CoreShield>> {
    let territorial = p.territorial_cores().read(m, 32768)?;
    let mut shields = Vec::with_capacity(page.cores.len() + page.claims.len());
    let mut add = |tag: Tag, kind, tip| -> GResult<()> {
        let active = tag.kind() == 7 || crate::country(m, ctx, tag)?.owned_count(m)? != 0;
        shields.push(CoreShield { tag, kind, active, tip });
        Ok(())
    };
    for &tag in &page.cores {
        let limited = includes(&territorial, tag);
        let kind = if limited { ShieldKind::TerritorialCore } else { ShieldKind::Core };
        add(tag, kind, core(m, ctx, p, page, tag, limited)?)?;
    }
    // Keep the original claims for command checks. Only the display omits duplicates.
    for &tag in page.claims.iter().filter(|&&tag| !includes(&page.cores, tag)) {
        let entry = CLAIM_ENTRY.call(m, [p.addr(), p.history_addr(), tag.0 as usize])?;
        let date = HistoryEntry::from_addr(entry).map(|entry| entry.date(m)).transpose()?;
        let kind = claim_kind(date);
        add(tag, kind, claim(m, ctx, page.owner, tag, date)?)?;
    }
    Ok(shields)
}

fn core(m: &Memory, ctx: &Ctx, p: Province, page: &Page, tag: Tag, territorial: bool) -> GResult<Tip> {
    let name = country_name(m, tag)?;
    let colored = [b"\xa7Y".as_slice(), &name, b"\xa7W"].concat();
    let mut main = game_string::localized_with(m, c"COREINFO".as_ptr() as usize, &[(c"COUNTRY", &colored)])?;
    let owner = if page.owner.normal() { Some(crate::country(m, ctx, page.owner)?) } else { None };
    let mut delayed = GameText::empty();
    if page.owner.index() == tag.index() {
        main.push(b'\n');
        main.extend(game_string::localized(m, c"CORE_HAS_CONTROL".as_ptr() as usize)?);
        if territorial {
            let province = province_name(page);
            main.extend(b"\n\n");
            main.extend(game_string::localized_with(m, c"COLONIAL_CORE".as_ptr() as usize, &[(c"PROV", province), (c"PROVINCE", province)])?);
        }
    } else if owner.map(|c| c.overlord(m)).transpose()?.is_some_and(|t| t.index() == tag.index()) {
        main.push(b'\n');
        main.extend(game_string::localized(m, c"CORE_VASSAL_CONTROL".as_ptr() as usize)?);
    } else if let Ok(country) = crate::country(m, ctx, tag) {
        if owner.is_some() && country.overlord(m)?.index() == page.owner.index() {
            main.push(b'\n');
            main.extend(game_string::localized(m, c"CORE_OVERLORD_CONTROL".as_ptr() as usize)?);
        } else {
            if country.owned_count(m)? == 0 && tag.kind() != tag::REBELS {
                main.push(b' ');
                main.extend(game_string::localized(m, c"CORE_IS_REVOLTER".as_ptr() as usize)?);
                for offset in [REVOLTER_CAPITAL, ALTERNATE_CAPITAL, MEMBER_INDEX] {
                    let id = m.i32(country.addr() + offset)?;
                    if id != 0 {
                        if id == page.province.get() as i32 {
                            main.push(b' ');
                            main.extend(game_string::localized(m, c"CORE_IS_REVOLTER_CAPITAL".as_ptr() as usize)?);
                        }
                        break;
                    }
                }
                main.push(b'\n');
            }
            delayed = expiration(m, ctx, p, page, country, owner, &name)?;
        }
    }
    Ok(Tip::new(text(main)?, delayed))
}

fn last_control(m: &Memory, p: Province, owner: Option<Country>, tag: Tag) -> GResult<i32> {
    let actor = tag.0 as usize;
    let mut latest = NamedModifier::NEVER;
    let mut owned = latest;
    let mut control = latest;
    let mut core = latest;
    LAST_OWNED.call(m, [p.addr(), &raw mut owned as usize, actor])?;
    // The recursive history walk updates its last argument as it finds later dates.
    LAST_CONTROL.call(m, [p.addr(), &raw mut control as usize, p.history_addr(), actor, &raw const owned as usize, &raw mut latest as usize])?;
    LAST_CORE.call(m, [p.addr(), &raw mut core as usize, actor])?;
    let mut date = control.max(core).max(m.i32(m.at(START_DATE))?);
    if let Some(owner) = owner {
        if let Some(record) = owner.relations().get(m, tag.index() as usize, 32768)? {
            date = date.max(m.i32(record.addr() + LAST_WAR)?);
        }
    }
    Ok(date)
}

fn expiration(m: &Memory, ctx: &Ctx, p: Province, page: &Page, country: Country, owner: Option<Country>, name: &[u8]) -> GResult<GameText> {
    let tag = country.tag(m)?;
    let mut duration = OTHER_YEARS;
    if let (Some(local), Some(primary)) = (p.culture(m)?, country.primary_culture(m)?) {
        if local.group(m)? == primary.group(m)? {
            let options = m.ptr(ctx.world.addr() + WORLD_OPTIONS)?;
            let random = options != 0 && matches!(m.i32(options + WORLD_MODE)?, 2 | 3);
            let nation = !random && local.primary_tag(m)?.index() == tag.index();
            duration = if nation { PRIMARY_YEARS } else { GROUP_YEARS };
            if m.i32(m.at(duration))? == -1 {
                let key = if nation { c"CORE_EXPLAIN_LOSE_PRIMARY_TAG_NOLOSE" } else { c"CORE_EXPLAIN_LOSE_CULTURE_GROUP_NOLOSE" };
                let culture = game_string::read(m, local.addr() + culture::NAME)?;
                return text(game_string::localized_with(
                    m,
                    key.as_ptr() as usize,
                    &[(c"WHO", name), (c"COUNTRY", name), (c"PROVCULTURE", &culture), (c"PROV", province_name(page))],
                )?);
            }
        }
    }
    // For a finite duration the game replaces any earlier culture text
    // with the date and the common explanation.
    let mut years = m.i32(m.at(duration))?;
    if let Some(owner) = owner.filter(|_| years > 0) {
        let modifier = modifiers::value(m, modifiers::values(m, owner.addr())?, CORE_DURATION)?;
        years = (i64::from(years) * (i64::from(modifier) + 1000) / 1000) as i32;
    }
    let date = date_text(m, last_control(m, p, owner, tag)?.saturating_add(years.saturating_mul(YEAR)))?;
    let mut body = game_string::localized_with(m, c"CORE_LAST_CONTROL".as_ptr() as usize, &[(c"COUNTRY", name), (c"DATE", date.as_bytes())])?;
    body.push(b'\n');
    body.extend(game_string::localized_with(m, c"CORE_EXPLAIN_LOSE".as_ptr() as usize, &[(c"YEARS", years.to_string().as_bytes())])?);
    text(body)
}

fn next_month_start(m: &Memory, mut date: i32) -> GResult<i32> {
    let at = &raw mut date as usize;
    if DATE_DAY.call(m, [at])? as i32 > 0 {
        SET_DATE_DAY.call(m, [at, 0])?;
        ADD_MONTHS.call(m, [at, 1])?;
    }
    Ok(date)
}

fn claim(m: &Memory, ctx: &Ctx, owner: Tag, tag: Tag, date: Option<i32>) -> GResult<Tip> {
    let permanent = claim_kind(date) == ShieldKind::PermanentClaim;
    let name = country_name(m, tag)?;
    let values = [(c"COUNTRY", name.as_slice())];
    let key = if permanent { c"CLAIMINFO_PERMANENT" } else { c"CLAIMINFO" };
    let main = game_string::localized_with(m, key.as_ptr() as usize, &values)?;
    let mut delayed = game_string::localized_with(m, c"CLAIMINFO_DELAYED_START".as_ptr() as usize, &values)?;
    if permanent {
        delayed.extend(game_string::localized(m, c"CLAIMINFO_DELAYED_PERMANENT".as_ptr() as usize)?);
    } else if let Ok(country) = crate::country(m, ctx, tag) {
        let years = CLAIM_DURATION_YEARS.call(m, [country.addr()])? as i32;
        let expires = match date {
            Some(date) => next_month_start(m, date.saturating_add(years.saturating_mul(YEAR)))?,
            None => NamedModifier::NEVER,
        };
        let record = if owner.normal() { country.relations().get(m, owner.index() as usize, 32768)? } else { None };
        let at_war = record.map(|r| AT_WAR.call(m, [r.addr()])).transpose()?.is_some_and(|value| value as u8 != 0);
        delayed.push(b'\n');
        if at_war {
            let owner_name = country_name(m, owner)?;
            let war_floor = ctx.date.saturating_add(m.i32(m.at(WAR_CLAIM_YEARS))?.saturating_mul(YEAR));
            if expires < war_floor {
                delayed.extend(game_string::localized_with(m, c"CLAIMINFO_DELAYED_WAR_END".as_ptr() as usize, &[(c"PROVINCE_OWNER", &owner_name)])?);
            } else {
                let date = date_text(m, expires)?;
                delayed.extend(game_string::localized_with(
                    m,
                    c"CLAIMINFO_DELAYED_WAR_BOTH".as_ptr() as usize,
                    &[(c"DATE", date.as_bytes()), (c"PROVINCE_OWNER", &owner_name)],
                )?);
            }
        } else {
            let floor = next_month_start(m, ctx.date)?;
            let date = date_text(m, expires.max(floor))?;
            let owner_name = if owner.index() == tag.index() { name } else { Vec::new() };
            let key = if owner.index() == tag.index() { c"CLAIMINFO_DELAYED_OWNED" } else { c"CLAIMINFO_DELAYED_PEACE" };
            delayed.extend(game_string::localized_with(m, key.as_ptr() as usize, &[(c"DATE", date.as_bytes()), (c"PROVINCE_OWNER", &owner_name)])?);
        }
        delayed.extend(b"\n\n");
        delayed.extend(game_string::localized_with(m, c"CLAIMINFO_DELAYED_EXPLAINED".as_ptr() as usize, &[(c"CLAIM_YEARS", years.to_string().as_bytes())])?);
    }
    Ok(Tip::new(text(main)?, text(delayed)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::CountryRelation,
        test_image::{Image, Object},
    };

    #[test]
    fn shields_compare_country_indices_and_distinguish_missing_history_from_permanent_claims() {
        let cores = [Tag(0x0100_0001_0041_5246)];
        assert!(includes(&cores, Tag(0x0102_0001_0047_4e45)));
        assert!(!includes(&cores, Tag(0x0100_0002_0041_5246)));
        assert_eq!(claim_kind(None), ShieldKind::Claim);
        assert_eq!(claim_kind(Some(NamedModifier::NEVER + 1)), ShieldKind::Claim);
        for date in [NamedModifier::NEVER - 1, NamedModifier::NEVER] {
            assert_eq!(claim_kind(Some(date)), ShieldKind::PermanentClaim);
        }
    }

    #[test]
    fn retention_uses_the_latest_date_for_the_country_holding_the_core() {
        extern "C" fn owned(_: usize, date: &mut i32, _: usize) -> usize {
            *date = 20;
            0
        }
        extern "C" fn control(p: usize, date: &mut i32, history: usize, _: usize, owned: &i32, latest: &mut i32) -> usize {
            if history == p + Province::HISTORY && *latest == NamedModifier::NEVER {
                *latest = *owned + 1;
                *date = *latest;
            }
            0
        }
        extern "C" fn core(_: usize, date: &mut i32, _: usize) -> usize {
            *date = 15;
            0
        }
        let image = Image::new();
        image
            .function(LAST_OWNED.rva(), owned as *const ())
            .function(LAST_CONTROL.rva(), control as *const ())
            .function(LAST_CORE.rva(), core as *const ())
            .i32(START_DATE, 10);
        let m = image.memory();
        let tag = Tag(0x0100_0001_0041_5246);
        let province = Object::new(Province::SIZE);
        let p = Province::from_addr(province.at()).unwrap();
        let records = Object::new(2 * CountryRelation::SIZE).i32(LAST_WAR, 100).i32(CountryRelation::SIZE + LAST_WAR, 25);
        let owner = Object::new(Country::RELATIONS + 24)
            .u64(Country::RELATIONS, records.at() as u64)
            .u64(Country::RELATIONS + 8, (records.at() + 2 * CountryRelation::SIZE) as u64);
        let country = Country::from_addr(owner.at());
        assert_eq!(last_control(m, p, None, tag).unwrap(), 21);
        assert_eq!(last_control(m, p, country, tag).unwrap(), 25);
        image.i32(START_DATE, 30);
        assert_eq!(last_control(m, p, country, tag).unwrap(), 30);
    }

    #[test]
    fn claim_dates_advance_past_a_mid_month_day() {
        extern "C" fn day(date: &i32) -> i32 {
            *date % 30
        }
        extern "C" fn set_day(date: &mut i32, value: i32) {
            *date = *date - (*date % 30) + value;
        }
        extern "C" fn add_months(date: &mut i32, months: i32) {
            *date += months * 30;
        }
        let image = Image::new();
        image.function(DATE_DAY.rva(), day as *const ()).function(SET_DATE_DAY.rva(), set_day as *const ()).function(ADD_MONTHS.rva(), add_months as *const ());
        let m = image.memory();
        assert_eq!(next_month_start(m, 300).unwrap(), 300);
        assert_eq!(next_month_start(m, 311).unwrap(), 330);
    }
}
