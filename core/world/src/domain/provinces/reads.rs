use super::*;
use crate::domain::CheckedCall;
use crate::{domain::governance::cultures, modifiers, Country};
use eu4_harmony_core_native::objects::Culture as NativeCulture;
use eu4_harmony_core_native::objects::{
    campaign::functions::SUPPLY_LIMIT, list, BattleCountry, BattleSide, EdictDefinition, Leader as ArmyLeader, ProvinceGeometry,
};
use Field::*;

pub(super) const WAR_SCALE: usize = 0x233fa50;
pub(super) const PROVINCE_DEFENSE: i32 = 0x80;
pub(super) const COUNTRY_DEFENSE: i32 = 0x7f;

static UNREST: CheckedCall<3> = CheckedCall::direct(0x1375748, "e8 d3 1b 69 ff", "local unrest");
pub(super) static MEN: CheckedCall<7> = CheckedCall::direct(0x1371275, "e8 c6 a4 69 ff", "manpower from the province");
pub(super) static SAILORS: CheckedCall<6> = CheckedCall::direct(0x1371308, "e8 c3 b3 69 ff", "sailors from the province");
pub(super) static TRADE: CheckedCall<7> = CheckedCall::direct(0x137214d, "e8 7e 1e 6a ff", "trade value from the province");
pub(super) static OUTPUT: CheckedCall<5> = CheckedCall::direct(0x1372267, "e8 34 f0 69 ff", "goods produced");
static SETTLERS: CheckedCall<4> = CheckedCall::direct(0xe320a7, "e8 74 66 bc ff", "yearly settlers");
const PHASE_DAY: usize = 0x38;
static LENGTH: CheckedCall<2> = CheckedCall::direct(0x13ae784, "e8 b7 3b e9 fe", "siege phase length");
static DEFENSE: CheckedCall<3> = CheckedCall::direct(0x13ae644, "e8 77 32 e9 fe", "fort defensiveness");
static ABILITY: CheckedCall<3> = CheckedCall::direct(0x13ae65a, "e8 11 37 e9 fe", "attacker siege ability");
static TAX_REVENUE: CheckedCall<7> = CheckedCall::direct(0x1351b0b, "e8 70 e9 6b ff", "annual tax for state income");
static OUTPUT_REVENUE: CheckedCall<8> = CheckedCall::direct(0x1351b55, "e8 56 12 6c ff", "annual production for state income");
static PHASE: CheckedCall<2> = CheckedCall::direct(0x13ae2e0, "e8 cb 2a e9 fe", "siege phase");
static CHANCE: CheckedCall<3> = CheckedCall::direct(0x13ae2f2, "e8 b9 3f e9 fe", "siege chance");
static GUNS: CheckedCall<2> = CheckedCall::direct(0x13aeebb, "e8 10 3d e9 fe", "artillery modifier");
static COAST: CheckedCall<1> = CheckedCall::direct(0x13aef16, "e8 25 45 e9 fe", "blockade modifier");
static WALLS: CheckedCall<2> = CheckedCall::direct(0x13aef73, "e8 28 48 e9 fe", "fort penalty");
static GENERAL: CheckedCall<1> = CheckedCall::direct(0x13aec7c, "e8 ff 11 e7 fe", "siege leader");
static SIEGE_NAME: CheckedCall<2> = CheckedCall::direct(0x13acbc8, "e8 33 dd e8 fe", "siege name");
static REGIMENTS_NEEDED: CheckedCall<1> = CheckedCall::direct(0x13b0831, "e8 ba e5 66 ff", "regiments needed to advance siege");
static SIDE_CATEGORY_MEN: CheckedCall<3> = CheckedCall::direct(0x13b053b, "e8 20 29 9c ff", "besieging soldiers by category");
const ENOUGH_MEN: usize = 0x75;
const UNIT_ATTRITION: usize = 0x138;
const FORT_MEN: usize = 0x400;
pub(super) const SIEGE_GAIN: usize = 0x404;
pub(super) const POPULATION: usize = 0x590;
const HOSTILITY: usize = 0x598;
pub(super) const FEROCITY: usize = 0x594;
const PARTICIPATION: usize = 0x100;
const PARTICIPATION_END: usize = 0x108;
pub(super) const AREA: usize = 0x40;
pub(super) const AREA_NAME: usize = 0x68;
const REGION: usize = 0x18;
const REGION_NAME: usize = 0x30;
const COMBAT: usize = 0x10;
const DEFENDING: usize = 0x28;
const ATTACKING: usize = 0x20;
const FIRST_COUNTRY: usize = 0x10;
pub(super) const BREACH: usize = 0x60;
const DIE: usize = 0x6c;
pub(super) static IMPROVE: CheckedCall<6> = CheckedCall::direct(0x1375251, "e8 ca 47 07 ff", "Development price");
pub(super) static MONTHLY_TAX: CheckedCall<6> = CheckedCall::direct(0x1375301, "e8 fa b0 69 ff", "Monthly tax");
pub(super) static MONTHLY_OUTPUT: CheckedCall<4> = CheckedCall::direct(0x1375386, "e8 25 c7 69 ff", "Monthly production");
pub(super) static PERCENT: CheckedCall<4> = CheckedCall::direct(0x1375492, "e8 09 8d 14 00", "Devastation percentage");
static TOLERATED: CheckedCall<3> = CheckedCall::direct(0x13766f5, "e8 06 7c ff fe", "Accepted religion");
pub(super) static CONVERTING: CheckedCall<1> = CheckedCall::direct(0x136f2b7, "e8 64 b0 6a ff", "Missionary present");
static MAY_CONVERT: CheckedCall<2> = CheckedCall::direct(0x136f2aa, "e8 21 56 fe fe", "Religion warning");
static FORMAT_MEN: CheckedCall<3> = CheckedCall::direct(0x13712c2, "e8 49 79 77 ff", "Format manpower");
pub(super) static WAR_COST: CheckedCall<6> = CheckedCall::direct(0x137193b, "e8 00 6c 6a ff", "Province war score");
pub(super) static ATTRITION: CheckedCall<3> = CheckedCall::direct(0x1371570, "e8 6b b0 68 ff", "Province attrition");
pub(super) static GARRISON: CheckedCall<3> = CheckedCall::direct(0x1371653, "e8 08 d2 69 ff", "Maximum garrison");
static FORMAT_SUPPLY: CheckedCall<2> = CheckedCall::direct(0x1371549, "e8 32 09 01 00", "Supply limit text");
static FORMAT_INTEGER: CheckedCall<4> = CheckedCall::direct(0x1371375, "e8 d6 24 39 00", "Province whole number");
pub(super) static FORMAT_COST: CheckedCall<4> = CheckedCall::direct(0x13752ab, "e8 90 e9 38 00", "Province cost text");
static FORMAT_UNREST: CheckedCall<2> = CheckedCall::direct(0x13757dc, "e8 7f c3 00 00", "Province unrest text");
pub(super) fn points() -> Vec<Point> {
    vec![
        FORMAT_SUPPLY.point(),
        FORMAT_INTEGER.point(),
        FORMAT_COST.point(),
        FORMAT_UNREST.point(),
        IMPROVE.point(),
        MONTHLY_TAX.point(),
        MONTHLY_OUTPUT.point(),
        PERCENT.point(),
        TOLERATED.point(),
        CONVERTING.point(),
        MAY_CONVERT.point(),
        FORMAT_MEN.point(),
        WAR_COST.point(),
        ATTRITION.point(),
        GARRISON.point(),
        Point::keep(0x1371940, "48 63 0d 09 e1 fc 00", "Province war score scale").uses(&[WAR_SCALE]),
        Point::keep(0x137171b, "41 b8 80 00 00 00", "Local fort defense").uses(&[PROVINCE_DEFENSE as usize]),
        Point::keep(0x137175f, "41 b8 7f 00 00 00", "National fort defense").uses(&[COUNTRY_DEFENSE as usize]),
        UNREST.point(),
        MEN.point(),
        SAILORS.point(),
        TRADE.point(),
        OUTPUT.point(),
        SETTLERS.point(),
        LENGTH.point(),
        DEFENSE.point(),
        ABILITY.point(),
        Point::keep(0x13ae77b, "69 59 38 e8 03 00 00", "day in siege phase").uses(&[PHASE_DAY]),
        TAX_REVENUE.point(),
        OUTPUT_REVENUE.point(),
        PHASE.point(),
        CHANCE.point(),
        GUNS.point(),
        COAST.point(),
        WALLS.point(),
        Point::keep(0x22a58e, "48 8b 5f 28", "defending siege side").uses(&[DEFENDING]),
        GENERAL.point(),
        SIEGE_NAME.point(),
        REGIMENTS_NEEDED.point(),
        SIDE_CATEGORY_MEN.point(),
        Point::keep(0x13ae317, "0f b6 50 75", "siege has enough men").uses(&[ENOUGH_MEN]),
        Point::keep(0x13b0115, "8b 8a 38 01 00 00", "besieging unit attrition").uses(&[UNIT_ATTRITION]),
        Point::keep(0x1374103, "44 8b 87 28 04 00 00 8b 97 f0 2d 00 00 8b 87 f4 2d 00 00", "autonomy bounds").uses(&[
            Province::LOCAL_AUTONOMY,
            Province::AUTONOMY_FLOOR,
            Province::AUTONOMY_CEILING,
        ]),
        Point::keep(0x137572e, "8b 81 e4 2d 00 00", "unrest before national effects").uses(&[Province::BASE_UNREST]),
        Point::keep(0x13715db, "8b 81 00 04 00 00", "fort garrison").uses(&[FORT_MEN]),
        Point::keep(0x13adcd6, "f7 a9 04 04 00 00", "siege progress").uses(&[SIEGE_GAIN]),
        Point::keep(0x1371e6c, "41 8b 82 90 08 00 00", "province trade power").uses(&[Province::LOCAL_TRADE_POWER]),
        Point::keep(0xe33738, "48 8b 8e 60 05 00 00 8b 91 90 05 00 00", "native population").uses(&[POPULATION]),
        Point::keep(0xe337bd, "8b 99 98 05 00 00", "native aggressiveness").uses(&[HOSTILITY]),
        Point::keep(0xe33899, "8b 99 94 05 00 00", "native ferocity").uses(&[FEROCITY]),
        Point::keep(0x134736b, "48 8b 52 40 48 83 c2 68", "area name").uses(&[AREA, AREA_NAME]),
        Point::keep(0x134742c, "48 8b 52 18 48 83 c2 30", "region name").uses(&[REGION, REGION_NAME]),
        Point::keep(0x23c492, "4c 8d 41 10", "siege identity").uses(&[COMBAT]),
        Point::keep(0x13ada13, "48 8b 40 20 48 8b 88 08 01 00 00 48 2b 88 00 01 00 00", "attacking countries").uses(&[
            ATTACKING,
            PARTICIPATION,
            PARTICIPATION_END,
        ]),
        Point::keep(0x13addbd, "49 8b 51 10", "siege participant tag").uses(&[FIRST_COUNTRY]),
        Point::keep(0x13ae310, "83 78 60 00", "wall breach").uses(&[BREACH]),
        Point::keep(0x13af03d, "41 8b 40 6c", "last siege roll").uses(&[DIE]),
        Point::keep(0x13aec96, "8b 7b 44", "siege pips").uses(&[ArmyLeader::SIEGE]),
    ]
}
fn localized(m: &Memory, token: u32) -> GResult<Vec<u8>> {
    let Some(name) = crate::commands::type_name(m, token) else { return Ok(vec![]) };
    let key = std::ffi::CString::new(name).map_err(|e| e.to_string())?;
    Ok(game_string::localized(m, key.as_ptr() as usize)?)
}
fn out(i: &mut i32) -> usize {
    std::ptr::from_mut(i) as usize
}
pub(super) fn annual_income(m: &Memory, p: Province) -> GResult<i64> {
    let a = p.addr();
    let autonomy = m.i32(a + Province::LOCAL_AUTONOMY)?.max(m.i32(a + Province::AUTONOMY_FLOOR)?).min(m.i32(a + Province::AUTONOMY_CEILING)?);
    let mut tax = 0;
    let mut production = 0;
    let mut base = 0;
    let mut multiplier = 0;
    let mut adjustment = 0;
    TAX_REVENUE.target().call(m, [a, out(&mut tax), &raw const autonomy as usize, 0, 0, out(&mut base), out(&mut multiplier)])?;
    base = 0;
    multiplier = 0;
    OUTPUT_REVENUE.target().call(m, [a, out(&mut production), out(&mut base), out(&mut multiplier), out(&mut adjustment), 0, 0, 0])?;
    Ok(i64::from(tax) + i64::from(production))
}
pub(in crate::domain) fn region_name(m: &Memory, geometry: ProvinceGeometry) -> GResult<Option<Vec<u8>>> {
    let area = m.ptr(geometry.addr() + AREA)?;
    if area == 0 {
        return Ok(None);
    }
    let region = m.ptr(area + REGION)?;
    Ok((region != 0).then(|| game_string::read(m, region + REGION_NAME)).transpose()?)
}

