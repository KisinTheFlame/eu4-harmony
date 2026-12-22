use super::*;
use crate::{
    commands::{write, Block},
    domain::CheckedCall,
    power,
};
use eu4_harmony_core_native::points::GameFunction;
use eu4_harmony_remote::choices::PowerKind;
/// (country, rebel faction, reasons, 0) checks eligibility.
pub const MAY_TREAT_HARSHLY: GameFunction<4> = GameFunction::at(0x38cbb0);
pub const HARSH_TREATMENT: i32 = 21;
/// Omit default spending parameters as the game writer does.
pub fn written(tag: Tag, kind: i32, power: PowerKind, data: i32, second: i32, extra: Option<(&str, Block)>) -> String {
    let mut spent = Block::new();
    if data != 0 {
        spent = spent.word("data", data);
    }
    if second != -1 {
        spent = spent.word("second", second);
    }
    spent = spent.word("category", kind).word("skill", power as i32);
    if let Some((key, block)) = extra {
        spent = spent.block(key, block);
    }
    write("spend_power_command", Block::new().tag("country", tag.letters()).block("power", spent))
}
pub fn harsh_written(tag: Tag, faction: u64) -> String {
    let id = Block::new().word("id", (faction >> 32) as i32).word("type", faction as u32 as i32);
    written(tag, HARSH_TREATMENT, PowerKind::Mil, 0, -1, Some(("rebel_faction", id)))
}

