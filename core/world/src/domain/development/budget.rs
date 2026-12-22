use super::*;
use crate::{
    domain::CheckedCall,
    economy::{calculate_maintenance_prices, MaintenanceSettings, Permille},
};
use eu4_harmony_core_native::{objects::Loan as NativeLoan, points::GameFunction};

// The top bar already registers the income function itself.
static INCOME: CheckedCall<2> = CheckedCall::direct(0x3337e4, "e8 97 6a 03 00", "Monthly income components in the cash tooltip");
static MONTHLY_INFLATION: CheckedCall<3> = CheckedCall::direct(0xec074e, "e8 cd 9e 47 ff", "Monthly inflation and its sources");
const HISTORY: usize = 0xf8;
const CAN_DEBASE: GameFunction<1> = GameFunction::at(0x33e360);
const MAX_DEBASE: GameFunction<1> = GameFunction::at(0x3f6e60);
const DEBASE_CORRUPTION: usize = 0x233dabc;
const EXPENSES: GameFunction<2> = GameFunction::at(0x36a540);
const ROOT_OUT: GameFunction<3> = GameFunction::at(0x3ed850);
const CORRUPTION: usize = 0xed4;
const WAR_EXHAUSTION: usize = 0xd10;
const AUTONOMY: usize = 0x2038;
const HOME_AUTONOMY: usize = 0x2040;
const HOME_CORES: usize = 0x200c;
const DEVELOPMENT: usize = 0xe1c;

pub(super) fn points() -> Vec<Point> {
    vec![
        INCOME.point(),
        MONTHLY_INFLATION.point(),
        Point::keep(0xeb0fc0usize, "48 8d 81 f8 00 00 00 c3", "Country inflation history").uses(&[HISTORY]),
        Point::keep(0xc9830usize, "48 8b 41 08 48 2b 01 48 c1 f8 02 c3", "Number of inflation samples"),
        Point::keep(CAN_DEBASE, "8b 05 1a f9 ff 01 2b 81 9c 10 00 00", "Check currency debasement"),
        Point::keep(MAX_DEBASE, "8b 05 ea 72 f4 01 45 33 c0 2b 81 d0 0e 00 00", "Maximum consecutive debasements"),
        Point::keep(0xec2575usize, "8b 0d 41 b5 47 01", "Corruption per debasement").uses(&[DEBASE_CORRUPTION]),
        Point::keep(0xec3141usize, "49 63 8d 40 20 00 00", "Average autonomy in state cores").uses(&[HOME_AUTONOMY]),
        Point::keep(0xec3199usize, "49 63 95 38 20 00 00", "Average autonomy of owned provinces").uses(&[AUTONOMY]),
        Point::keep(0xec3246usize, "41 8b 8d 0c 20 00 00", "Number of state cores").uses(&[HOME_CORES]),
        Point::keep(0xec2f39usize, "41 8b 9d 10 0d 00 00", "War exhaustion in the economy hover").uses(&[WAR_EXHAUSTION]),
        Point::keep(EXPENSES, "48 89 5c 24 18 48 89 6c 24 20 56 57 41 56 48 81 ec 80 00 00 00", "Monthly expense components"),
        Point::keep(ROOT_OUT, "48 89 5c 24 18 48 89 6c 24 20 56 57 41 56 48 83 ec 30", "Root out corruption price"),
        Point::keep(0x2c621dusize, "8b 86 d4 0e 00 00", "Country corruption spending").uses(&[CORRUPTION]),
        Point::keep(0xec052ausize, "49 8d 95 1c 0e 00 00", "Development on the economy page").uses(&[DEVELOPMENT]),
    ]
}