pub(in crate::domain) fn unrest(m: &Memory, p: Province) -> GResult<i32> {
    let mut base = p.base_unrest(m)?;
    let mut value = 0;
    UNREST.target().call(m, [p.addr(), out(&mut value), out(&mut base)])?;
    Ok(value)
}

pub(super) fn colored(color: u8, name: &[u8]) -> Vec<u8> {
    [&[0xa7, color][..], name, b"\xa7!"].concat()
}

pub(super) fn acceptance(m: &Memory, owner: Country, culture: NativeCulture) -> GResult<Option<i32>> {
    let primary = owner.primary_culture(m)?;
    Ok(if primary == Some(culture) {
        Some(1)
    } else if cultures::accepts(m, owner, culture)? {
        Some(2)
    } else if primary.map(|c| c.group(m)).transpose()? == Some(culture.group(m)?) {
        Some(3)
    } else {
        None
    })
}

pub(super) fn decimal(value: i32, precision: usize) -> String {
    let absolute = value.unsigned_abs();
    let sign = if value < 0 { "-" } else { "" };
    let whole = absolute / 1000;
    if precision == 0 {
        return format!("{sign}{whole}");
    }
    let fraction = absolute % 1000 / 10u32.pow(3 - precision as u32);
    format!("{sign}{whole}.{fraction:0precision$}")
}

