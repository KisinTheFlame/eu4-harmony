use super::*;
use crate::{
    domain::{
        dialogs::hover::topbar::{describe, with_tooltip_aggregate},
        governance::RIGHTS,
        CheckedCall,
    },
    economy::{
        calculate_maintenance_prices, localized, MaintenanceSettings, Permille,
        Value::{Fixed, Integer, Text},
    },
};
use eu4_harmony_core_native::{
    objects::{gui::functions::ADD_MONTHS, list, world::trade_nodes, CountryCachedData, Loan as NativeLoan, RouteOptions},
    points::GameFunction,
};

// The top bar already registers the income function itself.
static INCOME: CheckedCall<2> = CheckedCall::direct(0x3337e4, "e8 97 6a 03 00", "Monthly income components in the cash tooltip");
static MONTHLY_INFLATION: CheckedCall<3> = CheckedCall::direct(0xec074e, "e8 cd 9e 47 ff", "Monthly inflation and its sources");
static COLLECTS_IN_NODE: CheckedCall<2> = CheckedCall::direct(0xeb98ab, "e8 50 f5 c9 ff", "Whether a country collects in a trade node");
static NODE_COUNTRY_MONEY: CheckedCall<3> = CheckedCall::direct(0xeb992b, "e8 30 f5 c9 ff", "Trade income collected by a country in a node");
static DLC_ACTIVE: CheckedCall<1> = CheckedCall::direct(0xeb83e5, "e8 86 78 21 ff", "Check whether an economy DLC feature is active");
static COUNTRY_MODIFIERS: CheckedCall<1> = CheckedCall::direct(0xeba334, "e8 17 34 a8 ff", "Country active modifiers container");
static MODIFIER_VALUE: CheckedCall<3> = CheckedCall::direct(0xeba30b, "e8 c0 c8 a2 ff", "Read a country modifier value");
static PROVINCE_TAX_INCOME: CheckedCall<6> = CheckedCall::direct(0xeb8de5, "e8 16 76 b5 ff", "Annual tax income of a province");
static PROVINCE_TRADE_GOOD: CheckedCall<1> = CheckedCall::direct(0xeb9321, "e8 ca d7 b5 ff", "Trade good produced in a province");
pub(in crate::domain) static TRADE_GOOD_IS_GOLD: CheckedCall<1> = CheckedCall::direct(0xeb9329, "e8 12 0a 1e ff", "Whether a trade good produces gold");
static PROVINCE_PROD_INCOME: CheckedCall<4> = CheckedCall::direct(0xeb934a, "e8 61 87 b5 ff", "Annual production or gold income of a province");
const HISTORY: usize = 0xf8;
static INFLATION_TEXT: CheckedCall<2> = CheckedCall::direct(0xec1d35, "e8 76 95 47 ff", "Current inflation modifiers");
static EXPENSE_TEXT: CheckedCall<2> = CheckedCall::direct(0xec2090, "e8 9b 1d 84 00", "Rounded expenses on the economy page");
static CULTURE_GROUP: CheckedCall<1> = CheckedCall::direct(0xec3305, "e8 06 95 43 ff", "Culture group for the development tooltip");
const GROUP_VALID: usize = 0x40;
const GROUP_NAME: usize = 0x58;
pub(in crate::domain) const DLC_RANK: usize = 0x233ff40;
pub(in crate::domain) const UNION_RANK: usize = 0x233e284;
const UNION_DEVELOPMENT: usize = 0x233e288;
const CAN_DEBASE: GameFunction<1> = GameFunction::at(0x33e360);
const MAX_DEBASE: GameFunction<1> = GameFunction::at(0x3f6e60);
const DEBASE_CORRUPTION: usize = 0x233dabc;
const DEBASE_ACTION: usize = 0x346b;
const BANKRUPTCY_MODIFIER: usize = 0x560;
static DEBASE_EFFECTS: CheckedCall<7> = CheckedCall::direct(0xec53fc, "e8 0f 79 1c ff", "Age effects of debasing currency");
const MAX_CORRUPTION: usize = 0x233e150;
const DEBASE_MONTHS: usize = 0x233e14c;
const MAX_MONTHS: usize = 0x233dc80;
const MONTHS_SPENT: usize = 0x109c;
static FIRST_DAY: CheckedCall<2> = CheckedCall::direct(0xec2303, "e8 08 5a 60 00", "First day of the next debasement month");
static DEBASE_DATE: CheckedCall<3> = CheckedCall::direct(0xec2316, "e8 15 35 82 ff", "Earliest date to debase currency");
const EXPENSES: GameFunction<2> = GameFunction::at(0x36a540);
const ROOT_OUT: GameFunction<3> = GameFunction::at(0x3ed850);
const CORRUPTION: usize = 0xed4;
pub(in crate::domain) const MAX_WAR_EXHAUSTION: usize = 0x233db34;
const AUTONOMY: usize = 0x2038;
const HOME_AUTONOMY: usize = 0x2040;
const HOME_CORES: usize = Country::HOME_CORES;
pub(in crate::domain) const DEVELOPMENT: usize = Country::DEVELOPMENT;
const CONTROLLED_PROVINCES: usize = 0x1348;
pub(in crate::domain) const DLC_CONDOTTIERI: usize = 0x233ff3c;
pub(super) const TAX_INCOME_MODIFIER: usize = 0x18;
pub(super) const GLOBAL_TARIFFS_MODIFIER: usize = 0x84;
pub(super) const VASSAL_INCOME_MODIFIER: usize = 0xa7;

