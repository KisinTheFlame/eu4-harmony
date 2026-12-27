use super::*;
use crate::{
    domain::{dialogs::hover::topbar::with_tooltip_aggregate, governance::cultures::culture, provinces::construction_completion, ProvinceId},
    economy::{
        localized as format_text,
        Value::{Fixed, Integer, Text},
    },
    Province,
};
use eu4_harmony_core_native::objects::Construction;
use std::cmp::Reverse;

static CAN_CORE: CheckedCall<2> = CheckedCall::direct(0xf82f2a, "e8 c1 ea 3f ff", "Core eligibility and reasons");
static TIME: CheckedCall<2> = CheckedCall::direct(0xf83093, "e8 18 e7 3f ff", "Months needed to make a core");
static PRIORITY: CheckedCall<3> = CheckedCall::direct(0xf91bd9, "e8 a2 41 a9 ff", "Core all priority by province overextension");
static WHOLE: CheckedCall<2> = CheckedCall::direct(0xf836fd, "e8 3e 04 78 00", "Whole development in the core list");
static IS_CORE: CheckedCall<2> = CheckedCall::direct(0xf83939, "e8 02 4f 11 ff", "Existing core on an owned province");
const CHECK_FLAGS: usize = 0x10000;
const CORE: u32 = 0x2dfd;
const PROGRESS: usize = 0x10;
const DESCRIBE: usize = 0x18;