pub(super) fn may_debase(m: &Memory, c: Country, n: i32) -> GResult<bool> {
    Ok(n > 0
        && CAN_DEBASE.call(m, [c.addr()])? & 255 != 0
        && economy::RUIN_BLOCKED.call(m, [c.addr()])? & 255 == 0
        && n <= MAX_DEBASE.call(m, [c.addr()])? as i32)
}
fn debase(m: &Memory, c: Country, n: i32) -> GResult<Offer> {
    let amount = m.i32(c.addr() + economy::ESTIMATED_LOAN)?.wrapping_mul(6) / 1000;
    let corruption = f64::from(m.i32(m.at(DEBASE_CORRUPTION))?) * f64::from(n) / 1000.;
    let description = format_text(
        m,
        c"CV_DEBASE_CURRENCY_CONFIRM_TEXT",
        &[(c"VAL", amount.saturating_mul(n).to_string().as_bytes()), (c"CORRUPTION", format!("{corruption:.2}").as_bytes())],
    )?;
    let tooltip = lines(&[&loc(m, "CV_DEBASE_CURRENCY")?, &description])?;
    Ok(Offer { enabled: may_debase(m, c, n)?, tooltip, command: Command::Debase(n) })
}
#[derive(Clone, Copy)]
enum Total {
    Income,
    Expenses,
    Balance,
}

