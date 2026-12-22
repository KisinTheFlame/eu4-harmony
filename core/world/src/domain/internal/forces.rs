use super::naval_doctrines as navy;
use super::*;
use eu4_harmony_core_native::points::GameFunction;
const MONARCH: usize = 0x78;
const LAND_POOL: GameFunction<2> = GameFunction::at(0x3841b0);
const NAVAL_POOL: GameFunction<2> = GameFunction::at(0x384450);
const MAINTENANCE: GameFunction<3> = GameFunction::at(0x3846f0);
const SLACKEN: GameFunction<3> = GameFunction::at(0x407ef0);
const SLACKENING: usize = 0x10a8;
const SLACKEN_TOKEN: u32 = 0x378e;
const DISCIPLINE: GameFunction<3> = GameFunction::at(0x341820);
const TACTICS: GameFunction<3> = GameFunction::at(0x3c74a0);
const CAPACITY: GameFunction<4> = GameFunction::at(0x347b60);
const WIDTH: usize = 0x233e418;
const TECHNOLOGY_WIDTH: usize = 0x60;
const LAND: usize = 0x9874;
const NAVAL: usize = 0x987c;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(LAND_POOL, "40 55 53 56 57 41 56 41 57 48 8b ec 48 83 ec 78", "Land leaders without upkeep"),
        Point::keep(NAVAL_POOL, "40 55 53 56 57 41 56 41 57 48 8b ec 48 83 ec 78", "Naval leaders without upkeep"),
        Point::keep(MAINTENANCE, "48 89 5c 24 08 48 89 54 24 10 55 56 57 41 54", "Format leader upkeep and recruitment cost"),
        Point::keep(0x384783, "44 39 7a 78 75 24 44 39 7a 7c 75 1e 8b 4a 40", "Exclude monarchs from both leader pools").uses(&[MONARCH]),
        Point::keep(SLACKEN, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55", "Check recruitment standards"),
        Point::keep(0xfb1b44, "41 80 be a8 10 00 00 00", "Slacken recruitment standards frame").uses(&[SLACKENING]),
        Point::keep(
            0xfbbd98,
            "c7 40 44 8e 37 00 00 48 c7 40 48 ff ff 00 00 48 89 48 50 48 8d 05 06 cb c7 00 48 89 03",
            "Slacken recruitment standards command",
        )
        .uses(&[SLACKEN_TOKEN as usize]),
        Point::keep(0xfbbb0c, "48 8d 05 5d 1a cd 00 48 89 03 48 89 4b 50 88 53 58", "Military page order for all forts"),
        Point::keep(DISCIPLINE, "48 89 5c 24 20 55 56 57 41 54 41 55 41 56 41 57", "Army discipline"),
        Point::keep(TACTICS, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57", "Military tactics"),
        Point::keep(CAPACITY, "48 89 5c 24 18 48 89 4c 24 08 55 56 57", "Land force limit"),
        Point::keep(0xfb0bbf, "8b 15 53 d8 38 01 49 8b 8e 40 24 00 00 03 51 60 b9 d0 07 00 00 3b d1 0f 4f ca", "Combat width from technology and base")
            .uses(&[WIDTH, crate::Country::TECHNOLOGY, TECHNOLOGY_WIDTH]),
        Point::keep(0xfb101b, "41 8b 9e 74 98 00 00", "Land morale").uses(&[LAND]),
        Point::keep(0xfb144c, "41 8b 9e 7c 98 00 00", "Naval morale").uses(&[NAVAL]),
    ]
}

pub(super) fn fort_order(tag: Tag, mothball: bool) -> String {
    use crate::commands::{write, Block};
    let fields = Block::new().tag("tag", tag.letters());
    write("mothball_all", if mothball { fields.word("mothball", "yes") } else { fields })
}
fn doctrines(m: &Memory, ctx: &Ctx, limit: i32) -> GResult<Box<[Entry]>> {
    if limit < m.i32(m.at(navy::LEAST_FORCE_LIMIT))? {
        return Ok(Box::default());
    }
    let country = ctx.country.addr();
    let current = m.ptr(country + navy::DOCTRINE)?;
    let treasury = ctx.country.treasury(m)?;
    navy::doctrines(m)?
        .into_iter()
        .enumerate()
        .map(|(i, at)| {
            let key = game_string::key(m, at + navy::KEY)?;
            let cost = navy::written(m, navy::COST, country, at)?;
            let (may, why) = game_string::written(m, |out| navy::CAN_SELECT.call(m, [at, ctx.player.0 as usize, out]))?;
            let enabled = may as u8 != 0 && treasury >= cost && current != at;
            let detail = if why.is_empty() { number(format!("{:.2}", crate::thousandths(cost)))? } else { text(why)? };
            let choice = Choice::new(localized(m, &key)?, detail, enabled.then(|| navy::command(ctx.player, &key)))?;
            Ok(Entry { id: i as u64, choice, frame: 1 + i32::from(current == at), values: Box::default() })
        })
        .collect()
}

