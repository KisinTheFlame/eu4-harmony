//! Colonist assignments and native actions share the colonisation panel.
//! The home link is a province ID. Never publish either construction pointer.
use super::*;
use crate::{
    domain::{governance::cultures, CheckedCall, HOURS_PER_YEAR, REFORMS},
    economy::{localized, Value},
    power::Spending,
    Country,
};
use eu4_harmony_core_native::{
    containers,
    objects::{campaign::functions::STATIC_MODIFIERS, Construction, Religion, RouteOptions},
    points::GameFunction,
};
use std::ffi::CStr;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Colony {
    pub settled: bool,
    pub progress: Option<u8>,
    pub home: Option<ProvinceId>,
    pub natives_icon: i32,
}

static SETTLED: CheckedCall<1> = CheckedCall::direct(0xe3284c, "e8 4f db bd ff", "Province is an unfinished colony");
static HOME: CheckedCall<1> = CheckedCall::direct(0xe33652, "e8 a9 2f 49 ff", "Home of the expelled minorities");
static REMAINING: CheckedCall<2> = CheckedCall::direct(0xe33600, "e8 fb 83 42 ff", "Colonist travel days remaining");
static UNREST: CheckedCall<3> = CheckedCall::direct(0xe325ba, "e8 71 18 be ff", "Format colony unrest");
static MIGRATORY: CheckedCall<1> = CheckedCall::direct(0xe32a37, "e8 34 a9 97 ff", "Government allows migration");
static MIGRATE: CheckedCall<6> = CheckedCall::direct(0xe32a76, "e8 15 7a 4b ff", "Migration requirements");
static MIGRATION_COST: CheckedCall<6> = CheckedCall::direct(0xe3453a, "e8 01 66 4b ff", "Migration power costs");
static DATE: CheckedCall<3> = CheckedCall::direct(0xe346c6, "e8 65 11 8b ff", "Next migration date");
static NOMAD: CheckedCall<1> = CheckedCall::direct(0xe32b1b, "e8 c0 26 59 ff", "Migratory native tribe");
static ADD: CheckedCall<3> = CheckedCall::direct(0xe32b65, "e8 86 38 ae ff", "Colony tribal land requirements");
static DISCONNECTED: CheckedCall<2> = CheckedCall::direct(0xe392f4, "e8 97 cd ad ff", "Adding tribal land abandons old land");
static SETTLE: CheckedCall<4> = CheckedCall::direct(0xe32aec, "e8 2f 40 ae ff", "Colony settlement requirements");
static GAINS: CheckedCall<4> = CheckedCall::direct(0xe34894, "e8 17 28 ae ff", "Tribal development to settle");
static SETTLE_COST: CheckedCall<4> = CheckedCall::direct(0xe348ef, "e8 1c 29 ae ff", "Tribal settlement power costs");
static ASSIMILATION: CheckedCall<3> = CheckedCall::direct(0xe3642d, "e8 9e 2e bd ff", "Native assimilation bonus multiplier");
static INIT_SET: CheckedCall<1> = CheckedCall::direct(0xe36445, "e8 e6 53 ab ff", "Initialize temporary assimilation modifier set");
static COPY_SET: CheckedCall<2> = CheckedCall::direct(0xe36455, "e8 86 3a 4f ff", "Copy native assimilation modifiers");
static SCALE_SET: CheckedCall<2> = CheckedCall::direct(0xe36474, "e8 a7 44 ab ff", "Scale native assimilation modifiers");
static FORMAT_SET: CheckedCall<7> = CheckedCall::direct(0xe3649d, "e8 fe 18 ab ff", "Format native assimilation modifiers");
static DROP_SET: CheckedCall<1> = CheckedCall::direct(0xe364e6, "e8 c5 df 25 ff", "Release temporary assimilation modifier set");
static USES_PAPACY: CheckedCall<1> = CheckedCall::direct(0xe32c88, "e8 13 89 c4 ff", "Religion uses papacy for colonial grants");
static CURIA: CheckedCall<1> = CheckedCall::direct(0xe32c9c, "e8 0f 51 c1 ff", "Papacy curia state");
static GRANT_HOLDER: CheckedCall<3> = CheckedCall::direct(0xe32cb9, "e8 52 54 f8 ff", "Treaty of Tordesillas holder");
const HOSTILITY_TIP: GameFunction<2> = GameFunction::at(0xe36ed0);

