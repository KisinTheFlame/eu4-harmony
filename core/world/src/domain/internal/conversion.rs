use super::*;
use eu4_harmony_core_native::objects::Religion as NativeReligion;
use eu4_harmony_core_native::points::GameFunction;
const TOLERANCE: GameFunction<4> = GameFunction::at(0x3004f0);
pub(super) const STRENGTH: i32 = 0x28;
pub(super) const UNITY: GameFunction<4> = GameFunction::at(0x3b4780);
static ACCEPTED: crate::domain::CheckedCall<3> = crate::domain::CheckedCall::direct(0xfecef4, "e8 07 14 38 ff", "Faith accepted for missionary purposes");
pub(super) fn points() -> Vec<Point> {
    vec![
        ACCEPTED.point(),
        Point::keep(0xfece9e, "48 8b b1 38 13 00 00 48 63 81 44 13 00 00", "Conversion province order")
            .uses(&[crate::Country::OWNED, crate::Country::OWNED_COUNT]),
        Point::keep(0x354618, "80 b8 5b 01 00 00 00", "Convert subject provinces").uses(&[eu4_harmony_core_native::objects::SubjectType::ALLOW_CONVERSION]),
        Point::keep(TOLERANCE, "48 89 5c 24 08 48 89 74 24 10 55 57 41 54 41 56", "Tolerance of the state faith, heretics and heathens"),
        Point::keep(0xfe8450, "83 3c c1 28 74 39", "Missionary strength modifier").uses(&[STRENGTH as usize]),
        Point::keep(0xfe858e, "8b 91 70 05 00 00", "State religion icon frame").uses(&[NativeReligion::ICON]),
        Point::keep(0xfe85b8, "48 81 c2 b0 00 00 00", "State religion display name").uses(&[NativeReligion::NAME]),
        Point::keep(UNITY, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "Country religious unity"),
    ]
}

fn provinces(m: &Memory, ctx: &Ctx, subjects: bool) -> GResult<Box<[Conversion]>> {
    use missionaries::*;
    let map = crate::province_array(m, ctx.world)?;
    let mut rows = vec![];
    let mut owners = vec![ctx.player];
    if subjects {
        for tag in ctx.country.subjects().read(m, 4096)? {
            if subject_kind(m, crate::country(m, ctx, tag)?)?.map(|kind| kind.allow_conversion(m)).transpose()?.unwrap_or(false) {
                owners.push(tag)
            }
        }
    }
    for owner in owners {
        let country = crate::country(m, ctx, owner)?;
        let data = country.owned(m)?;
        for index in 0..eu4_harmony_core_native::containers::bounded(country.owned_count(m)?, map.count)? {
            let id = m.i32(data + 4 * index)?;
            let p = map.get(id as usize).ok_or_else(|| "invalid owned province".to_owned())?;
            let Some(religion) = p.religion(m)? else { continue };
            let construction = CONSTRUCTION.call(m, [p.addr()])?;
            let sender = if construction == 0 { None } else { Some(Tag(m.u64(construction + SENDER)?)) };
            if ACCEPTED.target().call(m, [country.addr(), religion.addr(), 0])? as u8 != 0 {
                continue;
            }
            rows.push(province(m, ctx, country, p, religion, sender)?);
        }
    }
    // The religion page inserts each matching province at the front of its vector.
    rows.reverse();
    Ok(rows.into_boxed_slice())
}
pub(super) fn capture(m: &Memory, ctx: &Ctx, subjects: bool) -> GResult<Religion> {
    let c = ctx.country.addr();
    let r = ctx.country.state_religion(m)?.ok_or_else(|| "missing state religion".to_owned())?;
    let faith = text(r.name().read(m)?)?;
    let defender = faith::capture(m, ctx, r, &faith)?;
    let piety = if piety::uses_piety(m, ctx.country)? {
        let action = |check: GameFunction<2>, title: &str, kind: &str| -> GResult<Choice> {
            let (may, why) = game_string::written(m, |out| check.call(m, [c, out]))?;
            let enabled = may as u8 != 0;
            let detail = text(why)?;
            let mut choice = Choice::new(localized(m, title)?, detail.clone(), enabled.then(|| piety::text(kind, ctx.player)))?;
            if enabled {
                choice = choice.confirmed_country_message(localized(m, "CONFIRM_ACTION_T")?, detail);
            }
            Ok(choice)
        };
        Some([action(piety::MAY_ENFORCE, "positive_piety", "use_high_piety")?, action(piety::MAY_CALL, "negative_piety", "use_low_piety")?])
    } else {
        None
    };
    let modifiers = crate::modifiers::values(m, c)?;
    let tolerance = |kind: usize| -> GResult<i32> {
        let mut value = 0i32;
        TOLERANCE.call(m, [std::ptr::from_mut(&mut value) as usize, modifiers, 0, kind])?;
        Ok(value)
    };
    let values = [tolerance(0)?, tolerance(1)?, tolerance(2)?];
    let header = faith_stats::capture(m, ctx, r, modifiers, values)?;
    let subjects = subjects && header.subject_conversion;
    Ok(Religion {
        controller_capital: faith::capital(m, ctx, header.controller)?,
        shinto: shinto::capture(m, ctx, r)?,
        gauge: scales::capture(m, ctx.country, r)?,
        church: aspects::capture(m, ctx, r)?,
        options: rites::capture(m, ctx, r)?,
        faith,
        icon: r.icon(m)?,
        unity: number(format!("{}%", header.unity / 10))?,
        strength: faith_stats::strength_label(m, modifiers, STRENGTH)?,
        tolerance: [faith_stats::own_label(values[0])?, faith_stats::label(values[1])?, faith_stats::label(values[2])?],
        header,
        defender,
        influence: if r.papacy(m)? != 0 { Some(faith_stats::influence(m, ctx)?) } else { None },
        piety,
        automatic: missionaries::automatic(m, ctx)?,
        provinces: provinces(m, ctx, subjects)?,
    })
}