pub(super) fn points() -> Vec<Point> {
    vec![
        INCOME.point(),
        FIRST_DAY.point(),
        DEBASE_DATE.point(),
        DEBASE_EFFECTS.point(),
        Point::keep(0xec53efusize, "41 b8 6b 34 00 00", "Debase currency action").uses(&[DEBASE_ACTION]),
        Point::keep(0xec4883usize, "4c 8b b8 60 05 00 00", "Bankruptcy static modifier").uses(&[BANKRUPTCY_MODIFIER]),
        Point::keep(0xec2249usize, "8b 05 31 ba 47 01 41 2b 85 9c 10 00 00 3b 05 f0 be 47 01 8b 05 ee be 47 01", "Remaining debasements and corruption limit")
            .uses(&[MAX_MONTHS, MONTHS_SPENT, DEBASE_MONTHS, MAX_CORRUPTION]),
        MONTHLY_INFLATION.point(),
        INFLATION_TEXT.point(),
        EXPENSE_TEXT.point(),
        CULTURE_GROUP.point(),
        Point::keep(0xec2ffeusize, "48 8d 88 90 15 00 00", "War exhaustion modifier")
            .uses(&[eu4_harmony_core_native::objects::CountryModifiers::WAR_EXHAUSTION]),
        Point::keep(0xec3310usize, "ff 52 40", "Valid culture group").uses(&[GROUP_VALID]),
        Point::keep(0xec331busize, "48 8d 0d 1e cc 47 01", "Government rank DLC").uses(&[DLC_RANK]),
        Point::keep(0xec332busize, "83 3d 52 af 47 01 00", "Cultural union rank").uses(&[UNION_RANK]),
        Point::keep(0xec3340usize, "4c 8d 48 58 48 8d 0d 3d af 47 01", "Culture group name and development for a cultural union")
            .uses(&[GROUP_NAME, UNION_DEVELOPMENT]),
        COLLECTS_IN_NODE.point(),
        NODE_COUNTRY_MONEY.point(),
        DLC_ACTIVE.point(),
        Point::keep(0xebff1eusize, "48 8d 0d fb ff 47 01", "Rights of Man gates currency debasement").uses(&[RIGHTS]),
        COUNTRY_MODIFIERS.point(),
        MODIFIER_VALUE.point(),
        PROVINCE_TAX_INCOME.point(),
        PROVINCE_TRADE_GOOD.point(),
        TRADE_GOOD_IS_GOLD.point(),
        PROVINCE_PROD_INCOME.point(),
        Point::keep(0x8bd185usize, "3b 81 bc 21 00 00 7d 10 48 69 c0 38 01 00 00 48 03 81 b0 21 00 00", "Trade node array on the world").uses(&[
            trade_nodes::NODE_COUNT,
            trade_nodes::NODE_SIZE,
            trade_nodes::NODES,
        ]),
        Point::keep(0x9a1c0usize, "48 8d 81 48 13 00 00 c3", "Controlled provinces list on a country").uses(&[CONTROLLED_PROVINCES]),
        Point::keep(0xeb8492usize, "48 8d 0d a3 7a 48 01", "Condottieri DLC flag").uses(&[DLC_CONDOTTIERI]),
        Point::keep(0xec0346usize, "8b 15 e8 d7 47 01", "Maximum war exhaustion define").uses(&[MAX_WAR_EXHAUSTION]),
        Point::keep(0xeba32dusize, "49 8d 8f c0 28 00 00", "Country modifier source on the economy page").uses(&[Country::MODIFIERS]),
        Point::keep(0xeba5eeusize, "48 8d 48 08", "Modifier values offset").uses(&[CountryCachedData::MODIFIERS]),
        Point::keep(0xeb8b7busize, "41 b8 18 00 00 00", "Country flat tax income modifier index").uses(&[TAX_INCOME_MODIFIER]),
        Point::keep(0xeba2feusize, "41 b8 84 00 00 00", "Global tariffs modifier index").uses(&[GLOBAL_TARIFFS_MODIFIER]),
        Point::keep(0xeba5f2usize, "41 b8 a7 00 00 00", "Vassal income modifier index").uses(&[VASSAL_INCOME_MODIFIER]),
        Point::keep(0xeb0fc0usize, "48 8d 81 f8 00 00 00 c3", "Country inflation history").uses(&[HISTORY]),
        Point::keep(0xc9830usize, "48 8b 41 08 48 2b 01 48 c1 f8 02 c3", "Number of inflation samples"),
        Point::keep(CAN_DEBASE, "8b 05 1a f9 ff 01 2b 81 9c 10 00 00", "Check currency debasement"),
        Point::keep(MAX_DEBASE, "8b 05 ea 72 f4 01 45 33 c0 2b 81 d0 0e 00 00", "Maximum consecutive debasements"),
        Point::keep(0xec2575usize, "8b 0d 41 b5 47 01", "Corruption per debasement").uses(&[DEBASE_CORRUPTION]),
        Point::keep(0xec3141usize, "49 63 8d 40 20 00 00", "Average autonomy in state cores").uses(&[HOME_AUTONOMY]),
        Point::keep(0xec3199usize, "49 63 95 38 20 00 00", "Average autonomy of owned provinces").uses(&[AUTONOMY]),
        Point::keep(0xec3246usize, "41 8b 8d 0c 20 00 00", "Number of state cores").uses(&[HOME_CORES]),
        Point::keep(0xec2f39usize, "41 8b 9d 10 0d 00 00", "War exhaustion in the economy hover").uses(&[Country::WAR_EXHAUSTION]),
        Point::keep(EXPENSES, "48 89 5c 24 18 48 89 6c 24 20 56 57 41 56 48 81 ec 80 00 00 00", "Monthly expense components"),
        Point::keep(ROOT_OUT, "48 89 5c 24 18 48 89 6c 24 20 56 57 41 56 48 83 ec 30", "Root out corruption price"),
        Point::keep(0x2c621dusize, "8b 86 d4 0e 00 00", "Country corruption spending").uses(&[CORRUPTION]),
        Point::keep(0xec052ausize, "49 8d 95 1c 0e 00 00", "Development on the economy page").uses(&[DEVELOPMENT]),
    ]
}

