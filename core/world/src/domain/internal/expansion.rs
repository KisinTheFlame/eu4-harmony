use super::*;
use crate::{
    commands::{write, Block},
    domain::CheckedCall,
    power,
};
use eu4_harmony_core_native::{objects::Technology, points::GameFunction};
mod statistics;
pub use statistics::Statistics;
mod cores;
pub use cores::Core;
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
pub(in crate::domain) const PROVOKE_DLC: usize = 0x233ff44;
static HAS_PROVOKE: CheckedCall<1> = CheckedCall::direct(0xf9bc5d, "e8 0e 40 13 ff", "DLC gate for provoking a revolt");
const GROWTH: i32 = 0x7a;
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
        Point::keep(0xf88429, "49 8b 8c 24 40 24 00 00 8b 49 30", "Colonial growth from technology")
            .uses(&[crate::Country::TECHNOLOGY, Technology::COLONIAL_GROWTH]),
        Point::keep(RANGE, "48 89 5c 24 18 55 56 57 41 56 41 57", "Colonial range"),
        Point::keep(EFFICIENCY, "40 53 48 83 ec 20 48 8b 81 40 24 00 00", "Administrative efficiency"),
        Point::keep(0xf88c0f, "41 6b 84 24 48 0e 00 00 64", "Country overextension").uses(&[crate::Country::OVEREXTENSION]),
        Point::keep(0xf88d9f, "41 8b 84 24 10 0d 00 00", "War exhaustion").uses(&[crate::Country::WAR_EXHAUSTION]),
    ]
    .into_iter()
    .chain(statistics::points())
    .chain(cores::points())
    .collect()
}
// The payload reader consumes the two identically named fields in order.
fn provoke_written(command: &str, payload: &str, field: &str, country: Tag, id: u64) -> String {
    write(command, Block::new().block(payload, Block::new().tag(field, country.letters()).id(field, id)))
}
fn rebels(m: &Memory, ctx: &Ctx, subjects: bool) -> GResult<Box<[Faction]>> {
    let provoke = HAS_PROVOKE.target().call(m, [m.at(PROVOKE_DLC)])? as u8 != 0;
    let token = |n| crate::commands::type_name(m, n).ok_or_else(|| format!("unknown revolt token {n:#x}"));
    let mut rows = Vec::new();
    let direct = ctx.country.subjects().read(m, 4096)?;
    let mut seen = std::collections::BTreeSet::new();
    let mut owners = vec![ctx.player];
    if subjects {
        // When owners differ, the native insertion sort moves a faction
        // ahead of any earlier subject's factions, but behind the overlord.
        for &owner in direct.iter().rev() {
            let country = crate::country(m, ctx, owner)?;
            if subject_kind(m, country)?.map(|kind| kind.show_revolts(m)).transpose()?.unwrap_or(false) {
                owners.push(owner);
            }
        }
    }
    for owner in owners {
        let mut factions = Vec::new();
        for f in crate::country(m, ctx, owner)?.rebel_factions().read(m, 4096)? {
            if f.disbanded(m)? && !f.persistent(m)? {
                continue;
            }
            if f.r#type(m)?.is_some() && rebels::visible(m, ctx, f, &direct)? && seen.insert(f.id(m)?) {
                factions.push((f.id(m)? >> 32, f));
            }
        }
        // The native comparison puts the overlord first, then compares
        // unsigned faction numbers within each owner.
        factions.sort_by_key(|&(number, _)| number);
        for (_, f) in factions {
            if rows.len() == 4096 {
                return Err("too many rebel factions".to_owned().into());
            }
            if owner != ctx.player {
                rows.push(rebels::row(m, ctx, f, Box::default())?);
                continue;
            }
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
            rows.push(rebels::row(m, ctx, f, actions.into_boxed_slice())?);
        }
    }
    Ok(rows.into_boxed_slice())
}
pub(super) fn capture(m: &Memory, ctx: &Ctx, subjects: bool) -> GResult<Stability> {
    use crate::economy::Value::{Fixed, Integer, Text};
    let c = ctx.country;
    let base = c.addr();
    let modifiers = crate::modifiers::values(m, base)?;
    let mut capacity = 0i32;
    let (_, capacity_lines) = game_string::written(m, |out| CAPACITY.target().call(m, [base, std::ptr::from_mut(&mut capacity) as usize, modifiers, out]))?;
    let current_policy = m.i32(base + stability::NATIVE_POLICY)?;
    let provinces = cores::capture(m, ctx)?;
    let tech = c.technology(m)?.ok_or_else(|| "missing colonial technology".to_owned())?;
    let growth = tech.colonial_growth(m)?.saturating_add(crate::modifiers::value(m, modifiers, GROWTH)?);
    Ok(Stability {
        stats: Box::new(statistics::capture(m, ctx, tech, capacity, &capacity_lines, &provinces)?),
        growth: balance(m, growth, 0)?,
        stability: number(c.stability(m)? / 1000)?,
        exhaustion: crate::economy::localized(
            m,
            c"WAREX_PROGRESS",
            [
                (c"CURRENT", Text(statistics::decimal(m, c.war_exhaustion(m)?, 2)?.as_bytes())),
                (c"MAX", Integer(m.i32(m.at(crate::domain::development::MAX_WAR_EXHAUSTION))?)),
            ],
        )?,
        capacity_frame: if capacity > 0 { (i64::from(c.used_governing_capacity(m)?) * 100 / i64::from(capacity)).clamp(0, 100) as i32 } else { 0 },
        step: c.stability(m)?.clamp(-3000, 3000) / 1000,
        capacity: crate::economy::localized(m, c"GOVCAP_PROGRESS_VALUE", [(c"USED", Fixed(c.used_governing_capacity(m)?)), (c"CAP", Fixed(capacity))])?,
        efficiency: number(format!("{}%", i64::from(naval_doctrines::written(m, EFFICIENCY, base, modifiers)?) * 100 / 1000))?,
        range: number(naval_doctrines::written(m, RANGE, base, 0)? / 1000)?,
        overextension: percent(c.overextension(m)?)?,
        unrest: number(format!("{:.2}", crate::thousandths(modifier(m, ctx, "global_unrest")?)))?,
        boost: stability::boost(m, ctx)?,
        reduce: stability::reduce(m, ctx)?,
        native: stability::policies(m, ctx, current_policy)?,
        manage: localized(m, if provinces.is_empty() { "NO_OVEREXT_PROVS" } else { "MANAGE_OVEREXTENSION" })?.into(),
        show_subjects: localized(m, "SHOW_SUBJECT_REVOLTS_DESC")?.into(),
        rebels: rebels(m, ctx, subjects)?,
        disasters: disasters::capture(m, ctx)?,
        provinces,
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