// The page rounds expenses before formatting. Income and balance truncate
// the third decimal, and the balance alone has an explicit positive sign.
fn total_text(kind: Total, raw: i32) -> GResult<GameText> {
    let balance = matches!(kind, Total::Balance);
    let expense = matches!(kind, Total::Expenses);
    let compact = balance && raw.unsigned_abs() >= 1_000_000;
    let value = if compact {
        raw / 1000
    } else if expense {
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
fn amount(m: &Memory, key: &str, raw: i32, income: &[i32; 17]) -> GResult<Amount> {
    let name = loc(m, key)?;
    let value = money(raw.into())?;
    let rate = match key {
        "INCOMETAX" => Some(("CV_INCOME_TAXCHANGE", income[1])),
        "INCOMEPROD" => Some(("PRODUCTION_EFFICIENCY", income[3])),
        "INCOMETRADE" => Some(("TRADE_EFFICIENCY", income[5])),
        "INCOMETARRIFFS" => Some(("TARRIFFS_EFFICIENCY", income[8])),
        _ => None,
    };
    let extra = match key {
        "EXPENSE_STATE_MAINTENANCE" => "ECONOMY_STATE_MAINTENANCE_DRO",
        _ if raw != 0 => "",
        "INCOMEGOLD" => "NO_GOLD_PRODUCING_PROVINCES",
        "INCOMEHARBORFEES" => "NO_INCOMEHARBORFLEET_D",
        "WARSUBSIDIES_ECOVIEW" => "NO_SUBSIDES",
        "SPOILS_OF_WAR_ECOVIEW" => "NO_SPOILS",
        "WAR_REPARATIONS_ECOVIEW" => "NO_WAR_REPARATIONS",
        "KNOWLEDGE_SHARING_ECOVIEW" => "NO_KNOWLEDGE_SHARING",
        "CONDOTTIERI" => "NO_CONDOTTIERI",
        "EXPENSECOURT" => "ECONOMY_ADVISOR_NO_COST",
        "EXPENSEINTEREST" => "ECONOMY_NO_LOANS",
        _ => "",
    };
    let mut secondary = GameText::empty();
    let mut explanation = GameText::empty();
    if let Some((label, percent)) = rate {
        secondary = text(format!("{:.1}%", f64::from(percent) / 1000.))?;
        explanation = loc(m, label)?;
    } else if !extra.is_empty() {
        explanation = loc(m, extra)?;
    }
    let tooltip = lines(&[&name, &value, &explanation, &secondary])?;
    Ok(Amount { tooltip, name, value, secondary })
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
        lines(&[&loc(m, "CV_REPAY_LOAN")?, &money(price)?])?
    } else {
        format_text(m, c"CV_ECONOMY_LOAN_REPAY_CANT_AFFORD_DESC", &[(c"VAL", money(price)?.as_bytes())])?
    };
    Ok(Loan { id, lender, amount, expiry, pay: Offer { enabled: cash >= price, tooltip, command: Command::Repay(id) } })
}
fn sum_at(items: &[i32], indices: &[usize]) -> i32 {
    indices.iter().fold(0i32, |n, &i| n.wrapping_add(items[i]))
}
fn components(m: &Memory, c: Country, settings: EconomySliders) -> GResult<Components> {
    let mut income = [0i32; 17];
    INCOME.target().call(m, [c.addr(), income.as_mut_ptr() as usize])?;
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
    Ok(Components { income, expenses })
}
struct Components {
    income: [i32; 17],
    expenses: [i32; 21],
}
impl Components {
    fn income_rows(&self) -> [(&'static str, i32); 13] {
        let i = &self.income;
        [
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
            ("KNOWLEDGE_SHARING_ECOVIEW", i[16]),
            ("CONDOTTIERI", i[15]),
            ("SIPHON_INCOME", i[14]),
        ]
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
fn development_info(m: &Memory, ctx: &World, c: Country, autonomy: &GameText) -> GResult<GameText> {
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
    let home = m.i32(c.addr() + HOME_CORES)?;
    let home_autonomy = m.i32(c.addr() + HOME_AUTONOMY)?;
    format_text(
        m,
        c"CV_DEV_TOTAL_INFO",
        &[
            (c"DEV", ((tax + production + manpower) / 1000).to_string().as_bytes()),
            (c"TAX", (tax / 1000).to_string().as_bytes()),
            (c"PRODUCTION", (production / 1000).to_string().as_bytes()),
            (c"MANPOWER", (manpower / 1000).to_string().as_bytes()),
            (c"PROVS", count.to_string().as_bytes()),
            (c"HOME", home.to_string().as_bytes()),
            (c"AVERAGEAUTONOMY", autonomy.as_bytes()),
            (c"AVERAGEHOMEAUTONOMY", format!("{:.1}%", f64::from(home_autonomy) / 1000.).as_bytes()),
        ],
    )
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
    let parts = components(m, c, priced)?;
    let income = parts.income_rows();
    let expenses = parts.expense_rows();
    let total = |rows: &[(&str, i32)]| rows.iter().map(|r| i64::from(r.1)).sum::<i64>();
    let inc = total(&income);
    let exp = total(&expenses);
    let cash = i64::from(c.treasury(m)?);
    let loans = loans::loans_of(m, c)?.into_iter().map(|l| loan(m, l, cash)).collect::<GResult<Vec<_>>>()?;
    let (can, why) = game_string::written(m, |out| economy::MAY_TAKE_LOAN.call(m, [c.addr(), out]))?;
    let size = text(economy::loan_amount(m, c)?.to_string())?;
    let blocked = economy::RUIN_BLOCKED.call(m, [c.addr()])? & 255 != 0;
    let tooltip = if can & 255 == 0 {
        lines(&[&loc(m, "NO_MORE_BANKLOANS")?, &text(why)?])?
    } else if blocked {
        let until = crate::domain::date_text(m, m.i32(c.addr() + economy::RUIN_BLOCKED_UNTIL)?)?;
        format_text(m, c"NO_NATION_RUINING_LOANS", &[(c"DATE", until.as_bytes()), (c"OPTION", loc(m, "FE_BLOCK_NATION_RUINING")?.as_bytes())])?
    } else {
        format_text(m, c"TAKE_BANK_LOAN", &[(c"AMOUNT", size.as_bytes())])?
    };
    let take = Offer { enabled: can & 255 != 0 && !blocked, tooltip, command: Command::TakeLoan };
    let (can, why) = game_string::written(m, |out| economy::MAY_GO_BANKRUPT.call(m, [c.addr(), out]))?;
    let bankrupt = Offer { enabled: can & 255 != 0, tooltip: lines(&[&loc(m, "DOMESTIC_GO_BANKRUPT")?, &text(why)?])?, command: Command::Bankruptcy };
    let cost = power::cost(m, actor, power::REDUCE_INFLATION, PowerKind::Adm, 0)?;
    let reduce = Offer {
        enabled: economy::MAY_REDUCE_INFLATION.call(m, [c.addr(), 0])? & 255 != 0,
        tooltip: lines(&[&loc(m, "CV_COMBAT_INFLATION")?, &text(cost.to_string())?])?,
        command: Command::ReduceInflation,
    };
    let repay_all = Offer { enabled: loans.iter().any(|l| l.pay.enabled), tooltip: loc(m, "CV_ECONOMY_LOAN_REPAY_ALL_TITLE")?, command: Command::RepayAll };
    let rows = |items: &[(&str, i32)]| items.iter().map(|&(key, n)| amount(m, key, n, &parts.income)).collect::<GResult<Vec<_>>>();
    let autonomy = text(format!("{:.1}%", f64::from(m.i32(c.addr() + AUTONOMY)?) / 1000.))?;
    let source = c.addr() + HISTORY;
    let start = m.ptr(source)?;
    let count = eu4_harmony_core_native::containers::span(start, m.ptr(source + 8)?, 4, 65536)?;
    let inflation_history =
        if count == 0 { Vec::new() } else { m.bytes(start, count * 4)?.chunks_exact(4).map(|s| i32::from_le_bytes(s.try_into().unwrap())).collect() };
    let mut rate = 0i32;
    let (_, breakdown) = game_string::written(m, |out| MONTHLY_INFLATION.target().call(m, [c.addr(), std::ptr::from_mut(&mut rate) as usize, out]))?;
    let inflation = text(format!("{:.2}%", f64::from(c.inflation(m)?) / 1000.))?;
    Ok(Budget {
        debase: debase(m, c, 1)?,
        debase_all: debase(m, c, (MAX_DEBASE.call(m, [c.addr()])? as i32).max(1))?,
        development_info: development_info(m, ctx, c, &autonomy)?,
        autonomy,
        confirm: loc(m, "CONFIRM")?,
        income: rows(if income[12].1 == 0 { &income[..12] } else { &income })?,
        expenses: rows(&expenses)?,
        income_total: total_text(Total::Income, inc as i32)?,
        expense_total: total_text(Total::Expenses, exp as i32)?,
        balance: total_text(Total::Balance, (inc - exp) as i32)?,
        war_exhaustion: money(m.i32(c.addr() + WAR_EXHAUSTION)?.into())?,
        treasury: money(cash)?,
        loan_size: format_text(m, c"TAKE_LOAN_SUM", &[(c"SUM", size.as_bytes())])?,
        inflation_history,
        inflation_trend: trend(rate),
        inflation_tooltip: lines(&[&inflation, &text(breakdown)?])?,
        inflation,
        development: text(format!("{:.1}", f64::from(m.i32(c.addr() + DEVELOPMENT)?) / 1000.))?,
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
    fn totals_keep_native_colors_signs_and_decimal_rules() {
        for (kind, raw, want) in [
            (Total::Income, 12999, b"\xa7G12.99\xa7!".as_slice()),
            (Total::Expenses, 12995, b"\xa7R13.00\xa7!"),
            (Total::Expenses, 4, b"\xa7Y0.00\xa7!"),
            (Total::Balance, 0, b"\xa7Y+0.00\xa7!"),
            (Total::Balance, -12999, b"\xa7R-12.99\xa7!"),
            (Total::Balance, 1_001_999, b"\xa7G+1.00k\xa7!"),
        ] {
            assert_eq!(total_text(kind, raw).unwrap().as_bytes(), want);
        }
    }
    #[test]
    fn trend_compares_annual_change_to_one_percentage_point() {
        assert_eq!([-84, -83, 0, 83, 84].map(trend), [1, 2, 3, 4, 5]);
    }

    #[test]
    fn each_ledger_component_contributes_once_excluding_rates() {
        let mut parts = Components { income: [0; 17], expenses: [0; 21] };
        for index in 0..parts.income.len() {
            parts.income[index] = 1;
            let total = parts.income_rows().iter().map(|r| r.1).sum::<i32>();
            assert_eq!(total, i32::from(![1, 3, 5, 8].contains(&index)));
            parts.income[index] = 0;
        }
        for index in 0..parts.expenses.len() {
            parts.expenses[index] = 1;
            assert_eq!(parts.expense_rows().iter().map(|r| r.1).sum::<i32>(), 1);
            parts.expenses[index] = 0;
        }
    }
    #[test]
    fn maintenance_rows_follow_layout_order_instead_of_country_memory_order() {
        let parts = Components { income: [0; 17], expenses: std::array::from_fn(|i| i as i32) };
        assert_eq!(&parts.expense_rows().map(|row| row.1)[5..], &[1, 2, 16, 4, 5]);
    }
}