const ENVOY: usize = 0x48;
const NAME: usize = 0x20;
const MIGRATION_YEARS: usize = 0x233e2d8;
const MIGRATION_POWER: usize = 0x233e2d4;
const FEROCITY_DAMAGE: usize = 0x233e480;
const ASSIMILATION_SET: usize = 0x430;
const NATIVES_TERRAIN: usize = 0x1b8;
const NATIVES_FRAME: usize = 0x7c;
const COLONY_PROVINCE: usize = 0x560;
const COLONIAL_DEF: usize = 0x10;
const COLONIAL_NAME: usize = 0xf8;
const PAPAL_TAG: usize = 0x58;
const CULTURE_GROUP_NAME: usize = 0x58;
const STATE_RECORD: usize = 0x10;
const STATE_OWNER: usize = 0x1c;
const AREA: usize = 0x10;
const PROVINCES: usize = 0x88;
const KIND: usize = 0x70;
const SHIP: usize = 3;
const TRIBAL_LAND: usize = 41;

pub(super) fn points() -> Vec<Point> {
    vec![
        SETTLED.point(),
        HOME.point(),
        REMAINING.point(),
        UNREST.point(),
        MIGRATORY.point(),
        MIGRATE.point(),
        MIGRATION_COST.point(),
        DATE.point(),
        NOMAD.point(),
        ADD.point(),
        DISCONNECTED.point(),
        SETTLE.point(),
        GAINS.point(),
        SETTLE_COST.point(),
        ASSIMILATION.point(),
        INIT_SET.point(),
        COPY_SET.point(),
        SCALE_SET.point(),
        FORMAT_SET.point(),
        DROP_SET.point(),
        USES_PAPACY.point(),
        CURIA.point(),
        GRANT_HOLDER.point(),
        Point::keep(HOSTILITY_TIP, "40 55 53 56 57 41 54 41 56 41 57 48 8d ac 24 70", "Native aggressiveness and uprising tooltip"),
        Point::keep(0xe36f99, "49 8b 86 60 05 00 00", "Colony province in aggressiveness tooltip").uses(&[COLONY_PROVINCE]),
        Point::keep(0xe3398f, "48 8b 51 28 48 8b 8a b8 01 00 00 8b 51 7c", "Colony natives terrain frame").uses(&[
            Province::GEOMETRY,
            NATIVES_TERRAIN,
            NATIVES_FRAME,
        ]),
        Point::keep(0xe362e2, "48 63 05 97 81 50 01", "Ferocity damage bonus per point").uses(&[FEROCITY_DAMAGE]),
        Point::keep(0xe36437, "4c 8b 88 30 04 00 00", "Native assimilation static modifier").uses(&[ASSIMILATION_SET]),
        Point::keep(0xe32bf7, "48 8b 88 a0 08 00 00 4c 8b 41 10 49 81 c0 f8 00 00 00", "Colonial region display name").uses(&[
            Province::COLONIAL_REGION,
            COLONIAL_DEF,
            COLONIAL_NAME,
        ]),
        Point::keep(0xe32c95, "48 8b 89 78 05 00 00", "Religion papacy state").uses(&[Religion::PAPACY]),
        Point::keep(0xe35db1, "48 8b 48 58", "Papal country tag").uses(&[PAPAL_TAG]),
        Point::keep(0xe330bf, "49 8b 57 48 48 83 c2 20", "Assigned colonist name").uses(&[ENVOY, NAME]),
        Point::keep(0xe330df, "ff 90 b8 00 00 00", "Colonist progress").uses(&[construction::COMPLETION]),
        Point::keep(0xe35a1e, "48 8d 48 10 48 8b 01 4d 8b 85 60 05 00 00 48 8d 55 68 ff 50 18", "Colonist progress tooltip").uses(&[
            Construction::DESCRIPTION,
            COLONY_PROVINCE,
            construction::PROGRESS_TIP,
        ]),
        Point::method(0x1c4b5f0, construction::COMPLETION, 0x24fff0, "Colonist construction progress"),
        Point::method(0x1c4b9e8, construction::COMPLETION, 0x24fff0, "Minority expulsion progress"),
        Point::method(0x1c4b5f0, 0xc0, 0x255c70, "Colonist is traveling"),
        Point::method(0x1c4b9e8, 0xc0, 0x255c70, "Expelling colonist is traveling"),
        Point::method(0x1c4b5f0, actions::RECALL_TIP, 0x255d20, "Ordinary colonist recall tooltip"),
        Point::method(0x1c4b9e8, actions::RECALL_TIP, 0x264cf0, "Expelling colonist recall tooltip"),
        Point::keep(0xe32b0c, "4d 8b b5 78 9a 00 00", "Actor's tribe").uses(&[Country::NATIVE]),
        Point::keep(0xe32b32, "48 8b 89 88 04 00 00", "Colony tribal land holder").uses(&[Province::TRIBAL_OWNER]),
        Point::keep(0xe3468f, "f7 2d 43 9c 50 01", "Migration cooldown years").uses(&[MIGRATION_YEARS]),
        Point::keep(0xe3469f, "69 ca 38 22 00 00", "Migration cooldown hours per year").uses(&[HOURS_PER_YEAR]),
        Point::keep(0xe346ce, "8b 0d 00 9c 50 01", "Power gained by migrating").uses(&[MIGRATION_POWER]),
        Point::keep(0xe38ada, "49 8b 86 b0 24 00 00 49 8b 8e b8 24 00 00", "States checked for lost ships").uses(&[Country::STATES]),
        Point::keep(0xe38afc, "48 8b 47 10 48 8b 7f 1c 4c 8b 68 10", "State owner and area").uses(&[STATE_RECORD, STATE_OWNER, AREA]),
        Point::keep(0xe38b16, "4d 8b a5 90 00 00 00 4d 2b a5 88 00 00 00", "Provinces in a state area").uses(&[PROVINCES]),
        Point::keep(0xe38b8a, "ff 50 70 3c 03", "Migration warns of ship construction").uses(&[KIND, SHIP]),
        Point::keep(0xe37ec2, "c7 47 44 28 2f 00 00", "Abandon colony command token"),
        Point::method(0x1c642a0, 0x20, 0x445bb0, "Read abandon colony country and location"),
        Point::keep(0xe3c52f, "c7 40 44 ff 2e 00 00", "Migration command token"),
        Point::method(0x1c39290, 0x20, 0xc0c30, "Read migration members"),
        Point::keep(0xc8fac, "4c 8d 47 08", "Migration reads province before country"),
        Point::keep(0xe3c2ab, "c7 40 44 b3 2a 00 00", "Tribal land spending command token"),
        Point::keep(0xe3c2da, "48 c7 46 68 29 00 00 00", "Tribal land spending category and skill").uses(&[TRIBAL_LAND]),
        Point::method(eu4_harmony_core_native::objects::commands_rva::SPEND_POWER, 0x20, 0x2a7530, "Read tribal land spending"),
        Point::keep(0xe3c43a, "c7 40 44 0c 3b 00 00", "Settle tribe command token"),
        Point::method(0x1c39338, 0x20, 0xc41e0, "Read tribe settlement members"),
    ]
}