pub(super) fn income(value: i32) -> Vec<u8> {
    [&[0xa7, if value > 0 { b'G' } else { b'R' }][..], decimal(value, 2).as_bytes()].concat()
}

fn military(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let a = p.addr();
    let controller = crate::country(m, ctx, page.controller)?;
    let defense = modifiers::value(m, p.modifiers().addr(), PROVINCE_DEFENSE)?.wrapping_add(modifiers::value(
        m,
        modifiers::values(m, controller.addr())?,
        COUNTRY_DEFENSE,
    )?);
    let percent = format!("{}%", decimal(defense.wrapping_mul(100), 0));
    page.put(Defense, colored(if defense < 0 { b'R' } else { b'G' }, percent.as_bytes()))?;
    let mut raw = 0;
    WAR_COST.target().call(m, [a, out(&mut raw), page.actor.0 as usize, 0, 1, 0])?;
    let scaled = (i64::from(raw) * i64::from(m.i32(m.at(WAR_SCALE))?) / 1000) as i32;
    let mut score = game_string::written(m, |out| FORMAT_COST.target().call(m, [out, &raw const scaled as usize, 0, 0]))?.1;
    score.push(b'%');
    page.put(WarScore, score)?;
    page.put(Attrition, (ATTRITION.target().call(m, [a, 0, 0])? as i32).to_string())?;
    let level = p.fort_level(m)?;
    let mut maximum = 0;
    GARRISON.target().call(m, [a, out(&mut maximum), 0])?;
    page.put(Fort, if level > 0 { level.to_string() } else { String::new() })?;
    let men = if level > 0 { m.i32(a + FORT_MEN)? } else { 0 };
    page.garrison_raw = men;
    page.put(Garrison, if maximum == 0 { "-".into() } else { decimal(men, 0) })
}

