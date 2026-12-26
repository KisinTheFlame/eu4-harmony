//! Selected subject statistics. Each native formatter receives the selected
//! country, even where the viewer has a different form of government.
use super::values::{aggregate, decimal};
use super::*;
use crate::domain::dialogs::hover::topbar;
const RESOURCES: GameFunction<3> = GameFunction::at(0xae8c10);
const TREASURY: GameFunction<2> = GameFunction::at(0x14341e0);
const BALANCE: GameFunction<4> = GameFunction::at(0x14bd200);
const UNITY: GameFunction<3> = GameFunction::at(0x1434fd0);
const DEVOTION: GameFunction<3> = GameFunction::at(0x1434ae0);
const MERITOCRACY: GameFunction<3> = GameFunction::at(0x1434830);
const LEGITIMACY: GameFunction<3> = GameFunction::at(0x1434e20);
const TRADITION: GameFunction<3> = GameFunction::at(0x1434c80);
const GOVERNMENT_DETAILS: GameFunction<2> = GameFunction::at(0xf53020);
const SAILORS: GameFunction<2> = GameFunction::at(0x3356b0);
const MANPOWER: GameFunction<2> = GameFunction::at(0x335360);
static TAX_BASE: CheckedCall<4> = CheckedCall::direct(0xf55022, "e8 89 86 ab ff", "subject base tax");
static PRODUCTION_BASE: CheckedCall<4> = CheckedCall::direct(0xf5503a, "e8 b1 8f ab ff", "subject base production");
static MANPOWER_BASE: CheckedCall<4> = CheckedCall::direct(0xf55051, "e8 fa 8a ab ff", "subject base manpower");
static FORMAT: CheckedCall<4> = CheckedCall::direct(0xf550de, "e8 5d eb 7a 00", "subject development amount");
static LOANS: CheckedCall<1> = CheckedCall::direct(0xf54c83, "e8 08 8a 3e ff", "subject loan count");
static DEBT: CheckedCall<4> = CheckedCall::direct(0xf54ca7, "e8 f4 32 39 ff", "subject loan cost");
static INCOME_NAME: CheckedCall<2> = CheckedCall::direct(0xf54e0d, "e8 8e da b9 ff", "subject income category");
static EXPENSE_NAME: CheckedCall<2> = CheckedCall::direct(0xf54f16, "e8 d5 da b9 ff", "subject expense category");
static SHOW_EXPENSE: CheckedCall<1> = CheckedCall::direct(0xf54ee1, "e8 6a d9 b9 ff", "subject expense visibility");
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(RESOURCES, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 48", "grouped resource count"),
        Point::keep(TREASURY, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 48", "country treasury"),
        Point::keep(BALANCE, "48 89 5c 24 18 48 89 4c 24 08 55 56 57 41 54 41", "colored subject balance"),
        Point::keep(UNITY, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 60 48", "displayed horde unity"),
        Point::keep(DEVOTION, "48 89 5c 24 08 55 48 8b ec 48 81 ec 80 00 00 00", "displayed devotion"),
        Point::keep(MERITOCRACY, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 48", "displayed meritocracy"),
        Point::keep(LEGITIMACY, "48 89 5c 24 08 55 48 8b ec 48 81 ec 80 00 00 00", "displayed legitimacy"),
        Point::keep(TRADITION, "48 89 5c 24 08 55 48 8b ec 48 81 ec 80 00 00 00", "displayed republican tradition"),
        Point::keep(GOVERNMENT_DETAILS, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55", "subject prestige and corruption"),
        Point::keep(SAILORS, "48 89 54 24 10 55 53 56 57 41 54 41 56 41 57 48", "subject sailors details"),
        Point::keep(MANPOWER, "48 89 54 24 10 55 53 56 57 41 54 41 56 41 57 48", "subject manpower details"),
        TAX_BASE.point(),
        PRODUCTION_BASE.point(),
        MANPOWER_BASE.point(),
        FORMAT.point(),
        LOANS.point(),
        DEBT.point(),
        INCOME_NAME.point(),
        EXPENSE_NAME.point(),
        SHOW_EXPENSE.point(),
        Point::keep(0xf59438, "49 83 bd 78 9a 00 00 00", "native subject").uses(&[Country::NATIVE]),
        Point::keep(0xf54d88, "bf 70 07 00 00", "subject ledger income").uses(&[Country::LAST_INCOME]),
        Point::keep(0xf54ea5, "bf bc 07 00 00", "subject ledger expenses").uses(&[Country::LAST_EXPENSES]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Government {
    Unity,
    Native,
    Devotion,
    Meritocracy,
    Legitimacy,
    Republic,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Details {
    pub heading: Metric,
    pub development: Metric,
    pub manpower: Metric,
    pub sailors: Metric,
    pub treasury: Metric,
    pub income: Metric,
    pub expenses: Metric,
    pub balance: Metric,
    pub government: Box<[(Government, Metric)]>,
}
impl Details {
    pub(super) fn bytes(&self) -> usize {
        [&self.heading, &self.development, &self.manpower, &self.sailors, &self.treasury, &self.income, &self.expenses, &self.balance]
            .into_iter()
            .map(Metric::bytes)
            .sum::<usize>()
            + rows(&self.government, |(_, metric)| metric.bytes())
    }
}

fn government(m: &Memory, c: Country, tag: Tag) -> GResult<Box<[(Government, Metric)]>> {
    let reforms = functions::REFORMS.call(m, [c.addr()])?;
    let is = |f: GameFunction<1>| f.call(m, [reforms]).map(|v| v as u8 != 0);
    let mut kinds = Vec::new();
    if is(functions::NOMAD)? {
        kinds.push(Government::Unity)
    }
    if c.native(m)? != 0 {
        kinds.push(Government::Native)
    } else if is(functions::HAS_DEVOTION)? {
        kinds.push(Government::Devotion)
    } else if is(functions::HAS_MERITOCRACY)? {
        kinds.push(Government::Meritocracy)
    } else if is(functions::HAS_LEGITIMACY)? {
        kinds.push(Government::Legitimacy)
    } else if is(functions::REPUBLIC)? {
        kinds.push(Government::Republic)
    }
    let mut metrics = Vec::new();
    for kind in kinds {
        let (label, main) = if kind == Government::Native {
            // Vanilla leaves the native tribe label at its definition text.
            (GameText::empty(), local(m, c"NATIVE_TRIBE_VAL")?)
        } else {
            let (value, tooltip, flag) = match kind {
                Government::Unity => (UNITY, topbar::UNITY, 1),
                Government::Devotion => (DEVOTION, topbar::DEVOTION, 0),
                Government::Meritocracy => (MERITOCRACY, topbar::MERITOCRACY, 1),
                Government::Legitimacy => (LEGITIMACY, topbar::LEGITIMACY, 1),
                Government::Republic => (TRADITION, topbar::TRADITION, 0),
                Government::Native => unreachable!(),
            };
            (written(m, |out| value.call(m, [out, c.addr(), 1]))?, written(m, |out| tooltip.call(m, [out, tag.0 as usize, flag]))?)
        };
        let mut tip = aggregate(m, |out| GOVERNMENT_DETAILS.call(m, [out, tag.0 as usize]))?;
        tip.main = main;
        metrics.push((kind, Metric { label, tip }));
    }
    Ok(metrics.into())
}
fn formatted(m: &Memory, raw: i32, places: usize) -> GResult<GameText> {
    written(m, |out| FORMAT.target().call(m, [out, &raw const raw as usize, places, 0]))
}

fn development(m: &Memory, ctx: &Ctx, c: Country, s: &Subject) -> GResult<Tip> {
    let map = crate::province_array(m, ctx.world)?;
    let count = eu4_harmony_core_native::containers::bounded(c.owned_count(m)?, map.count)?;
    let owned = c.owned(m)?;
    let mut components = [0i32; 3];
    for i in 0..count {
        let p = map.get(m.u32(owned + i * 4)? as usize).ok_or_else(|| "missing subject province".to_string())?;
        for (total, get) in components.iter_mut().zip([&TAX_BASE, &PRODUCTION_BASE, &MANPOWER_BASE]) {
            let mut value = 0i32;
            get.target().call(m, [p.addr(), &raw mut value as usize, 1, 0])?;
            *total = total.wrapping_add(value);
        }
    }
    let [tax, production, manpower] = components;
    Ok(localized(
        m,
        c"CV_SUB_DEV_TOTAL_INFO",
        &[
            (c"DEV", formatted(m, tax.wrapping_add(production).wrapping_add(manpower), 0)?.as_bytes()),
            (c"PROVS", s.provinces.as_bytes()),
            (c"HOME", c.home_cores(m)?.to_string().as_bytes()),
            (c"TAX", formatted(m, tax, 0)?.as_bytes()),
            (c"PRODUCTION", formatted(m, production, 0)?.as_bytes()),
            (c"MANPOWER", formatted(m, manpower, 0)?.as_bytes()),
            (c"WHO", s.name.as_bytes()),
        ],
    )?
    .into())
}
fn resources(m: &Memory, c: Country, field: usize, scale: usize, base: GameFunction<2>, extra: GameFunction<2>) -> GResult<Metric> {
    let label = written(m, |out| RESOURCES.call(m, [out, c.addr() + field, scale]))?;
    let mut tip = aggregate(m, |out| base.call(m, [c.addr(), out]))?;
    let more = aggregate(m, |out| extra.call(m, [c.addr(), out]))?;
    tip.delayed = text([tip.delayed.as_bytes(), b"\n", more.main.as_bytes(), b"\n", more.delayed.as_bytes()].concat())?;
    Ok(Metric { label, tip })
}
fn treasury(m: &Memory, c: Country) -> GResult<Metric> {
    let label = written(m, |out| TREASURY.call(m, [out, c.addr()]))?;
    let mut tip = aggregate(m, |out| topbar::CASH_TOOLTIP.call(m, [c.addr(), out]))?;
    let n = LOANS.target().call(m, [c.addr()])? as i32;
    if n > 0 {
        let mut amount = 0i32;
        DEBT.target().call(m, [c.addr(), &raw mut amount as usize, 1, 1])?;
        let loans = localized(m, c"THEY_HAVE_LOANS", &[(c"NUM", n.to_string().as_bytes()), (c"DUCATS", formatted(m, amount, 1)?.as_bytes())])?;
        tip.delayed = text([tip.delayed.as_bytes(), b"\n", loans.as_bytes(), b"\n"].concat())?;
    }
    Ok(Metric { label, tip })
}
fn ledger(m: &Memory, c: Country, income: bool) -> GResult<Tip> {
    let (field, count, name, prefix) = if income {
        (Country::LAST_INCOME, Country::INCOME_CATEGORIES, &INCOME_NAME, b": \xa7G+")
    } else {
        (Country::LAST_EXPENSES, Country::EXPENSE_CATEGORIES, &EXPENSE_NAME, b": \xa7R-")
    };
    let mut lines = Vec::new();
    for i in 0..count {
        let value = m.i32(c.addr() + field + i * 4)?;
        if value == 0 || if income { matches!(i, 9..=11 | 13 | 14) } else { SHOW_EXPENSE.target().call(m, [i])? as u8 == 0 } {
            continue;
        }
        lines.extend(game_string::written(m, |out| name.target().call(m, [out, i]))?.1);
        lines.extend_from_slice(prefix);
        lines.extend_from_slice(formatted(m, value, 2)?.as_bytes());
        lines.extend_from_slice(b"\xa7!\n");
    }
    Ok(text(lines)?.into())
}
pub(super) fn capture(m: &Memory, ctx: &Ctx, c: Country, s: &Subject) -> GResult<Details> {
    let label = text([s.name.as_bytes(), b" - ", s.kind.as_bytes()].concat())?;
    let dev = text((c.development(m)? / 1000).to_string())?;
    let mut title = yellow(&label, b"\n")?.into_bytes();
    if dlc(m, crate::domain::governance::RIGHTS)? {
        title.extend(game_string::localized_with(
            m,
            c"ROM_SUBJECT_GENERAL_DETAILS".as_ptr() as usize,
            &[(c"DEV", dev.as_bytes()), (c"PROVS", s.provinces.as_bytes())],
        )?);
    }
    let budget = crate::domain::bar::monthly_budget(m, c)?;
    let balance = budget.balance();
    Ok(Details {
        heading: Metric { label, tip: text(title)?.into() },
        development: Metric { label: dev, tip: development(m, ctx, c, s)? },
        manpower: resources(m, c, Country::MANPOWER, 1000, topbar::MANPOWER_TOOLTIP, MANPOWER)?,
        sailors: resources(m, c, Country::SAILORS, 1, topbar::SAILORS_TOOLTIP, SAILORS)?,
        treasury: treasury(m, c)?,
        income: Metric { label: decimal(budget.income, false, false)?, tip: ledger(m, c, true)? },
        expenses: Metric { label: decimal(budget.expenses, false, false)?, tip: ledger(m, c, false)? },
        balance: Metric { label: written(m, |out| BALANCE.call(m, [out, &raw const balance as usize, 2, 1]))?, tip: local(m, c"CV_BALANCE_DESC")?.into() },
        government: government(m, c, s.tag)?,
    })
}