fn abandon(actor: Tag, owner: Tag, province: ProvinceId) -> Option<String> {
    (owner.valid() && owner.index() == actor.index())
        .then(|| write("abandon_colony", Block::new().tag("country", actor.letters()).word("location", province.get())))
}

fn migration(actor: Tag, province: ProvinceId) -> String {
    let members = Block::new().word("dummy", province.get()).tag("dummy", actor.letters());
    write("migrate", Block::new().block("members", members))
}

fn home_id(array: crate::ProvinceArray, reference: usize) -> Option<ProvinceId> {
    let offset = reference.checked_sub(array.first)?;
    let slot = offset / Province::SIZE;
    if !offset.is_multiple_of(Province::SIZE) || slot >= array.count {
        return None;
    }
    ProvinceId::new(u32::try_from(slot).ok()?)
}

fn envoy(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page, job: Construction, arrived: bool) -> GResult<()> {
    let at = job.addr();
    let progress = construction::completion(m, job)?;
    page.colony.progress = Some(((progress as f32 / 1000.) as f64 * 100.).clamp(0., 100.) as u8);
    let progress_tip = construction::progress_tip(m, job, p)?;
    page.explain_pair(Field::ColonistProgress, trim_tooltip_bytes(progress_tip.main.as_bytes()), trim_tooltip_bytes(progress_tip.delayed.as_bytes()))?;
    let envoy = m.ptr(at + ENVOY)?;
    if envoy != 0 {
        let envoy_name = game_string::read(m, envoy + NAME)?;
        page.put(Field::ColonistName, &envoy_name)?;
        let job_country = job.country(m)?;
        if job_country.valid() {
            let country_name = details::country_name(m, job_country)?;
            let key = if arrived { c"COLONIST_WORKINGNAME" } else { c"COLONIST_TRAVELING" };
            let tip = localized(
                m,
                key,
                [(c"NAME", Value::Text(&envoy_name)), (c"COUNTRY", Value::Text(&country_name)), (c"PROVINCE", Value::Text(details::province_name(page)))],
            )?;
            page.explain(Field::ColonistName, trim_tooltip_bytes(tip.as_bytes()))?;
        }
    }
    let status = if !arrived {
        let days = REMAINING.target().call(m, [at, &raw const ctx.date as usize])? as i32;
        localized(m, c"COLONIST_ARRIVAL_DATE", [(c"DAYS", Value::Text(days.to_string().as_bytes()))])?
    } else {
        let home = HOME.target().call(m, [p.addr()])?;
        let map = crate::province_array(m, ctx.world)?;
        if let Some(id) = home_id(map, home) {
            let origin = map.get(id.get() as usize).ok_or_else(|| "missing colonist home".to_string())?;
            let name = origin.geometry(m)?.ok_or_else(|| "missing colonist home geometry".to_string())?.name().read(m)?;
            page.colony.home = Some(id);
            localized(m, c"MINORITY_EXPULSION_WORKING", [(c"PROVINCE", Value::Text(&name))])?
        } else {
            localized(m, c"COLONIST_WORKING", [])?
        }
    };
    page.put(Field::ColonistStatus, status.as_bytes())
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page, job: Option<Construction>, arrived: bool) -> GResult<()> {
    if let Some(job) = job {
        envoy(m, ctx, p, page, job, arrived)?;
    } else {
        let country = if page.owner.valid() { details::country_name(m, page.owner)? } else { Vec::new() };
        let tip = localized(m, c"ABANDONCOLONY", [(c"COUNTRY", Value::Text(&country))])?;
        page.choice(Action::AbandonColony, tip.as_bytes(), abandon(page.actor, page.owner, page.province))?;
    }
    page.colony.settled = SETTLED.target().call(m, [p.addr()])? as u8 != 0;
    let holder = Tag(m.u64(p.addr() + Province::TRIBAL_OWNER)?);
    if page.colony.settled {
        let unrest = reads::unrest(m, p)?;
        let value = game_string::written(m, |out| UNREST.target().call(m, [out, &raw const unrest as usize, 0]))?.1;
        page.put(Field::Unrest, reads::colored(b'Y', &value))?;
    } else if holder.valid() {
        let owner = details::country_name(m, holder)?;
        let tip = localized(m, c"PROVINCE_TRIBAL_LAND", [(c"PROV", Value::Text(details::province_name(page))), (c"OWNER", Value::Text(&owner))])?;
        page.put(Field::TribalOwner, [owner.as_slice(), b"@", &holder.letters()].concat())?;
        page.explain(Field::TribalOwner, tip.as_bytes())?;
    }
    let native = ctx.country.native(m)?;
    let reforms = REFORMS.target().call(m, [ctx.country.addr()])?;
    if reforms != 0 && MIGRATORY.target().call(m, [reforms])? as u8 != 0 {
        migrate(m, ctx, p, page, native)?;
    }
    if native != 0 && NOMAD.target().call(m, [ctx.country.addr()])? as u8 == 0 {
        if holder.index() == page.actor.index() {
            settle(m, p, page, native)?;
        } else {
            add_land(m, p, page, native)?;
        }
    }
    Ok(())
}