pub(super) fn points() -> Vec<Point> {
    vec![
        CAN_CORE.point(),
        TIME.point(),
        PRIORITY.point(),
        WHOLE.point(),
        IS_CORE.point(),
        Point::keep(0xf8e41f, "4c 8b b2 38 13 00 00 48 63 82 44 13 00 00", "Owned province order in overextension management")
            .uses(&[crate::Country::OWNED, crate::Country::OWNED_COUNT]),
        Point::keep(0xf82f1d, "c7 44 24 48 00 00 01 00", "Coring eligibility flags").uses(&[CHECK_FLAGS]),
        Point::keep(0xf8e4c8, "48 83 bf e0 02 00 00 00 74 5c f6 87 58 09 00 00 10", "State and province flag for core candidates").uses(&[
            Province::STATE,
            Province::HIDDEN,
            Province::CITY_BIT as usize,
        ]),
        Point::keep(0xf82e93, "81 79 08 fd 2d 00 00", "Coring construction in the stability page").uses(&[Construction::KIND, CORE as usize]),
        Point::keep(0xf82eb6, "48 83 c1 10 48 8b 01 48 8d 55 f8 ff 50 18", "Coring progress tooltip").uses(&[PROGRESS, DESCRIBE]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Core {
    pub id: ProvinceId,
    pub owned_index: usize,
    pub name: Tip,
    pub culture: Tip,
    pub development: GameText,
    pub development_tip: Tip,
    pub impact: GameText,
    pub impact_tip: Tip,
    pub cost: GameText,
    pub cost_tip: Tip,
    pub build: Choice,
    pub cancel: Choice,
    /// The construction comparator uses thousandths, even when two bars show the same percentage.
    pub completion: Option<i32>,
    pub progress_tip: Tip,
    pub included: bool,
    pub points: i32,
    pub development_value: i32,
    pub impact_share: i32,
}
impl Core {
    pub(in crate::domain::internal) fn bytes(&self) -> usize {
        self.name.bytes()
            + self.culture.bytes()
            + self.development.byte_len()
            + self.development_tip.bytes()
            + self.impact.byte_len()
            + self.impact_tip.bytes()
            + self.cost.byte_len()
            + self.cost_tip.bytes()
            + self.build.bytes()
            + self.cancel.bytes()
            + self.progress_tip.bytes()
    }
}

fn describe(m: &Memory, ctx: &Ctx, p: Province, owned_index: usize, existing: bool, budget: &mut i32) -> GResult<Core> {
    let id = p.id(m)?;
    let name = province_name(m, p)?;
    let country = ctx.country.addr();
    let (may, why) = game_string::written(m, |out| {
        let check = [p.addr(), out, CHECK_FLAGS];
        CAN_CORE.target().call(m, [country, check.as_ptr() as usize])
    })?;
    let mut spending = power::Spending::about_province(m, 17, p.addr(), 0)?;
    let mut further = Vec::new();
    let cost = spending.core_cost(m, ctx.player, &mut further)?;
    let points = cost.points;
    let enabled = may as u8 != 0;
    let included = enabled && points <= *budget;
    if included {
        *budget -= points;
    }
    let amount = number(points)?;
    let cost_tip = format_text(m, c"CORE_EXPLAIN_BUY", [(c"POINTS", Text(amount.as_bytes()))])?;
    let main = if why.len() < 2 {
        let months = TIME.target().call(m, [country, p.addr()])? as i32;
        let time = if months == 0 { localized(m, "CORING_IS_INSTANT")? } else { format_text(m, c"TIME_MONTHS", [(c"MONTHS", Integer(months))])? };
        text([cost_tip.as_bytes(), b" ", time.as_bytes()].concat())?
    } else {
        text(why)?
    };
    let mut detail = format_text(m, c"TOTAL_CORE_POWER_COST", [(c"VALUE", Text(amount.as_bytes()))])?.into_bytes();
    detail.extend(cost.modifiers);
    if !further.is_empty() {
        detail.extend(localized(m, "CORE_COST_FURTHER_MODIFIED_BY")?.as_bytes());
        detail.extend(further);
    }
    let build = Choice::new(main, text(detail)?, enabled.then(|| power::written(ctx.player.letters(), 17, PowerKind::Adm, id)))?;
    let mut completion = None;
    let mut progress_tip = Tip::default();
    let mut cancel = Choice::default();
    for current in p.constructions().read(m, 4096)? {
        if current.kind(m)? == CORE {
            let object = current.addr() + PROGRESS;
            let (main, delayed) = with_tooltip_aggregate(m, |out| m.call(m.vslot(object, DESCRIBE)?, &[object, out]).map(|_| ()))?;
            progress_tip = Tip::new(text(main)?, text(delayed)?);
            completion = Some(construction_completion(m, current)?);
            let order =
                (current.country(m)? == ctx.player).then(|| write("cancel_build_core", Block::new().tag("country", ctx.player.letters()).word("province", id)));
            cancel = Choice::new(localized(m, "CANCEL")?, GameText::empty(), order)?;
            break;
        }
    }
    let mut dev = 0i32;
    statistics::DEVELOPMENT.target().call(m, [p.addr(), (&raw mut dev) as usize, 0, 1, 0])?;
    let (_, value) = game_string::written(m, |out| WHOLE.target().call(m, [out, (&raw const dev) as usize]))?;
    let development_tip = text([localized(m, "DEVELOPMENT")?.as_bytes(), b"\xa7Y", &value, b"\xa7!"].concat())?;
    let culture = match p.culture(m)? {
        Some(c) => text(game_string::read(m, c.addr() + culture::NAME)?)?,
        None => GameText::empty(),
    };
    // The row starts at -1.000 and only non-cores replace it with their
    // share of total overextension. The displayed percentage is absolute.
    let mut share = -1000;
    let (impact, impact_tip) = if existing {
        (number("-")?, format_text(m, c"COLONIAL_CORE", [(c"PROV", Text(name.as_bytes()))])?)
    } else {
        let total = i64::from(ctx.country.overextension(m)?) * 100;
        let mut effect = 0i64;
        share = 0;
        if total > 0 && statistics::AFFECTS.target().call(m, [p.addr(), ctx.player.0 as usize])? as u8 != 0 {
            let mut factor = 0i32;
            statistics::IMPACT.target().call(m, [country, (&raw mut factor) as usize])?;
            effect = i64::from(factor) * i64::from(dev) / 1000;
            share = (effect * 1000 / total) as i32;
        }
        let label = text([statistics::decimal(m, effect as i32, 2)?.as_bytes(), b"%"].concat())?;
        (label, format_text(m, c"OVEREXT_PROV_PART", [(c"VAL", Fixed(share))])?)
    };
    Ok(Core {
        id: ProvinceId::new(id as u32).ok_or_else(|| "invalid core province".to_owned())?,
        owned_index,
        name: name.into(),
        culture: culture.into(),
        development: text(value)?,
        development_value: dev,
        development_tip: development_tip.into(),
        impact,
        impact_share: share,
        impact_tip: impact_tip.into(),
        cost: amount,
        cost_tip: cost_tip.into(),
        build,
        cancel,
        completion,
        progress_tip,
        included,
        points,
    })
}

pub(super) fn capture(m: &Memory, ctx: &Ctx) -> GResult<Box<[Core]>> {
    let mut candidates = Vec::new();
    let mut budget = power::points_of(m, ctx.country.addr(), PowerKind::Adm)?;
    let map = crate::province_array(m, ctx.world)?;
    let owned = ctx.country.owned(m)?;
    for index in 0..eu4_harmony_core_native::containers::bounded(ctx.country.owned_count(m)?, map.count)? {
        let id = m.i32(owned + size_of::<i32>() * index)?;
        let p = map.get(id as usize).ok_or_else(|| "invalid owned province".to_owned())?;
        if !p.is_city(m)? {
            continue;
        }
        let existing = IS_CORE.target().call(m, [p.addr(), ctx.player.0 as usize])? as u8 != 0;
        if existing && (p.state(m)?.is_none() || !p.territorial_cores().read(m, 32768)?.iter().any(|t| t.index() == ctx.player.index())) {
            continue;
        }
        let mut priority = 0i32;
        PRIORITY.target().call(m, [p.addr(), (&raw mut priority) as usize, ctx.player.0 as usize])?;
        candidates.push((Reverse(priority), p, index, existing));
    }
    // Keep batch spending in native priority order regardless of the selected column.
    candidates.sort_by_key(|row| row.0);
    candidates.into_iter().map(|(_, p, index, existing)| describe(m, ctx, p, index, existing, &mut budget)).collect()
}