pub(super) fn capture(m: &Memory, ctx: &Ctx) -> GResult<Military> {
    let c = ctx.country;
    let tag = ctx.player.letters();
    let mut counts = [0usize; 2];
    let leaders = leaders::handles(m, ctx)?
        .into_iter()
        .map(|l| {
            let kind = l.kind(m)?;
            if m.u64(l.addr() + MONARCH)? == 0 {
                counts[usize::from(!matches!(kind, 0 | 2))] += 1;
            }
            let id = (u64::from(l.number(m)?) << 32) | u64::from(l.id(m)?);
            let choice = Choice::new(text(l.name().read(m)?)?, localized(m, "DISMISS_LEADER")?, Some(leaders::dismiss_text(tag, id)))?;
            Ok(Entry {
                id,
                choice,
                frame: kind + 1,
                values: Box::new([number(l.fire(m)?)?, number(l.shock(m)?)?, number(l.maneuver(m)?)?, number(l.siege(m)?)?]),
            })
        })
        .collect::<GResult<Box<[_]>>>()?;
    let maintenance = |kind| game_string::written(m, |out| MAINTENANCE.call(m, [c.addr(), out, kind])).map(|(_, bytes)| bytes);
    let upkeep = |kind: usize, limit: GameFunction<2>| -> GResult<Choice> {
        let max = limit.call(m, [c.addr(), 0])? as i32;
        Choice::new(number(format!("{}/{max}", counts[kind]))?, text(maintenance(kind)?)?, None)
    };
    let recruit = |i: usize, key: &str| -> GResult<Choice> {
        let cost = leaders::POWER_COST.call(m, [ctx.player.0 as usize, leaders::LEADER_SPENDING + i, 0, 0])? as i32;
        let may = leaders::CAN_RECRUIT.call(m, [c.addr(), i])? as u8 != 0;
        let mut detail = cost.to_string().into_bytes();
        detail.push(b'\n');
        detail.extend(maintenance(i)?);
        Choice::new(localized(m, key)?, text(detail)?, may.then(|| leaders::create_text(tag, leaders::KINDS[i])))
    };
    let mut units: [GameText; 7] = Default::default();
    for (i, name) in units.iter_mut().enumerate() {
        if let Some(u) = c.unit_types().get(m, i)? {
            *name = localized(m, &game_string::key(m, u.name().addr())?)?;
        }
    }
    let technology = m.ptr(c.addr() + crate::Country::TECHNOLOGY)?;
    if technology == 0 {
        return Err("missing military technology".to_owned().into());
    }
    let width = m.i32(m.at(WIDTH))?.saturating_add(m.i32(technology + TECHNOLOGY_WIDTH)?);
    let mut army = 0i32;
    CAPACITY.call(m, [c.addr(), std::ptr::from_mut(&mut army) as usize, crate::modifiers::values(m, c.addr())?, 0])?;
    let ships = navy::whole(navy::written(m, navy::FORCE_LIMIT, c.addr(), 0)?);
    let fixed = |v| number(format!("{:.2}", crate::thousandths(v)));
    let slackening = m.u8(c.addr() + SLACKENING)? != 0;
    let (can, why) = game_string::written(m, |out| SLACKEN.call(m, [c.addr(), usize::from(!slackening), out]))?;
    let token = crate::commands::type_name(m, SLACKEN_TOKEN).ok_or_else(|| "unknown recruitment standards command".to_owned())?;
    let slacken = Choice::new(localized(m, "CONFIRM_SLACKEN")?, text(why)?, (can as u8 != 0).then(|| piety::text(&token, ctx.player)))?;
    let forts =
        |key: &str, mothball: bool| Choice::new(localized(m, key)?, GameText::empty(), (c.owned_count(m)? > 0).then(|| fort_order(ctx.player, mothball)));
    let professionalism = c.army_professionalism(m)?;
    Ok(Military {
        royal: recruitment::royal(m, ctx)?,
        available: recruitment::choices(m, ctx, technology)?,
        slacken,
        slackening,
        forts: [forts("MOTHBALL_ALL", true)?, forts("ACTIVATE_ALL", false)?],
        professionalism_frame: (professionalism.saturating_mul(100) / crate::Country::ARMY_PROFESSIONALISM_ONE).clamp(0, 100) as i32,
        units,
        land_morale: fixed(m.i32(c.addr() + LAND)?)?,
        naval_morale: fixed(m.i32(c.addr() + NAVAL)?)?,
        army_tradition: fixed(c.army_tradition(m)?)?,
        navy_tradition: fixed(c.navy_tradition(m)?)?,
        army_limit: number(army / 1000)?,
        navy_limit: number(ships)?,
        width: number(width.max(2000) / 1000)?,
        discipline: percent(navy::written(m, DISCIPLINE, c.addr(), 0)?)?,
        tactics: fixed(navy::written(m, TACTICS, c.addr(), 0)?)?,
        defense: percent(modifier(m, ctx, "defensiveness")?)?,
        siege: percent(modifier(m, ctx, "siege_ability")?)?,
        professionalism: number(format!("{:.1}%", professionalism as f64 * 100.0 / crate::Country::ARMY_PROFESSIONALISM_ONE as f64))?,
        upkeep: [upkeep(0, LAND_POOL)?, upkeep(1, NAVAL_POOL)?],
        recruit: [recruit(0, "RECRUIT_GENERAL")?, recruit(1, "RECRUIT_ADMIRAL")?, recruit(2, "RECRUIT_CONQUISTADOR")?, recruit(3, "RECRUIT_EXPLORER")?],
        leaders,
        doctrines: doctrines(m, ctx, ships)?,
    })
}