fn add_land(m: &Memory, p: Province, page: &mut Page, native: usize) -> GResult<()> {
    let name = details::province_name(page);
    let main = localized(m, c"ADD_TRIBAL_LAND", [(c"PROV", Value::Text(name))])?;
    let (allowed, why) = game_string::written(m, |out| ADD.target().call(m, [native, p.addr(), out]))?;
    if allowed as u8 == 0 {
        return page.choice_pair(Action::AddTribalLand, main.as_bytes(), why, None);
    }
    let cost = Spending::about_province(m, TRIBAL_LAND, p.addr(), 0)?.cost(m, page.actor)?;
    let body = |key| localized(m, key, [(c"PROV", Value::Text(name)), (c"COST", Value::Fixed(cost.wrapping_mul(1000)))]);
    let key = if DISCONNECTED.target().call(m, [native, page.province.get() as usize])? as u8 != 0 {
        c"CONFIRM_CANCEL_ADD_TRIBAL_LAND_ABANDON_DESC"
    } else {
        c"CONFIRM_CANCEL_ADD_TRIBAL_LAND_DESC"
    };
    let prompt = ConfirmPrompt { title: localized(m, c"CONFIRM_CANCEL_ADD_TRIBAL_LAND", [])?, body: body(key)? };
    let tip = Tip::new(main, body(c"ADD_TRIBAL_LAND_DESC")?);
    page.offer(Action::AddTribalLand, tip, Some(actions::spend(page.actor, page.province, TRIBAL_LAND, 0)), Some(prompt))
}

