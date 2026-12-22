use super::*;
use eu4_harmony_core_native::points::GameFunction;
const NAME: usize = 0xb0;
const ICON: usize = 0x570;
const TOLERANCE: GameFunction<4> = GameFunction::at(0x3004f0);
const STRENGTH: i32 = 0x28;
const UNITY: GameFunction<4> = GameFunction::at(0x3b4780);
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(TOLERANCE, "48 89 5c 24 08 48 89 74 24 10 55 57 41 54 41 56", "Tolerance of the state faith, heretics and heathens"),
        Point::keep(0xfe8450, "83 3c c1 28 74 39", "Missionary strength modifier").uses(&[STRENGTH as usize]),
        Point::keep(0xfe858e, "8b 91 70 05 00 00", "State religion icon frame").uses(&[ICON]),
        Point::keep(0xfe85b8, "48 81 c2 b0 00 00 00", "State religion display name").uses(&[NAME]),
        Point::keep(UNITY, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "Country religious unity"),
    ]
}

fn provinces(m: &Memory, ctx: &Ctx, subjects: bool) -> GResult<Box<[Conversion]>> {
    use missionaries::*;
    let mut rows = vec![];
    let country = ctx.country.addr();
    let mut owners = vec![ctx.player];
    if subjects {
        owners.extend(ctx.country.subjects().read(m, 4096)?)
    }
    for owner in owners {
        let state = crate::country(m, ctx, owner)?.state_religion(m)?;
        for p in crate::provinces_owned_by(m, ctx.world, owner)? {
            let Some(religion) = p.religion(m)? else { continue };
            let construction = CONSTRUCTION.call(m, [p.addr()])?;
            let recall = construction != 0 && m.u64(construction + SENDER)? == ctx.player.0;
            if !recall && (Some(religion) == state || religion.index(m)? <= 0) {
                continue;
            }
            let id = p.id(m)? as u32;
            let progress = if construction != 0 { Some(p.missionary_progress(m)?.clamp(0, 100_000)) } else { None };
            let detail = if let Some(raw) = progress {
                number(format!("{:.1}%", crate::thousandths(raw)))?
            } else {
                let (_, why) = game_string::written(m, |out| WHY_NOT.call(m, [country, out, p.addr()]))?;
                text(why)?
            };
            let may = recall || (construction == 0 && detail.is_empty() && MAY_SEND.call(m, [country, p.addr()])? as u8 != 0);
            let detail = if may && !recall {
                let mut yearly = 0i32;
                UPKEEP.call(m, [country, std::ptr::from_mut(&mut yearly) as usize, p.addr()])?;
                let factor = ctx.country.read_at::<i32>(m, UPKEEP_FACTOR)?;
                number(format!("{:.2}", (i64::from(yearly) * i64::from(factor) / 1000) as f64 / 12000.0))?
            } else {
                detail
            };
            let choice = Choice::new(province_name(m, p)?, detail, may.then(|| written(owner, ctx.player, id, recall)))?;
            rows.push(Conversion {
                progress,
                row: Entry {
                    id: u64::from(id),
                    choice,
                    frame: m.i32(religion.addr() + ICON)?,
                    values: Box::new([
                        text(game_string::read(m, religion.addr() + NAME)?)?,
                        if recall { localized(m, "RECALL")? } else { localized(m, "SEND")? },
                    ]),
                },
            });
        }
    }
    Ok(rows.into_boxed_slice())
}
pub(super) fn capture(m: &Memory, ctx: &Ctx, subjects: bool) -> GResult<Religion> {
    let c = ctx.country.addr();
    let r = ctx.country.state_religion(m)?.ok_or_else(|| "missing state religion".to_owned())?;
    let mut unity = 0i32;
    UNITY.call(m, [c, std::ptr::from_mut(&mut unity) as usize, 0, 0])?;
    let (can, why) = game_string::written(m, |out| faith::MAY_CLAIM.call(m, [c, 0, out]))?;
    let piety = if piety::uses_piety(m, ctx.country)? {
        let action = |check: GameFunction<2>, title: &str, kind: &str| -> GResult<Choice> {
            let (may, why) = game_string::written(m, |out| check.call(m, [c, out]))?;
            Choice::new(localized(m, title)?, text(why)?, (may as u8 != 0).then(|| piety::text(kind, ctx.player)))
        };
        Some([action(piety::MAY_ENFORCE, "positive_piety", "use_high_piety")?, action(piety::MAY_CALL, "negative_piety", "use_low_piety")?])
    } else {
        None
    };
    let modifiers = crate::modifiers::values(m, c)?;
    let tolerance = |kind: usize| -> GResult<GameText> {
        let mut value = 0i32;
        TOLERANCE.call(m, [std::ptr::from_mut(&mut value) as usize, modifiers, 0, kind])?;
        number(format!("{:+.1}", crate::thousandths(value)))
    };
    Ok(Religion {
        options: rites::capture(m, ctx, r)?,
        faith: text(game_string::read(m, r.addr() + NAME)?)?,
        icon: m.i32(r.addr() + ICON)?,
        unity: percent(unity)?,
        strength: percent(crate::modifiers::value(m, modifiers, STRENGTH)?)?,
        tolerance: [tolerance(0)?, tolerance(1)?, tolerance(2)?],
        defender: faith::defender_of(m, ctx)?,
        claim: Choice::new(localized(m, "DEFENDER_OF_FAITH")?, text(why)?, (can as u8 != 0).then(|| faith::command(ctx.player)))?,
        influence: if r.papacy(m)? != 0 { Some(number(format!("{:.1}", crate::thousandths(ctx.country.papal_influence(m)?)))?) } else { None },
        piety,
        provinces: provinces(m, ctx, subjects)?,
    })
}
