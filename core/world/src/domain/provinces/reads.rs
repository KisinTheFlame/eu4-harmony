use super::*;
use crate::domain::CheckedCall;
use eu4_harmony_core_native::objects::{campaign::functions::SUPPLY_LIMIT, EdictDefinition, Leader as ArmyLeader, ProvinceGeometry};
use Field::*;

static UNREST: CheckedCall<3> = CheckedCall::direct(0x1375748, "e8 d3 1b 69 ff", "local unrest");
static MEN: CheckedCall<7> = CheckedCall::direct(0x1371275, "e8 c6 a4 69 ff", "manpower from the province");
static SAILORS: CheckedCall<6> = CheckedCall::direct(0x1371308, "e8 c3 b3 69 ff", "sailors from the province");
static TRADE: CheckedCall<7> = CheckedCall::direct(0x137214d, "e8 7e 1e 6a ff", "trade value from the province");
static OUTPUT: CheckedCall<5> = CheckedCall::direct(0x1372267, "e8 34 f0 69 ff", "goods produced");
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
const FORT_MEN: usize = 0x400;
const SIEGE_GAIN: usize = 0x404;
const LOCAL_POWER: usize = 0x890;
const POPULATION: usize = 0x590;
const HOSTILITY: usize = 0x598;
const FEROCITY: usize = 0x594;
const PARTICIPATION: usize = 0x100;
const PARTICIPATION_END: usize = 0x108;
pub(super) const AREA: usize = 0x40;
const AREA_NAME: usize = 0x68;
const REGION: usize = 0x18;
const REGION_NAME: usize = 0x30;
const COMBAT: usize = 0x10;
const DEFENDING: usize = 0x28;
const ATTACKING: usize = 0x20;
const FIRST_COUNTRY: usize = 0x10;
const BREACH: usize = 0x60;
const DIE: usize = 0x6c;
pub(super) fn points() -> Vec<Point> {
    vec![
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
        Point::keep(0x1374103, "44 8b 87 28 04 00 00 8b 97 f0 2d 00 00 8b 87 f4 2d 00 00", "autonomy bounds").uses(&[
            Province::LOCAL_AUTONOMY,
            Province::AUTONOMY_FLOOR,
            Province::AUTONOMY_CEILING,
        ]),
        Point::keep(0x137572e, "8b 81 e4 2d 00 00", "unrest before national effects").uses(&[Province::BASE_UNREST]),
        Point::keep(0x13715db, "8b 81 00 04 00 00", "fort garrison").uses(&[FORT_MEN]),
        Point::keep(0x13adcd6, "f7 a9 04 04 00 00", "siege progress").uses(&[SIEGE_GAIN]),
        Point::keep(0x1371e6c, "41 8b 82 90 08 00 00", "province trade power").uses(&[LOCAL_POWER]),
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

pub(super) fn province(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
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
    if let Some(token) = crate::domain::culture_token(m, p)? {
        page.put(Culture, localized(m, token.0)?)?
    }
    if let Some(r) = p.religion(m)? {
        page.put(Religion, localized(m, r.token(m)?)?)?
    }
    if let Some(g) = p.trade_good(m)? {
        page.put(Goods, localized(m, g.token(m)?)?)?
    }
    page.put(Devastation, format!("{:.1}%", crate::thousandths(p.devastation(m)?)))?;
    let a = p.addr();
    let mut value = 0;
    if page.query.view == View::Colony {
        for (field, offset) in [(Natives, POPULATION), (Aggression, HOSTILITY), (Ferocity, FEROCITY)] {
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
    page.put(Autonomy, format!("{:.1}%", crate::thousandths(autonomy)))?;
    value = unrest(m, p)?;
    page.put(Unrest, format!("{:.1}", crate::thousandths(value)))?;
    if let Some(state) = p.state(m)? {
        page.prosperity_percent = (state.prosperity(m)? / 1000).clamp(0, 100) as u8;
        page.put(Prosperity, format!("{:.1}%", crate::thousandths(state.prosperity(m)?)))?;
        if let Some(def) = state.edict(m)?.map(|edict| edict.definition(m)).transpose()?.flatten() {
            let key = game_string::read(m, def.addr() + EdictDefinition::KEY)?;
            let key = std::ffi::CString::new(key).map_err(|e| e.to_string())?;
            page.put(Edict, game_string::localized(m, key.as_ptr() as usize)?)?;
        }
    }
    fort(m, p, page)?;
    SUPPLY_LIMIT.call(m, [a, out(&mut value), page.actor.0 as usize, 0, 0])?;
    page.put(Supply, (value / 1000).to_string())?;
    let mut scratch = [0u64; 2];
    let mut args = [0i32; 4];
    let (_, why) =
        game_string::written(m, |tip| MEN.target().call(m, [a, out(&mut value), tip, scratch.as_mut_ptr() as usize, out(&mut args[0]), out(&mut args[1]), 0]))?;
    page.explain(AvailableManpower, why)?;
    page.put(AvailableManpower, (value / 1000).to_string())?;
    args.fill(0);
    let (_, why) = game_string::written(m, |tip| SAILORS.target().call(m, [a, out(&mut value), tip, 0, out(&mut args[0]), out(&mut args[1])]))?;
    page.explain(Sailors, why)?;
    page.put(Sailors, (value / 1000).to_string())?;
    page.put(TradePower, format!("{:.2}", crate::thousandths(m.i32(a + LOCAL_POWER)?)))?;
    args.fill(0);
    let (_, why) = game_string::written(m, |tip| {
        TRADE.target().call(m, [a, out(&mut value), out(&mut args[0]), out(&mut args[1]), tip, out(&mut args[2]), out(&mut args[3])])
    })?;
    page.explain(TradeValue, why)?;
    page.put(TradeValue, format!("{:.2}", crate::thousandths(value)))?;
    args.fill(0);
    let (_, why) = game_string::written(m, |tip| OUTPUT.target().call(m, [a, out(&mut value), tip, out(&mut args[0]), out(&mut args[1])]))?;
    page.explain(Produced, why)?;
    page.put(Produced, format!("{:.2}", crate::thousandths(value)))
}
pub(super) fn fort(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    let level = if p.is_mothballed(m)? { p.fort_level_mothballed(m)? } else { p.fort_level(m)? };
    page.put(Fort, level.to_string())?;
    page.put(Garrison, (m.i32(p.addr() + FORT_MEN)? / 1000).to_string())?;
    page.put(Progress, (m.i32(p.addr() + SIEGE_GAIN)? / 1000).to_string())
}
pub(super) fn siege(m: &Memory, p: Province, s: usize, page: &mut Page) -> GResult<bool> {
    let side = m.ptr(s + ATTACKING)?;
    if side == 0 {
        return Ok(false);
    }
    let first = m.ptr(side + PARTICIPATION)?;
    if first == 0 || m.ptr(side + PARTICIPATION_END)?.saturating_sub(first) < 32 {
        return Ok(false);
    }
    page.attacker = Some(Tag(m.u64(first + FIRST_COUNTRY)?));
    page.combat = m.u64(s + COMBAT)?;
    if let Some(g) = p.geometry(m)? {
        page.put(Name, game_string::read(m, g.addr() + ProvinceGeometry::NAME)?)?;
    }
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
    page.put(FortDefense, format!("{:+.1}%", f64::from(defense.saturating_sub(ability)) / 10.))?;
    let mut chance = 0;
    let phase = PHASE.target().call(m, [s, 0])?;
    CHANCE.target().call(m, [s, out(&mut chance), phase])?;
    page.put(Chance, format!("{}%", chance / 1000))?;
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