pub(super) fn province(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    if let Some(g) = p.geometry(m)? {
        let name = g.name().read(m)?;
        page.put(Name, &name)?;
        page.put(CapitalName, crate::domain::dialogs::rename::capital_name(m, p, name)?)?;
        let area = m.ptr(g.addr() + AREA)?;
        if area != 0 {
            page.put(Area, game_string::read(m, area + AREA_NAME)?)?;
            if let Some(name) = region_name(m, g)? {
                page.put(Region, name)?
            }
        }
    }
    let d = crate::domain::development(m, p)?;
    let total = d.tax.saturating_add(d.production).saturating_add(d.manpower);
    for (field, n) in [(Tax, d.tax), (Production, d.production), (Manpower, d.manpower), (Development, total)] {
        page.put(field, crate::domain::whole_development(n).to_string())?
    }
    if page.query.view == View::Colony {
        if let Some(token) = crate::domain::culture_token(m, p)? {
            page.put(Culture, localized(m, token.0)?)?
        }
        if let Some(r) = p.religion(m)? {
            page.put(Religion, localized(m, r.token(m)?)?)?
        }
    } else {
        let owner = crate::country(m, ctx, page.owner)?;
        if let Some(culture) = p.culture(m)? {
            let color = match acceptance(m, owner, culture)? {
                Some(1 | 2) => b'G',
                Some(3) => b'Y',
                _ => b'R',
            };
            page.put(Culture, colored(color, &game_string::read(m, culture.addr() + cultures::culture::NAME)?))?;
        }
        if let Some(r) = p.religion(m)? {
            let accepted = TOLERATED.target().call(m, [owner.addr(), r.addr(), 0])? as u8 != 0;
            page.put(Religion, colored(if accepted { b'G' } else { b'R' }, &r.name().read(m)?))?;
            page.overview.religion = r.icon(m)?;
        }
        let missionary = CONVERTING.target().call(m, [p.addr()])? as u8 != 0;
        page.overview.bad_religion = page.owner == page.actor && !missionary && MAY_CONVERT.target().call(m, [owner.addr(), p.addr()])? as u8 != 0;
    }
    if let Some(g) = p.trade_good(m)? {
        page.put(Goods, localized(m, g.token(m)?)?)?
    }
    let dev = p.devastation(m)?;
    if page.query.view != View::Colony || ctx.country.native(m)? != 0 {
        page.put(Devastation, game_string::written(m, |s| PERCENT.target().call(m, [s, &raw const dev as usize, 2, 0]))?.1)?;
    }
    let a = p.addr();
    let mut value = 0;
    if page.query.view == View::Colony {
        page.put(Natives, (m.i32(a + POPULATION)? / 10).to_string())?;
        for (field, offset) in [(Aggression, HOSTILITY), (Ferocity, FEROCITY)] {
            page.put(field, m.i32(a + offset)?.to_string())?
        }
        let size = p.colony_size(m)?;
        page.settlement_percent = ((size / 1000 + 5) / 10).clamp(0, 100) as u8;
        page.put(Population, (size / 1000).to_string())?;
        if size > 0 && page.owner.valid() {
            let ((_, mut head), why) =
                game_string::written(m, |detail| game_string::written(m, |main| SETTLERS.target().call(m, [a, out(&mut value), main, detail])))?;
            if !why.is_empty() {
                head.push(b'\n');
                head.extend(why);
            }
            page.explain(Growth, head)?;
            page.put(Growth, (value / 1000).to_string())?;
        }
        return Ok(());
    }
    let autonomy = m.i32(a + Province::LOCAL_AUTONOMY)?.max(m.i32(a + Province::AUTONOMY_FLOOR)?).min(m.i32(a + Province::AUTONOMY_CEILING)?);
    page.put(Autonomy, colored(b'Y', format!("{:.1}%", autonomy.max(0) as f32 / 1000.0).as_bytes()))?;
    let hidden = p.fogged(m)? & Province::FOGGED_BIT != 0 && p.hidden(m)? & Province::HIDDEN_BIT != 0;
    let shown = if hidden {
        colored(b'Y', b"---")
    } else {
        let raw = unrest(m, p)?;
        game_string::written(m, |out| FORMAT_UNREST.target().call(m, [out, &raw const raw as usize]))?.1
    };
    page.put(Unrest, shown)?;
    if let Some(state) = p.state(m)? {
        page.prosperity_percent = (state.prosperity(m)? / 1000).clamp(0, 100) as u8;
        page.put(Prosperity, format!("{:.1}%", crate::thousandths(state.prosperity(m)?)))?;
        if let Some(def) = state.edict(m)?.map(|edict| edict.definition(m)).transpose()?.flatten() {
            let key = game_string::read(m, def.addr() + EdictDefinition::KEY)?;
            let key = std::ffi::CString::new(key).map_err(|e| e.to_string())?;
            page.put(Edict, game_string::localized(m, key.as_ptr() as usize)?)?;
        } else {
            page.put(Edict, game_string::localized(m, c"NO_CURRRENT_EDICT".as_ptr() as usize)?)?;
        }
    }
    military(m, ctx, p, page)?;
    SUPPLY_LIMIT.call(m, [a, out(&mut value), page.actor.0 as usize, 0, 0])?;
    page.put(Supply, game_string::written(m, |out| FORMAT_SUPPLY.target().call(m, [out, &raw const value as usize]))?.1)?;
    let mut scratch = [0u64; 2];
    let mut args = [0i32; 4];
    let (_, why) =
        game_string::written(m, |tip| MEN.target().call(m, [a, out(&mut value), tip, scratch.as_mut_ptr() as usize, out(&mut args[0]), out(&mut args[1]), 0]))?;
    page.explain_pair(AvailableManpower, why, game_string::localized(m, c"PROV_MANPOWER_AMOUNT".as_ptr() as usize)?)?;
    page.put(AvailableManpower, game_string::written(m, |s| FORMAT_MEN.target().call(m, [s, out(&mut value), 1000]))?.1)?;
    args.fill(0);
    let (_, why) = game_string::written(m, |tip| SAILORS.target().call(m, [a, out(&mut value), tip, 0, out(&mut args[0]), out(&mut args[1])]))?;
    page.explain_pair(Sailors, why, game_string::localized(m, c"PROV_SAILORS_AMOUNT".as_ptr() as usize)?)?;
    let mut sailors_buf = [0u8; 32];
    FORMAT_INTEGER.target().call(m, [sailors_buf.as_mut_ptr() as usize, &raw const value as usize, 0, 0])?;
    let sailors_len = sailors_buf.iter().position(|&b| b == 0).unwrap_or(sailors_buf.len());
    page.put(Sailors, &sailors_buf[..sailors_len])?;
    page.put(TradePower, decimal(p.local_trade_power(m)?, 1))?;
    args.fill(0);
    let (_, why) = game_string::written(m, |tip| {
        TRADE.target().call(m, [a, out(&mut value), out(&mut args[0]), out(&mut args[1]), tip, out(&mut args[2]), out(&mut args[3])])
    })?;
    page.explain(TradeValue, why)?;
    page.put(TradeValue, decimal(value, 2))?;
    args.fill(0);
    let (_, why) = game_string::written(m, |tip| OUTPUT.target().call(m, [a, out(&mut value), tip, out(&mut args[0]), out(&mut args[1])]))?;
    page.explain(Produced, why)?;
    page.put(Produced, decimal(value, 2))
}
pub(super) fn fort(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    let level = if p.is_mothballed(m)? { p.fort_level_mothballed(m)? } else { p.fort_level(m)? };
    page.put(Fort, level.to_string())?;
    let mut maximum = 0;
    GARRISON.target().call(m, [p.addr(), out(&mut maximum), 0])?;
    if maximum == 0 {
        page.put(Garrison, "-")?;
    } else {
        let mut men = if p.fort_level(m)? > 0 { m.i32(p.addr() + FORT_MEN)? / 1000 } else { 0 };
        let (_, formatted) = game_string::written(m, |s| FORMAT_MEN.target().call(m, [s, out(&mut men), 1000]))?;
        page.put(Garrison, formatted)?;
    }
    let needed = REGIMENTS_NEEDED.target().call(m, [p.addr()])? as i32;
    page.put(RegimentsNeeded, needed.to_string())?;
    page.put(Progress, (m.i32(p.addr() + SIEGE_GAIN)? / 1000).to_string())
}
pub(super) fn siege(m: &Memory, s: usize, page: &mut Page) -> GResult<bool> {
    let side = m.ptr(s + ATTACKING)?;
    if side == 0 {
        return Ok(false);
    }
    let first = m.ptr(side + PARTICIPATION)?;
    let end = m.ptr(side + PARTICIPATION_END)?;
    if first == 0 || end.saturating_sub(first) < BattleCountry::SIZE {
        return Ok(false);
    }
    page.attacker = Some(Tag(m.u64(first + FIRST_COUNTRY)?));
    page.combat = m.u64(s + COMBAT)?;
    let (_, title) = game_string::written(m, |out| SIEGE_NAME.target().call(m, [s, out]))?;
    page.put(Name, title)?;
    let day = m.i32(s + PHASE_DAY)?;
    let (length, why) = game_string::written(m, |tip| LENGTH.target().call(m, [s, tip]))?;
    let days = length as i32;
    page.explain(Timer, why)?;
    if days > 0 {
        page.siege_percent = ((i64::from(day) * 100 + i64::from(days) / 2) / i64::from(days)).clamp(0, 100) as u8;
        page.put(Timer, format!("{day} / {days}"))?;
    }
    let mut defense = 0;
    let mut ability = 0;
    let (_, mut details) = game_string::written(m, |tip| DEFENSE.target().call(m, [s, out(&mut defense), tip]))?;
    let (_, attack) = game_string::written(m, |tip| ABILITY.target().call(m, [s, out(&mut ability), tip]))?;
    if !attack.is_empty() {
        details.push(b'\n');
        details.extend(attack);
    }
    page.explain(FortDefense, details)?;
    let diff = defense.saturating_sub(ability);
    let mut fort_def = if diff >= 0 { b"\xa7G+".to_vec() } else { b"\xa7R".to_vec() };
    fort_def.extend(economics::decimal(m, diff.saturating_mul(100), 1)?);
    fort_def.extend_from_slice(b"%\xa7!");
    page.put(FortDefense, fort_def)?;
    let mut chance = 0;
    let phase = PHASE.target().call(m, [s, 0])?;
    CHANCE.target().call(m, [s, out(&mut chance), phase])?;
    let count = eu4_harmony_core_native::containers::span(first, end, BattleCountry::SIZE, 4096)?;
    let mut participating = false;
    for i in 0..count {
        if Tag(m.u64(first + i * BattleCountry::SIZE + FIRST_COUNTRY)?).index() == page.actor.index() {
            participating = true;
            break;
        }
    }
    let chance_color = if m.u8(s + ENOUGH_MEN)? == 0 {
        b'Y'
    } else if participating {
        b'G'
    } else {
        b'R'
    };
    page.put(Chance, colored(chance_color, format!("{}%", chance / 1000).as_bytes()))?;
    page.put(MoraleLabel, game_string::localized(m, c"MORALE".as_ptr() as usize)?)?;
    if m.i32(side + BattleSide::COUNT)? > 0 {
        let head = m.ptr(side + BattleSide::UNITS + list::HEAD)?;
        if head != 0 {
            let unit = m.ptr(head + list::ITEM)?;
            if unit != 0 {
                let attrition = m.i32(unit + UNIT_ATTRITION)?;
                page.put(AttackerAttrition, format!("{}%", decimal(attrition, 1)))?;
            }
        }
    }
    for (category, field, key) in [
        (0usize, AttackerInfantry, c"SIEGE_ATTACKER_INFANTRY_DESC"),
        (1, AttackerCavalry, c"SIEGE_ATTACKER_CAVALRY_DESC"),
        (2, AttackerArtillery, c"SIEGE_ATTACKER_ARTILLERY_DESC"),
    ] {
        let mut men = 0i32;
        SIDE_CATEGORY_MEN.target().call(m, [side + BattleSide::UNITS, out(&mut men), category])?;
        let (_, formatted) = game_string::written(m, |str_out| FORMAT_MEN.target().call(m, [str_out, out(&mut men), 1000]))?;
        let tip = game_string::localized_with(m, key.as_ptr() as usize, &[(c"NUM", formatted.as_slice())])?;
        page.put(field, formatted)?;
        page.explain(field, tip)?;
    }
    let general = eu4_harmony_core_native::objects::Leader::from_addr(GENERAL.target().call(m, [side])?);
    for (field, side) in [(AttackerLeader, side), (DefenderLeader, m.ptr(s + DEFENDING)?)] {
        if side == 0 {
            continue;
        }
        let Some(leader) = eu4_harmony_core_native::objects::Leader::from_addr(GENERAL.target().call(m, [side])?) else { continue };
        let mut name = leader.name().read(m)?;
        if !name.is_empty() {
            name.extend_from_slice(format!("\n{} / {} / {} / {}", leader.fire(m)?, leader.shock(m)?, leader.maneuver(m)?, leader.siege(m)?).as_bytes());
            page.put(field, name)?;
        }
    }
    for (field, call) in [(Artillery, &GUNS), (FortPenalty, &WALLS)] {
        let (amount, why) = game_string::written(m, |tip| call.target().call(m, [s, tip]))?;
        page.put(field, (amount as i32).to_string())?;
        page.explain(field, why)?;
    }
    let pips = general.map(|l| l.siege(m)).transpose()?.unwrap_or_default();
    for (field, n) in [(Field::Leader, pips), (Breach, m.i32(s + BREACH)?), (Roll, m.i32(s + DIE)?), (Blockade, COAST.target().call(m, [s])? as i32)] {
        page.put(field, n.to_string())?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn monthly_amounts_keep_their_sign_and_sum_before_truncation() {
        assert_eq!(income(29), b"\xa7G0.02");
        assert_eq!(income(18), b"\xa7G0.01");
        assert_eq!(income(29 + 18), b"\xa7G0.04");
        assert_eq!(income(0), b"\xa7R0.00");
        assert_eq!(income(-1209), b"\xa7R-1.20");
    }
    #[test]
    fn power_displays_one_digit_without_rounding() {
        assert_eq!(decimal(1860, 1), "1.8");
        assert_eq!(decimal(16530, 1), "16.5");
        assert_eq!(decimal(i32::MIN, 1), "-2147483.6");
    }
}