pub(super) fn may_debase(m: &Memory, ctx: &World, c: Country, n: i32) -> GResult<bool> {
    Ok(n > 0
        && dlc_active(m, RIGHTS)?
        && CAN_DEBASE.call(m, [c.addr()])? & 255 != 0
        && !economy::ruin_blocked(m, ctx, c)?
        && n <= MAX_DEBASE.call(m, [c.addr()])? as i32)
}
fn bankruptcy_prompt(m: &Memory) -> GResult<ConfirmPrompt> {
    use crate::commands::movement::{HUNT_SETTING, SETTING};
    use eu4_harmony_core_native::objects::campaign::functions::STATIC_MODIFIERS;
    let db = STATIC_MODIFIERS.call(m, [])?;
    let modifier = m.ptr(db + BANKRUPTCY_MODIFIER)?;
    let effects = groups::modifier_lines(m, modifier, false)?;
    let additional = if SETTING.call(m, [m.at(HUNT_SETTING)])? as u8 != 0 { loc(m, "CV_GO_BANKRUPT_TEXT_COT_TC_INVESTMENTS")? } else { GameText::empty() };
    let duration = m.i32(m.at(maintenance::GROWTH_YEARS))?;
    let body = localized(
        m,
        c"CV_GO_BANKRUPT_TEXT",
        [(c"EFFECT", Text(effects.as_bytes())), (c"DURATION", Integer(duration)), (c"ADDITIONAL_EFFECT", Text(additional.as_bytes()))],
    )?;
    Ok(ConfirmPrompt { title: loc(m, "CV_GO_BANKRUPT_TITLE")?, body })
}

fn debase_prompt(m: &Memory, ctx: &World, c: Country, count: i32) -> GResult<ConfirmPrompt> {
    let amount = (m.i32(c.addr() + economy::ESTIMATED_LOAN)?.wrapping_mul(6) / 1000).wrapping_mul(count);
    let scale = count.wrapping_mul(1000);
    let corruption = (i64::from(m.i32(m.at(DEBASE_CORRUPTION))?) * i64::from(scale) / 1000) as i32;
    let mut body = localized(m, c"CV_DEBASE_CURRENCY_CONFIRM_TEXT", [(c"VAL", Integer(amount)), (c"CORRUPTION", Text(&economy::decimal(m, corruption, 1)?))])?;
    if let Some(age) = ctx.world.age(m)? {
        let mut change = 0i32;
        body = text(game_string::with_string(m, body.as_bytes(), |out| {
            DEBASE_EFFECTS.target().call(m, [age.addr(), &raw mut change as usize, DEBASE_ACTION, c.addr(), 0, &raw const scale as usize, out])?;
            game_string::read(m, out)
        })?)?;
    }
    Ok(ConfirmPrompt { title: loc(m, "CV_DEBASE_CURRENCY_CONFIRM_TITLE")?, body })
}

fn debase(m: &Memory, c: Country, ctx: &World, limit: i32, blocked: bool) -> GResult<Option<Debasement>> {
    if !dlc_active(m, RIGHTS)? {
        return Ok(None);
    }
    let maximum = MAX_DEBASE.call(m, [c.addr()])? as i32;
    let months = m.i32(m.at(DEBASE_MONTHS))?;
    let capacity = m.i32(m.at(MAX_MONTHS))?;
    let remaining = capacity.wrapping_sub(m.i32(c.addr() + MONTHS_SPENT)?);
    let max_corruption = economy::decimal(m, limit, 1)?;
    let mut main = economy::heading(&loc(m, "DOMESTIC_DEBASE_CURRENCY")?);
    let mut delayed = Vec::new();
    let can = CAN_DEBASE.call(m, [c.addr()])? & 255 != 0;

    let description = if !can {
        if remaining < months {
            let mut date = ctx.date;
            ADD_MONTHS.call(m, [&raw mut date as usize, months.wrapping_sub(remaining) as usize])?;
            FIRST_DAY.target().call(m, [&raw mut date as usize, 0])?;
            let (_, date) = game_string::written(m, |out| DEBASE_DATE.target().call(m, [&raw const date as usize, out, 0]))?;
            format_text(m, c"CAN_DEBASE_EARLIEST", &[(c"DATE", &date), (c"MAX_CORRUPTION", &max_corruption)])?
        } else {
            format_text(m, c"NO_MORE_DEBASING", &[(c"MAX_CORRUPTION", &max_corruption)])?
        }
    } else if blocked {
        economy::blocked_until(m, c, c"NO_NATION_RUINING_DEBASING")?
    } else {
        let amount = m.i32(c.addr() + economy::ESTIMATED_LOAN)?.wrapping_mul(6) / 1000;
        let corruption = economy::decimal(m, m.i32(m.at(DEBASE_CORRUPTION))?, 1)?;
        let available = remaining.checked_div(months).ok_or_else(|| "invalid currency recharge period".to_string())?;
        delayed.extend_from_slice(localized(m, c"DEBASE_CURRENCY_MORE", [(c"FACTOR", Integer(maximum))])?.as_bytes());
        localized(
            m,
            c"DEBASE_CURRENCY",
            [(c"AMOUNT", Integer(amount)), (c"CORRUPTION", Text(&corruption)), (c"MAX_CORRUPTION", Text(&max_corruption)), (c"FACTOR", Integer(available))],
        )?
    };
    main.extend_from_slice(description.as_bytes());
    let uses = (i64::from(capacity) * 1000).checked_div(i64::from(months)).unwrap_or(-1) as i32;
    let max_uses = economy::decimal(m, uses, 0)?;
    // The page adds one line break. The English explanation starts with another.
    delayed.push(b'\n');
    delayed.extend_from_slice(localized(m, c"DEBASE_CURRENCY_EXPLAIN", [(c"MONTHS", Integer(months)), (c"MAX_USES", Text(&max_uses))])?.as_bytes());
    let enabled = can && !blocked && maximum > 0;
    let confirm = enabled.then(|| debase_prompt(m, ctx, c, 1)).transpose()?;
    let ordinary = Offer { confirm, enabled, tooltip: text(main)?, delayed: text(delayed)?, command: Command::Debase(1) };
    let shifted = if enabled && maximum > 1 {
        Some(Offer { command: Command::Debase(maximum), confirm: Some(debase_prompt(m, ctx, c, maximum)?), ..ordinary.clone() })
    } else {
        None
    };
    Ok(Some(Debasement { ordinary, shifted }))
}
#[derive(Clone, Copy)]
pub(super) enum Total {
    Income,
    RowExpense,
    Expenses,
    Balance,
}