fn power_lines(m: &Memory, key: &CStr, costs: [i32; 3]) -> GResult<Vec<u8>> {
    let mut lines = Vec::new();
    for (cost, kind) in costs.into_iter().zip([c"ADM", c"DIP", c"MIL"]) {
        if cost > 0 {
            let power = localized(m, kind, [])?;
            lines.extend(localized(m, key, [(c"COST", Value::Integer(cost)), (c"POWER", Value::Text(power.as_bytes()))])?.as_bytes());
        }
    }
    Ok(lines)
}

fn settle(m: &Memory, p: Province, page: &mut Page, native: usize) -> GResult<()> {
    let main = localized(m, c"PROVINCE_SETTLE_TOOLTIP", [(c"PROV", Value::Text(details::province_name(page)))])?;
    let (allowed, why) = game_string::written(m, |out| SETTLE.target().call(m, [native, p.addr(), 0, out]))?;
    if allowed as u8 == 0 {
        return page.choice_pair(Action::Settle, main.as_bytes(), why, None);
    }
    let mut costs = [0i32; 3];
    let [adm, dip, mil] = costs.each_mut().map(|v| v as *mut i32 as usize);
    SETTLE_COST.target().call(m, [native, adm, dip, mil])?;
    let mut gains = [0i32; 3];
    let [adm, dip, mil] = gains.each_mut().map(|v| v as *mut i32 as usize);
    GAINS.target().call(m, [native, adm, dip, mil])?;
    let [adm, dip, mil] = gains.map(Value::Integer);
    let mut delayed = localized(m, c"PROVINCE_SETTLE_TOOLTIP_DESC", [(c"ADM", adm), (c"DIP", dip), (c"MIL", mil)])?.into_bytes();
    delayed.extend(power_lines(m, c"SETTLE_PROVINCE_COST", costs)?);
    prompts::settle(m, page, costs, gains, Some(Tip::new(main, text(delayed)?)))
}

fn migrate(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page, native: usize) -> GResult<()> {
    let name = details::province_name(page);
    let main = localized(m, c"PROVINCE_MIGRATE_TOOLTIP", [(c"PROV", Value::Text(name))])?;
    let (allowed, mut delayed) = game_string::written(m, |out| MIGRATE.target().call(m, [ctx.country.addr(), p.addr(), 0, 0, 0, out]))?;
    if allowed as u8 == 0 {
        return page.choice_pair(Action::Migrate, main.as_bytes(), delayed, None);
    }
    let mut body = localized(m, c"CONFIRM_MIGRATE_TEXT", [(c"PROV", Value::Text(name))])?.into_bytes();
    if native == 0 {
        delayed = migration_reward(m, ctx, name)?;
        if !body.ends_with(b"\n") {
            body.push(b'\n');
        }
        body.push(b'\n');
        body.extend(&delayed);
    } else {
        let mut costs = [0i32; 3];
        let [adm, dip, mil] = costs.each_mut().map(|v| v as *mut i32 as usize);
        MIGRATION_COST.target().call(m, [ctx.country.addr(), p.addr(), adm, dip, mil, 0])?;
        let lines = power_lines(m, c"MIGRATE_PROVINCE_COST", costs)?;
        delayed.extend(&lines);
        body.extend(lines);
    }
    if building_ships(m, ctx)? {
        body.extend(localized(m, c"WARNING_CONSTRUCTION_LOST", [])?.as_bytes());
    }
    let prompt = ConfirmPrompt { title: localized(m, c"CONFIRM_MIGRATE", [])?, body: text(body)? };
    page.offer(Action::Migrate, Tip::new(main, text(delayed)?), Some(migration(page.actor, page.province)), Some(prompt))
}