const MAY_PROVOKE: GameFunction<2> = GameFunction::at(0xaa8390);
const PROVOKE_DLC: usize = 0x233ff44;
static HAS_PROVOKE: CheckedCall<1> = CheckedCall::direct(0xf9bc5d, "e8 0e 40 13 ff", "DLC gate for provoking a revolt");
const WAR: usize = 0xd10;
const GROWTH: i32 = 0x7a;
const TECHNOLOGY_GROWTH: usize = 0x30;
const OVER: usize = 0xe48;
static CAPACITY: CheckedCall<4> = CheckedCall::direct(0xf87f8a, "e8 81 ae 46 ff", "Maximum governing capacity in the stability view");
const RANGE: GameFunction<3> = GameFunction::at(0x350150);
const EFFICIENCY: GameFunction<3> = GameFunction::at(0x3fa4b0);
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(MAY_TREAT_HARSHLY, "48 89 5c 24 08 48 89 74 24 10 44 88 4c 24 20 55 57 41 56 48 8d 6c 24 a0", "may treat rebels harshly"),
        CAPACITY.point(),
        Point::keep(MAY_PROVOKE, "48 89 5c 24 08 55 56 57 41 56 41 57 48 8d 6c 24", "Check whether a rebel faction can revolt"),
        HAS_PROVOKE.point(),
        Point::keep(0xf9bc56, "48 8d 0d e7 42 3a 01", "Revolt DLC key").uses(&[PROVOKE_DLC]),
        Point::keep(0xf9a4a7, "c7 40 44 72 39 00 00 48 c7 40 48 ff ff 00 00 48 89 48 50 48 89 50 58", "Provoke revolt command and operands"),
        Point::keep(0xc55d9, "ba a9 2a 00 00 48 8d 43 50", "Revolt command payload key"),
        Point::keep(0xc70b1, "ba e6 00 00 00 48 8b cf 48 8b 43 08", "Revolt country key"),
        Point::keep(0xc70dd, "ba e6 00 00 00 48 8b cf", "Revolt faction key"),
        Point::keep(0xf883d6, "83 38 7a 74 43", "Colonial growth modifier").uses(&[GROWTH as usize]),
        Point::keep(0xf88429, "49 8b 8c 24 40 24 00 00 8b 49 30", "Colonial growth from technology").uses(&[crate::Country::TECHNOLOGY, TECHNOLOGY_GROWTH]),
        Point::keep(RANGE, "48 89 5c 24 18 55 56 57 41 56 41 57", "Colonial range"),
        Point::keep(EFFICIENCY, "40 53 48 83 ec 20 48 8b 81 40 24 00 00", "Administrative efficiency"),
        Point::keep(0xf88c0f, "41 6b 84 24 48 0e 00 00 64", "Country overextension").uses(&[OVER]),
        Point::keep(0xf88d9f, "41 8b 84 24 10 0d 00 00", "War exhaustion").uses(&[WAR]),
    ]
}
fn spending(m: &Memory, ctx: &Ctx, kind: i32, skill: PowerKind, key: &str) -> GResult<Choice> {
    let mut spending = power::Spending::new(m, kind, skill, 0)?;
    let cost = spending.cost(m, ctx.player)?;
    Choice::new(localized(m, key)?, number(cost)?, spending.allowed(m, ctx.player)?.then(|| power::written(ctx.player.letters(), kind, skill, 0)))
}
// The payload reader consumes the two identically named fields in order.
fn provoke_written(command: &str, payload: &str, field: &str, country: Tag, id: u64) -> String {
    write(command, Block::new().block(payload, Block::new().tag(field, country.letters()).id(field, id)))
}
fn rebels(m: &Memory, ctx: &Ctx) -> GResult<Box<[Faction]>> {
    let provoke = HAS_PROVOKE.target().call(m, [m.at(PROVOKE_DLC)])? as u8 != 0;
    let token = |n| crate::commands::type_name(m, n).ok_or_else(|| format!("unknown revolt token {n:#x}"));
    ctx.country
        .rebel_factions()
        .read(m, 4096)?
        .into_iter()
        .map(|f| {
            let id = f.id(m)?;
            let (may, why) = game_string::written(m, |out| MAY_TREAT_HARSHLY.call(m, [ctx.country.addr(), f.addr(), out, 0]))?;
            let cost = power::Spending::new(m, HARSH_TREATMENT, PowerKind::Mil, 0)?.about_id(id).cost(m, ctx.player)?;
            let detail = if why.is_empty() { number(cost)? } else { text(why)? };
            let choice = Choice::new(localized(m, "harsh_treatment")?, detail, (may as u8 != 0).then(|| harsh_written(ctx.player, id)))?;
            let mut actions = vec![Entry { id, choice, frame: 1, values: Box::default() }];
            if provoke {
                let (may, why) = game_string::written(m, |out| MAY_PROVOKE.call(m, [f.addr(), out]))?;
                let order = if may as u8 != 0 { Some(provoke_written(&token(0x3972)?, &token(0x2aa9)?, &token(0xe6)?, ctx.player, id)) } else { None };
                let choice = Choice::new(localized(m, "PROVOKE_REVOLT")?, text(why)?, order)?;
                actions.push(Entry { id: !id, choice, frame: 1, values: Box::default() });
            }
            Ok(Faction { id, name: text(f.name().read(m)?)?, progress: number(format!("{}%", f.progress(m)? / 1000))?, actions: actions.into_boxed_slice() })
        })
        .collect()
}
fn uncored(m: &Memory, ctx: &Ctx) -> GResult<Box<[Entry]>> {
    let mut result = vec![];
    let mut budget = power::points_of(m, ctx.country.addr(), PowerKind::Adm)?;
    for p in crate::provinces_owned_by(m, ctx.world, ctx.player)? {
        if p.cores().read(m, 32768)?.contains(&ctx.player) {
            continue;
        }
        let id = p.id(m)?;
        let mut spend = power::Spending::about_province(m, 17, p.addr(), 0)?;
        let amount = spend.cost(m, ctx.player)?;
        let cost = number(amount)?;
        let allowed = spend.allowed(m, ctx.player)?;
        let included = allowed && amount >= 0 && amount <= budget;
        if included {
            budget -= amount
        }
        let order = allowed.then(|| power::written(ctx.player.letters(), 17, PowerKind::Adm, id));
        let choice = Choice::new(province_name(m, p)?, cost, order)?;
        result.push(Entry { id: id as u64, choice, frame: i32::from(included), values: Box::new([number(p.base_tax(m)? / 1000)?]) });
    }
    Ok(result.into_boxed_slice())
}
pub(super) fn capture(m: &Memory, ctx: &Ctx) -> GResult<Stability> {
    let c = ctx.country;
    let base = c.addr();
    let modifiers = crate::modifiers::values(m, base)?;
    let mut capacity = 0i32;
    CAPACITY.target().call(m, [base, std::ptr::from_mut(&mut capacity) as usize, modifiers, 0])?;
    let (may, why) = game_string::written(m, |out| stability::MAY_SET_NATIVE_POLICY.call(m, [base, out]))?;
    let current = m.i32(base + stability::NATIVE_POLICY)?;
    let native = |i: usize| {
        Choice::new(
            localized(m, stability::NATIVE_POLICIES[i])?,
            text(why.clone())?,
            (may as u8 != 0 && current != i as i32).then(|| stability::native_policy_written(ctx.player, i)),
        )
    };
    let colonists = crate::envoys::published_count(m, c, crate::envoys::Kind::Colonist)?;
    let tech = m.ptr(base + crate::Country::TECHNOLOGY)?;
    if tech == 0 {
        return Err("missing colonial technology".to_owned().into());
    }
    let growth = m.i32(tech + TECHNOLOGY_GROWTH)?.saturating_add(crate::modifiers::value(m, modifiers, GROWTH)?);
    Ok(Stability {
        colonists: number(format!("{}/{}", colonists.free, colonists.total))?,
        growth: number(growth / 1000)?,
        stability: number(c.stability(m)? / 1000)?,
        exhaustion: number(format!("{:.2}", crate::thousandths(m.i32(base + WAR)?)))?,
        capacity_frame: if capacity > 0 { (i64::from(c.used_governing_capacity(m)?) * 100 / i64::from(capacity)).clamp(0, 100) as i32 } else { 0 },
        stability_frame: c.stability(m)?.clamp(-3000, 3000) / 30,
        capacity: number(format!("{}/{}", c.used_governing_capacity(m)? / 1000, capacity / 1000))?,
        efficiency: percent(naval_doctrines::written(m, EFFICIENCY, base, modifiers)?)?,
        range: number(naval_doctrines::written(m, RANGE, base, 0)? / 1000)?,
        overextension: percent(m.i32(base + OVER)?)?,
        unrest: number(format!("{:.2}", crate::thousandths(modifier(m, ctx, "global_unrest")?)))?,
        boost: spending(m, ctx, power::BOOST_STABILITY, PowerKind::Adm, "STABILITY_BOOST")?,
        reduce: spending(m, ctx, stability::REDUCE_WAR_EXHAUSTION, PowerKind::Dip, "REDUCE_WAR_EXHAUSTION")?,
        native: [native(1)?, native(2)?, native(3)?],
        rebels: rebels(m, ctx)?,
        disasters: disasters::capture(m, ctx)?,
        provinces: uncored(m, ctx)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revolt_payload_preserves_order_and_both_halves_of_the_faction_id() {
        let tag = Tag(u64::from_le_bytes(*b"FRA\0\0\0\0\0"));
        assert_eq!(provoke_written("order", "payload", "which", tag, (51_u64 << 32) | 9), r#"order={ payload={ which="FRA" which={ id=51 type=9 } } }"#);
    }
}