// The page rounds total expenses before formatting. Individual rows, total
// income, and balance truncate the third decimal, and balance alone has an
// explicit positive sign.
pub(super) fn total_text(kind: Total, raw: i32) -> GResult<GameText> {
    let balance = matches!(kind, Total::Balance);
    let rounded_expense = matches!(kind, Total::Expenses);
    let expense = matches!(kind, Total::Expenses | Total::RowExpense);
    let compact = balance && raw.unsigned_abs() >= 1_000_000;
    let value = if compact {
        raw / 1000
    } else if rounded_expense {
        let n = raw.wrapping_add(raw.signum() * 5);
        n - n % 10
    } else {
        raw
    };
    let color = if value == 0 {
        b'Y'
    } else if (value > 0) != expense {
        b'G'
    } else {
        b'R'
    };
    let sign = if value < 0 {
        "-"
    } else if balance {
        "+"
    } else {
        ""
    };
    let n = value.unsigned_abs();
    let suffix = if compact { "k" } else { "" };
    let digits = format!("{sign}{}.{:02}{suffix}", n / 1000, n / 10 % 100);
    text([&[0xa7, color][..], digits.as_bytes(), b"\xa7!"].concat())
}
fn money(value: i64) -> GResult<GameText> {
    text(format!("{:.2}", value as f64 / 1000.))
}
fn war_exhaustion_text(raw: i32, max_we: i32) -> GResult<GameText> {
    if raw > 9_000 {
        text(format!("{}/{max_we}", raw.wrapping_add(raw.signum() * 500) / 1000))
    } else {
        text(format!("{:.1}/{max_we}", f64::from(raw) / 1000.))
    }
}