fn migration_reward(m: &Memory, ctx: &Ctx, name: &[u8]) -> GResult<Vec<u8>> {
    let country = details::country_name(m, ctx.player)?;
    let capital = ctx.country.capital(m)?.ok_or_else(|| "missing migration capital".to_string())?;
    let old = capital.geometry(m)?.ok_or_else(|| "missing migration capital geometry".to_string())?.name().read(m)?;
    let years = m.i32(m.at(MIGRATION_YEARS))? / 1000;
    let next = ctx.date.wrapping_add(years.wrapping_mul(HOURS_PER_YEAR as i32));
    let date = game_string::written(m, |out| DATE.target().call(m, [&raw const next as usize, out, 0]))?.1;
    let power = (m.i32(m.at(MIGRATION_POWER))? / 1000).to_string();
    Ok(game_string::localized_with(
        m,
        c"MIGRATE_TO_DESC".as_ptr() as usize,
        &[
            (c"COUNTRY", &country),
            (c"NEWPROV", name),
            (c"OLDPROV", &old),
            (c"DATE", &date),
            (c"ADM", power.as_bytes()),
            (c"DIP", power.as_bytes()),
            (c"MIL", power.as_bytes()),
        ],
    )?)
}

fn building_ships(m: &Memory, ctx: &Ctx) -> GResult<bool> {
    let map = crate::province_array(m, ctx.world)?;
    for state in containers::pointers(m, ctx.country.addr() + Country::STATES, containers::MOST)? {
        let area = m.ptr(m.ptr(state + STATE_RECORD)? + AREA)?;
        let owner = Tag(m.u64(state + STATE_OWNER)?);
        for entry in containers::entries(m, area + PROVINCES, size_of::<i32>(), map.count)? {
            let Some(p) = map.get(m.u32(entry)? as usize) else { continue };
            if owner.valid() && owner.index() != p.owner(m)?.index() {
                continue;
            }
            for item in p.constructions().read(m, 4096)? {
                if m.call(m.vslot(item.addr(), KIND)?, &[item.addr()])? as u8 == SHIP as u8 {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

pub(super) fn colony_details(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    natives_info(m, ctx, p, page)?;
    colonial_region_info(m, ctx, p, page)
}

fn natives_info(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    if let Some(g) = p.geometry(m)? {
        let terrain = m.ptr(g.addr() + NATIVES_TERRAIN)?;
        if terrain != 0 {
            page.colony.natives_icon = m.i32(terrain + NATIVES_FRAME)?;
        }
    }
    if let Some(culture) = p.culture(m)? {
        let name = game_string::read(m, culture.addr() + cultures::culture::NAME)?;
        let group = culture.group(m)?;
        let group_name = if group != 0 { game_string::read(m, group + CULTURE_GROUP_NAME)? } else { Vec::new() };
        page.explain(
            Field::NativesIcon,
            localized(m, c"COLONY_NATIVE_CULTURE", [(c"CULTURE", Value::Text(&name)), (c"CULTUREGROUP", Value::Text(&group_name))])?,
        )?;
    }
    let pop = m.i32(p.addr() + reads::POPULATION)?;
    let shown_pop = ((pop / 1000) * 100).to_string();
    let mut pop_tip = localized(m, c"COLONYNATIVE", [(c"NUMBER", Value::Text(shown_pop.as_bytes()))])?.into_bytes();
    if pop > 0 {
        let mut multiplier = 0i32;
        ASSIMILATION.target().call(m, [p.addr(), &raw mut multiplier as usize, ctx.player.0 as usize])?;
        let base_set = m.ptr(STATIC_MODIFIERS.call(m, [])? + ASSIMILATION_SET)?;
        if base_set != 0 {
            #[repr(align(16))]
            struct TempSet([u8; 0x100]);
            let mut storage = TempSet([0; 0x100]);
            let at = storage.0.as_mut_ptr() as usize;
            INIT_SET.target().call(m, [at])?;
            let formatted = (|| -> GResult<Vec<u8>> {
                COPY_SET.target().call(m, [at, base_set])?;
                SCALE_SET.target().call(m, [at, &raw const multiplier as usize])?;
                Ok(game_string::written(m, |out| FORMAT_SET.target().call(m, [at, out, 0, 0, 0, RouteOptions::NO_TAG as usize, 0]))?.1)
            })();
            DROP_SET.target().call(m, [at])?;
            let effects = formatted?;
            pop_tip.extend(localized(m, c"COLO_BONUS_AT_CITY2", [(c"EFFECT", Value::Text(&effects))])?.as_bytes());
        }
    }
    page.explain(Field::Natives, pop_tip)?;

    let raw_ferocity = m.i32(p.addr() + reads::FEROCITY)?;
    let bonus = ((i64::from(raw_ferocity) * 1000) * i64::from(m.i32(m.at(FEROCITY_DAMAGE))?) / 1000) as i32;
    let amount = economics::decimal(m, bonus, 1)?;
    page.explain_pair(
        Field::Ferocity,
        localized(m, c"COLONYNATIVEFERBONUS", [(c"AMOUNT", Value::Text(&amount))])?,
        game_string::localized(m, c"COLONYNATIVEFER".as_ptr() as usize)?,
    )?;

    let mut panel = [0usize; (COLONY_PROVINCE + 8) / 8];
    panel[COLONY_PROVINCE / 8] = p.addr();
    let hostility = super::tooltip(m, |out| HOSTILITY_TIP.call(m, [panel.as_ptr() as usize, out]))?;
    page.explain_pair(Field::Aggression, hostility.main.as_bytes(), hostility.delayed.as_bytes())
}

fn colonial_region_info(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let region = m.ptr(p.addr() + Province::COLONIAL_REGION)?;
    if region == 0 {
        return Ok(());
    }
    let def = m.ptr(region + COLONIAL_DEF)?;
    let valid_def = def != 0 && m.call(m.vslot(def, Province::VALID)?, &[def])? as u8 != 0;
    let region_name = if valid_def { game_string::read(m, def + COLONIAL_NAME)? } else { Vec::new() };
    let mut line = Vec::new();
    if !page.colony.settled && valid_def {
        line.push(b'\n');
        line.extend(&region_name);
        line.push(b' ');
    }
    if let Some(faith) = ctx.country.state_religion(m)? {
        if USES_PAPACY.target().call(m, [faith.addr()])? as u8 != 0 {
            let papacy = m.ptr(faith.addr() + Religion::PAPACY)?;
            if papacy != 0 {
                let curia = CURIA.target().call(m, [papacy])?;
                let mut holder = Tag::default();
                GRANT_HOLDER.target().call(m, [curia, &raw mut holder.0 as usize, region])?;
                if holder.valid() {
                    let holder_name = details::country_name(m, holder)?;
                    let who = [holder_name.as_slice(), b"(@", &holder.letters(), b")"].concat();
                    line.extend(localized(m, c"PAPAL_GRANT", [(c"WHO", Value::Text(&who))])?.as_bytes());
                    let main = localized(m, c"PAPAL_GRANTED", [(c"COLONIAL_REGION", Value::Text(&region_name)), (c"COUNTRY", Value::Text(&holder_name))])?;
                    let papal_tag = Tag(m.u64(papacy + PAPAL_TAG)?);
                    let delayed = if !page.colony.settled && holder.index() != page.actor.index() && papal_tag.valid() {
                        let papal_name = details::country_name(m, papal_tag)?;
                        localized(m, c"PAPAL_GRANT_ADVISE", [(c"COUNTRY", Value::Text(&holder_name)), (c"PAPALNATION", Value::Text(&papal_name))])?
                    } else {
                        GameText::empty()
                    };
                    page.explain_pair(Field::ColonialRegion, main.as_bytes(), delayed.as_bytes())?;
                }
            }
        }
    }
    if !line.is_empty() {
        page.put(Field::ColonialRegion, line)?;
    }
    Ok(())
}