pub(super) fn loan_id(m: &Memory, l: NativeLoan) -> GResult<LoanId> {
    Ok(LoanId { id: m.u32(l.addr() + loans::ID)?, kind: m.u32(l.addr() + loans::ID_TYPE)? })
}
fn loan(m: &Memory, l: NativeLoan, cash: i64) -> GResult<Loan> {
    let id = loan_id(m, l)?;
    let lender = l.lender(m)?;
    let lender = if lender.normal() { text(lender.letters())? } else { loc(m, "BANK")? };
    let price = loans::price(m, l)?;
    let amount = text(format!("{} ({:.2}%)", l.amount(m)?, f64::from(l.interest(m)?) / 1000.))?;
    let expiry = crate::domain::date_text(m, l.due(m)?)?;
    let tooltip = if cash >= price {
        loc(m, "CV_ECONOMY_LOAN_REPAY_DESC")?
    } else {
        localized(m, c"CV_ECONOMY_LOAN_REPAY_CANT_AFFORD_DESC", [(c"VAL", Fixed(price as i32))])?
    };
    Ok(Loan {
        id,
        lender,
        amount,
        expiry,
        pay: Offer { confirm: None, enabled: cash >= price, tooltip, delayed: GameText::empty(), command: Command::Repay(id) },
    })
}
fn sum_at(items: &[i32], indices: &[usize]) -> i32 {
    indices.iter().fold(0i32, |n, &i| n.wrapping_add(items[i]))
}
fn live_trade_income(m: &Memory, ctx: &World, c: Country, sources: &mut ledger::Sources) -> GResult<()> {
    let nodes = m.ptr(ctx.world.addr() + trade_nodes::NODES)?;
    let count = eu4_harmony_core_native::containers::bounded(m.i32(ctx.world.addr() + trade_nodes::NODE_COUNT)?.max(0), 1024)?;
    let tag = c.tag(m)?.0 as usize;
    for idx in 1..count {
        let node = nodes + idx * trade_nodes::NODE_SIZE;
        sources.spoils(m, node, tag)?;
        if COLLECTS_IN_NODE.target().call(m, [node, tag])? & 255 != 0 {
            let mut money = 0i32;
            NODE_COUNTRY_MONEY.target().call(m, [node, std::ptr::from_mut(&mut money) as usize, tag])?;
            sources.trade(node, money);
        }
    }
    Ok(())
}
fn monthly_from_annual(annual: i32) -> i32 {
    ((i64::from(annual) * 1000) / 12_000) as i32
}
fn live_province_incomes(m: &Memory, ctx: &World, c: Country, sources: &mut ledger::Sources) -> GResult<()> {
    let map = crate::province_array(m, ctx.world)?;
    let tag = c.tag(m)?;
    sources.flat_tax = monthly_from_annual(country_modifier_raw(m, c, TAX_INCOME_MODIFIER)?);
    let owned = c.owned(m)?;
    let owned_count = eu4_harmony_core_native::containers::bounded(c.owned_count(m)?, crate::MAX_PROVINCES)?;
    let zero = 0i32;
    let zero_ptr = std::ptr::from_ref(&zero) as usize;
    for i in 0..owned_count {
        if let Some(p) = map.get(m.u32(owned + 4 * i)? as usize) {
            if p.controller(m)? == tag {
                let mut annual = 0i32;
                PROVINCE_TAX_INCOME.target().call(m, [p.addr(), std::ptr::from_mut(&mut annual) as usize, 0, 0, zero_ptr, zero_ptr])?;
                sources.tax(p, monthly_from_annual(annual));
            }
        }
    }
    let mut node = m.ptr(c.addr() + CONTROLLED_PROVINCES)?;
    let mut seen = 0usize;
    while node != 0 {
        if seen >= crate::MAX_PROVINCES {
            return Err("controlled province list exceeded maximum provinces".to_string().into());
        }
        seen += 1;
        let id = m.i32(node + list::ITEM)?;
        if id > 0 {
            if let Some(p) = map.get(id as usize) {
                let good = PROVINCE_TRADE_GOOD.target().call(m, [p.addr()])?;
                let is_gold = good != 0 && TRADE_GOOD_IS_GOLD.target().call(m, [good])? & 255 != 0;
                let mut annual = 0i32;
                PROVINCE_PROD_INCOME.target().call(m, [p.addr(), std::ptr::from_mut(&mut annual) as usize, 0, 0])?;
                sources.production(m, p, monthly_from_annual(annual), is_gold)?;
            }
        }
        node = m.ptr(node + list::NEXT)?;
    }
    Ok(())
}
fn country_modifier_raw(m: &Memory, c: Country, index: usize) -> GResult<i32> {
    let mods = COUNTRY_MODIFIERS.target().call(m, [c.addr() + Country::MODIFIERS])?;
    let mut val = 0i32;
    MODIFIER_VALUE.target().call(m, [mods + CountryCachedData::MODIFIERS, std::ptr::from_mut(&mut val) as usize, index])?;
    Ok(val)
}
fn country_modifier_percent(m: &Memory, c: Country, index: usize) -> GResult<i32> {
    Ok(country_modifier_raw(m, c, index)?.wrapping_mul(100))
}
fn dlc_active(m: &Memory, rva: usize) -> GResult<bool> {
    Ok(DLC_ACTIVE.target().call(m, [m.at(rva)])? & 255 != 0)
}
fn components(m: &Memory, ctx: &World, c: Country, settings: EconomySliders) -> GResult<Components> {
    let mut income = [0i32; 17];
    INCOME.target().call(m, [c.addr(), income.as_mut_ptr() as usize])?;
    let mut sources = ledger::Sources::default();
    live_province_incomes(m, ctx, c, &mut sources)?;
    live_trade_income(m, ctx, c, &mut sources)?;
    sources.apply_income(&mut income);
    income[8] = country_modifier_percent(m, c, GLOBAL_TARIFFS_MODIFIER)?;
    let vassal_rate = country_modifier_percent(m, c, VASSAL_INCOME_MODIFIER)?;
    let condottieri = dlc_active(m, DLC_CONDOTTIERI)?;
    let knowledge_sharing = dlc_active(m, research::INNOVATION_ACTIVE)?;
    let mut expenses = [0i32; 21];
    // The simulation expense hook skips the idler for both authorized pricing and fallback.
    EXPENSES.call(m, [c.addr(), expenses.as_mut_ptr() as usize])?;
    let prices = calculate_maintenance_prices(m, c, settings.maintenance())?;
    expenses[1] = prices.colonies;
    expenses[2] = prices.missionaries;
    expenses[4] = prices.armies;
    expenses[5] = prices.fleets;
    let factor = settings.corruption.raw();
    ROOT_OUT.call(m, [c.addr(), std::ptr::from_mut(&mut expenses[16]) as usize, std::ptr::from_ref(&factor) as usize])?;
    sources.transfers(m, ctx, c, condottieri, knowledge_sharing)?;
    Ok(Components { income, expenses, vassal_rate, condottieri, knowledge_sharing, sources })
}
pub(super) struct Components {
    pub(super) income: [i32; 17],
    pub(super) expenses: [i32; 21],
    pub(super) vassal_rate: i32,
    pub(super) condottieri: bool,
    pub(super) knowledge_sharing: bool,
    pub(super) sources: ledger::Sources,
}
impl Components {
    fn income_rows(&self) -> Vec<(&'static str, i32)> {
        let i = &self.income;
        let mut rows = vec![
            ("INCOMETAX", i[0]),
            ("INCOMEPROD", i[2]),
            ("INCOMETRADE", i[4]),
            ("INCOMEGOLD", i[6]),
            ("INCOMETARRIFFS", i[7]),
            ("INCOMEVASSAL", i[9]),
            ("INCOMEHARBORFEES", i[10]),
            ("WARSUBSIDIES_ECOVIEW", i[11]),
            ("SPOILS_OF_WAR_ECOVIEW", i[12]),
            ("WAR_REPARATIONS_ECOVIEW", i[13]),
        ];
        if self.condottieri {
            rows.push(("CONDOTTIERI", i[15]));
        }
        if self.knowledge_sharing {
            rows.push(("KNOWLEDGE_SHARING_ECOVIEW", i[16]));
        }
        rows
    }
    fn expense_rows(&self) -> [(&'static str, i32); 10] {
        let e = &self.expenses;
        [
            ("EXPENSECOURT", e[0]),
            ("EXPENSE_STATE_MAINTENANCE", e[17]),
            ("EXPENSEINTEREST", e[6]),
            ("EXPENSEDIPLOMATIC", sum_at(e, &[7, 8, 9, 10, 11, 12, 13, 14, 15, 18, 19, 20])),
            ("EXPENSEFORTM", e[3]),
            ("COLONIESMAINTENANCE", e[1]),
            ("MISSIONARIESMAINTENANCE", e[2]),
            ("EXPENSE_CORRUPTION", e[16]),
            ("ARMYMAINTENANCE", e[4]),
            ("FLEETMAINTENANCE", e[5]),
        ]
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hovers {
    pub incomes_total: Tip,
    pub expenses_total: Tip,
    pub balance: Tip,
    pub war_exhaustion: Tip,
    pub development_base: Tip,
    pub inflation_info: Tip,
    pub inflation_dev_icon: Tip,
    pub inflation_linechart: Tip,
}

impl Hovers {
    pub(super) fn bytes(&self) -> usize {
        self.incomes_total.bytes()
            + self.expenses_total.bytes()
            + self.balance.bytes()
            + self.war_exhaustion.bytes()
            + self.development_base.bytes()
            + self.inflation_info.bytes()
            + self.inflation_dev_icon.bytes()
            + self.inflation_linechart.bytes()
    }
}

fn development_info(m: &Memory, ctx: &World, c: Country) -> GResult<Tip> {
    let map = crate::province_array(m, ctx.world)?;
    let owned = c.owned(m)?;
    let count = eu4_harmony_core_native::containers::bounded(c.owned_count(m)?, crate::MAX_PROVINCES)?;
    let mut tax = 0i64;
    let mut production = 0i64;
    let mut manpower = 0i64;
    for i in 0..count {
        if let Some(p) = map.get(m.u32(owned + 4 * i)? as usize) {
            let d = crate::domain::development(m, p)?;
            tax += i64::from(d.tax);
            production += i64::from(d.production);
            manpower += i64::from(d.manpower);
        }
    }
    let main = localized(
        m,
        c"CV_DEV_TOTAL_INFO",
        [
            (c"DEV", Text(&economy::decimal(m, (tax + production + manpower) as i32, 0)?)),
            (c"PROVS", Integer(count as i32)),
            (c"HOME", Integer(m.i32(c.addr() + HOME_CORES)?)),
            (c"TAX", Text(&economy::decimal(m, tax as i32, 0)?)),
            (c"PRODUCTION", Text(&economy::decimal(m, production as i32, 0)?)),
            (c"MANPOWER", Text(&economy::decimal(m, manpower as i32, 0)?)),
            (c"AVERAGEAUTONOMY", Fixed(m.i32(c.addr() + AUTONOMY)? / 100)),
            (c"AVERAGEHOMEAUTONOMY", Fixed(m.i32(c.addr() + HOME_AUTONOMY)? / 100)),
        ],
    )?;
    let group = CULTURE_GROUP.target().call(m, [c.addr()])?;
    let delayed = if group != 0 && m.call(m.vslot(group, GROUP_VALID)?, &[group])? & 255 != 0 && (!dlc_active(m, DLC_RANK)? || m.i32(m.at(UNION_RANK))? < 0) {
        localized(
            m,
            c"CULTURAL_UNION_EXPLAIN2",
            [(c"NAME", Text(&game_string::read(m, group + GROUP_NAME)?)), (c"DEV", Integer(m.i32(m.at(UNION_DEVELOPMENT))?))],
        )?
    } else {
        GameText::empty()
    };
    Ok(Tip::new(main, delayed))
}

fn exhaustion_info(m: &Memory, c: Country, value: i32, max: i32) -> GResult<Tip> {
    let title = if value <= 0 {
        loc(m, "CV_WAREX_NONE")?
    } else {
        format_text(m, c"CV_WAREX_PROGRESS", &[(c"WE", &economy::decimal(m, value, 1)?), (c"MAX", max.to_string().as_bytes())])?
    };
    let modifier = crate::modifiers::of_country(m, c.addr())? + eu4_harmony_core_native::objects::CountryModifiers::WAR_EXHAUSTION;
    let effects = describe(m, modifier, Tag(RouteOptions::NO_TAG))?;
    Ok(text([title.as_bytes(), b"\n", &effects].concat())?.into())
}

#[derive(Default)]
struct InflationRange {
    min: i32,
    max: i32,
    average: i32,
}

fn inflation_range(samples: &[i32]) -> InflationRange {
    // The page initializes both bounds to zero and only plots a series with at least two points.
    let mut range = InflationRange::default();
    if samples.len() > 1 {
        let mut sum = 0i32;
        for &raw in samples {
            sum = sum.wrapping_add(raw);
            range.min = range.min.min(raw);
            range.max = range.max.max(raw);
        }
        range.average = sum / samples.len() as i32;
    }
    range
}

fn chart_info(m: &Memory, inflation: i32, history: &[i32]) -> GResult<Tip> {
    let main = format_text(m, c"CV_CURRENT_INFLATION", &[(c"VAL", &economy::decimal(m, inflation, 1)?)])?;
    let range = inflation_range(history);
    let mut delayed = Vec::new();
    for (key, raw) in [(c"CV_AVARAGE_INFLATION", range.average), (c"CV_MAX_INFLATION", range.max), (c"CV_MIN_INFLATION", range.min)] {
        delayed.extend_from_slice(format_text(m, key, &[(c"TIME", b"36"), (c"VAL", &economy::decimal(m, raw, 1)?)])?.as_bytes());
        delayed.push(b'\n');
    }
    Ok(Tip::new(main, text(delayed)?))
}

pub(super) fn capture(m: &Memory, ctx: &World, c: Country, actor: Tag, preview: Option<Preview>) -> GResult<Budget> {
    let base = MaintenanceSettings::of_country(m, c)?;
    let settings = EconomySliders {
        colonies: base.colonies,
        missionaries: base.missionaries,
        armies: base.armies,
        fleets: base.fleets,
        corruption: Permille::new(m.i32(c.addr() + CORRUPTION)?),
    };
    let priced = preview.map_or(settings, |v| EconomySliders {
        colonies: Permille::new(v.colonies),
        missionaries: Permille::new(v.missionaries),
        armies: Permille::new(v.armies),
        fleets: Permille::new(v.fleets),
        corruption: Permille::new(v.corruption),
    });
    let parts = components(m, ctx, c, priced)?;
    let income = parts.income_rows();
    let expenses = parts.expense_rows();
    let total = |rows: &[(&str, i32)]| rows.iter().map(|r| i64::from(r.1)).sum::<i64>();
    let inc = total(&income);
    let exp = total(&expenses);
    let cash = i64::from(c.treasury(m)?);
    let outstanding = loans::loans_of(m, c)?;
    let repay = loans::repay(m, c, &outstanding)?;
    let repay_all = loans::repay_all(m, c, outstanding.len())?;
    let loans = outstanding.into_iter().map(|l| loan(m, l, cash)).collect::<GResult<Vec<_>>>()?;
    let size = economy::loan_amount(m, c)?;
    let limit = m.i32(m.at(MAX_CORRUPTION))?;
    let blocked = economy::ruin_blocked(m, ctx, c)?;
    let take = loans::take(m, c, size, limit, blocked)?;
    let debase = debase(m, c, ctx, limit, blocked)?;
    let title = loc(m, "DOMESTIC_GO_BANKRUPT")?;
    let (can, why) = game_string::written(m, |out| {
        if !title.is_empty() {
            game_string::append_checked(m, out, title.as_bytes())?;
            if !title.as_bytes().ends_with(b"\n") {
                game_string::append_checked(m, out, b"\n")?;
            }
        }
        economy::MAY_GO_BANKRUPT.call(m, [c.addr(), out])
    })?;
    let enabled = can & 255 != 0;
    let confirm = enabled.then(|| bankruptcy_prompt(m)).transpose()?;
    let bankrupt = Offer { confirm, enabled, tooltip: text(why)?, delayed: GameText::empty(), command: Command::Bankruptcy };
    let reduce = economy::reduce_inflation(m, c, actor)?;
    let rows = |items: &[(&str, i32)], positive_is_good: bool| {
        items.iter().map(|&item| ledger::amount(m, ctx, c, item, positive_is_good, &parts, priced)).collect::<GResult<Vec<_>>>()
    };
    let autonomy = text(format!("{:.1}%", f64::from(m.i32(c.addr() + AUTONOMY)?) / 1000.))?;
    let source = c.addr() + HISTORY;
    let start = m.ptr(source)?;
    let count = eu4_harmony_core_native::containers::span(start, m.ptr(source + 8)?, 4, 65536)?;
    let inflation_history =
        if count == 0 { Vec::new() } else { m.bytes(start, count * 4)?.chunks_exact(4).map(|s| i32::from_le_bytes(s.try_into().unwrap())).collect() };
    let mut rate = 0i32;
    let (main, delayed) = with_tooltip_aggregate(m, |out| {
        MONTHLY_INFLATION.target().call(m, [c.addr(), &raw mut rate as usize, out])?;
        Ok(())
    })?;
    let current = c.inflation(m)?;
    let inflation = text(format!("{:.2}%", f64::from(current) / 1000.))?;
    let info =
        if current > 0 { text(game_string::written(m, |out| INFLATION_TEXT.target().call(m, [c.addr(), out]))?.1)? } else { loc(m, "NO_INFLATION_ATM")? };
    let max_we = m.i32(m.at(MAX_WAR_EXHAUSTION))?;
    let war = c.war_exhaustion(m)?;
    let expense = exp as i32;
    let (_, rounded) = game_string::written(m, |out| EXPENSE_TEXT.target().call(m, [out, &raw const expense as usize]))?;
    let hovers = Hovers {
        incomes_total: format_text(m, c"CV_INCOMES_TOTAL_DESC", &[(c"VAL", &economy::decimal(m, inc as i32, 2)?)])?.into(),
        expenses_total: format_text(m, c"CV_EXPENSES_TOTAL_DESC", &[(c"VAL", &rounded)])?.into(),
        balance: loc(m, "CV_BALANCE_DESC")?.into(),
        war_exhaustion: exhaustion_info(m, c, war, max_we)?,
        development_base: development_info(m, ctx, c)?,
        inflation_info: Tip::new(info, loc(m, "INFLATION_DESC")?),
        inflation_dev_icon: Tip::new(text(main)?, text(delayed)?),
        inflation_linechart: chart_info(m, current, &inflation_history)?,
    };
    let taxes = crate::economy::evaluate_war_taxes(m, ctx, None)?;
    Ok(Budget {
        war_taxes: WarTaxes {
            raised: taxes.state.raised,
            // The button stays enabled even when the viewer cannot send a change.
            eligible: taxes.state.eligible && taxes.state.is_normal_country && ctx.player.acting() == Some(taxes.state.actor),
            tip: Tip::new(taxes.tooltip.main, taxes.tooltip.delayed),
        },
        debase,
        repay,
        repay_title: loans::repay_title(m, c)?,
        hovers,
        autonomy,
        income: rows(&income, true)?,
        expenses: rows(&expenses, false)?,
        income_total: total_text(Total::Income, inc as i32)?,
        expense_total: total_text(Total::Expenses, exp as i32)?,
        balance: total_text(Total::Balance, (inc - exp) as i32)?,
        war_exhaustion: war_exhaustion_text(war, max_we)?,
        treasury: money(cash)?,
        loan_size: localized(m, c"TAKE_LOAN_SUM", [(c"SUM", Integer(size))])?,
        inflation_history,
        inflation_trend: trend(rate),
        inflation,
        development: text(format!("{}", m.i32(c.addr() + DEVELOPMENT)? / 1000))?,
        mercantilism: text(format!("{:.1}%", f64::from(c.mercantilism(m)?) / 1000.))?,
        take,
        reduce,
        bankrupt,
        repay_all,
        loans,
    })
}

fn trend(monthly: i32) -> i32 {
    match monthly.saturating_mul(12) {
        ..=-1001 => 1,
        -1000..=-1 => 2,
        0 => 3,
        1..=1000 => 4,
        _ => 5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_rights_of_man_skips_debasement_offers_and_rejects_stale_commands() {
        extern "C" fn active(flag: &u8) -> usize {
            0x100 | usize::from(*flag)
        }
        let (image, _holder, world, _) = crate::economy::setup_pricing_world();
        image.function(DLC_ACTIVE.target().rva(), active as *const ()).i32(RIGHTS, 0);
        let m = image.memory();
        let c = world.countries.get(m, 1).unwrap().unwrap();
        assert_eq!(debase(m, c, &world, 0, false).unwrap(), None);
        assert!(!may_debase(m, &world, c, 1).unwrap());
        assert!(!may_debase(m, &world, c, 5).unwrap());
        image.i32(RIGHTS, 1);
        assert!(dlc_active(m, RIGHTS).unwrap());
    }

    #[test]
    fn totals_keep_native_colors_signs_and_decimal_rules() {
        for (kind, raw, want) in [
            (Total::Income, 12999, b"\xa7G12.99\xa7!".as_slice()),
            (Total::RowExpense, 12999, b"\xa7R12.99\xa7!"),
            (Total::RowExpense, 4, b"\xa7R0.00\xa7!"),
            (Total::RowExpense, 0, b"\xa7Y0.00\xa7!"),
            (Total::Expenses, 12995, b"\xa7R13.00\xa7!"),
            (Total::Expenses, 4, b"\xa7Y0.00\xa7!"),
            (Total::Balance, 0, b"\xa7Y+0.00\xa7!"),
            (Total::Balance, -12999, b"\xa7R-12.99\xa7!"),
            (Total::Balance, 1_001_999, b"\xa7G+1.00k\xa7!"),
        ] {
            assert_eq!(total_text(kind, raw).unwrap().as_bytes(), want);
        }
        assert_eq!(war_exhaustion_text(0, 20).unwrap().as_bytes(), b"0.0/20");
        assert_eq!(war_exhaustion_text(9_600, 20).unwrap().as_bytes(), b"10/20");
    }
    #[test]
    fn chart_bounds_include_zero_and_need_two_samples() {
        let one = inflation_range(&[9200]);
        assert_eq!((one.min, one.average, one.max), (0, 0, 0));
        let range = inflation_range(&[1201, 2100]);
        assert_eq!((range.min, range.average, range.max), (0, 1650, 2100));
    }
    #[test]
    fn trend_compares_annual_change_to_one_percentage_point() {
        assert_eq!([-84, -83, 0, 83, 84].map(trend), [1, 2, 3, 4, 5]);
    }

    #[test]
    fn each_economy_page_component_contributes_once_excluding_rates_and_siphon() {
        let mut parts =
            Components { income: [0; 17], expenses: [0; 21], vassal_rate: 0, condottieri: true, knowledge_sharing: true, sources: ledger::Sources::default() };
        for index in 0..parts.income.len() {
            parts.income[index] = 1;
            let total = parts.income_rows().iter().map(|r| r.1).sum::<i32>();
            assert_eq!(total, i32::from(![1, 3, 5, 8, 14].contains(&index)));
            parts.income[index] = 0;
        }
        assert_eq!(parts.income_rows().iter().rev().take(2).map(|r| r.0).collect::<Vec<_>>(), vec!["KNOWLEDGE_SHARING_ECOVIEW", "CONDOTTIERI"]);
        for index in 0..parts.expenses.len() {
            parts.expenses[index] = 1;
            assert_eq!(parts.expense_rows().iter().map(|r| r.1).sum::<i32>(), 1);
            parts.expenses[index] = 0;
        }
    }
    #[test]
    fn maintenance_rows_follow_layout_order_instead_of_country_memory_order() {
        let parts = Components {
            income: [0; 17],
            expenses: std::array::from_fn(|i| i as i32),
            vassal_rate: 0,
            condottieri: true,
            knowledge_sharing: true,
            sources: ledger::Sources::default(),
        };
        assert_eq!(&parts.expense_rows().map(|row| row.1)[5..], &[1, 2, 16, 4, 5]);
    }
}
