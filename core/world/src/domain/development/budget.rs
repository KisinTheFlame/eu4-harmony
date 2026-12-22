use super::*;
use crate::{
    domain::CheckedCall,
    economy::{calculate_maintenance_prices, MaintenanceSettings, Permille},
};
use eu4_harmony_core_native::{
    objects::{list, world::trade_nodes, CountryCachedData, Loan as NativeLoan},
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
static TRADE_GOOD_IS_GOLD: CheckedCall<1> = CheckedCall::direct(0xeb9329, "e8 12 0a 1e ff", "Whether a trade good produces gold");
static PROVINCE_PROD_INCOME: CheckedCall<4> = CheckedCall::direct(0xeb934a, "e8 61 87 b5 ff", "Annual production or gold income of a province");
const HISTORY: usize = 0xf8;
const CAN_DEBASE: GameFunction<1> = GameFunction::at(0x33e360);
const MAX_DEBASE: GameFunction<1> = GameFunction::at(0x3f6e60);
const DEBASE_CORRUPTION: usize = 0x233dabc;
const EXPENSES: GameFunction<2> = GameFunction::at(0x36a540);
const ROOT_OUT: GameFunction<3> = GameFunction::at(0x3ed850);
const CORRUPTION: usize = 0xed4;
const WAR_EXHAUSTION: usize = 0xd10;
const MAX_WAR_EXHAUSTION: usize = 0x233db34;
const AUTONOMY: usize = 0x2038;
const HOME_AUTONOMY: usize = 0x2040;
const HOME_CORES: usize = 0x200c;
const DEVELOPMENT: usize = 0xe1c;
const CONTROLLED_PROVINCES: usize = 0x1348;
const DLC_CONDOTTIERI: usize = 0x233ff3c;
const TAX_INCOME_MODIFIER: usize = 0x18;
const GLOBAL_TARIFFS_MODIFIER: usize = 0x84;
const VASSAL_INCOME_MODIFIER: usize = 0xa7;

pub(super) fn points() -> Vec<Point> {
    vec![
        INCOME.point(),
        MONTHLY_INFLATION.point(),
        COLLECTS_IN_NODE.point(),
        NODE_COUNTRY_MONEY.point(),
        DLC_ACTIVE.point(),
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
    RowExpense,
    Expenses,
    Balance,
}

// The page rounds total expenses before formatting. Individual rows, total
// income, and balance truncate the third decimal, and balance alone has an
// explicit positive sign.
fn total_text(kind: Total, raw: i32) -> GResult<GameText> {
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
fn amount(m: &Memory, key: &str, raw: i32, positive_is_good: bool, income: &[i32; 17], vassal_rate: i32) -> GResult<Amount> {
    let name = loc(m, key)?;
    let slider_expense = matches!(key, "COLONIESMAINTENANCE" | "MISSIONARIESMAINTENANCE" | "EXPENSE_CORRUPTION" | "ARMYMAINTENANCE" | "FLEETMAINTENANCE");
    let kind = if positive_is_good {
        Total::Income
    } else if slider_expense {
        Total::Expenses
    } else {
        Total::RowExpense
    };
    let value = total_text(kind, raw)?;
    let rate = match key {
        "INCOMETAX" => Some(("CV_INCOME_TAXCHANGE", income[1])),
        "INCOMEPROD" => Some(("PRODUCTION_EFFICIENCY", income[3])),
        "INCOMETRADE" => Some(("TRADE_EFFICIENCY", income[5])),
        "INCOMETARRIFFS" => Some(("TARRIFFS_EFFICIENCY", income[8])),
        "INCOMEVASSAL" => Some(("INCOMEVASSALTAXEFF", vassal_rate)),
        _ => None,
    };
    let extra = match key {
        "EXPENSE_STATE_MAINTENANCE" => "ECONOMY_STATE_MAINTENANCE_DRO",
        _ if raw != 0 => "",
        "INCOMEGOLD" => "NO_GOLD_PRODUCING_PROVINCES",
        "INCOMETARRIFFS" => "SUBJECT_NO_COLONIES",
        "INCOMEVASSAL" => "SUBJECT_NO_VASSALS",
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
        secondary = text(format!("({:.1}%)", f64::from(percent) / 1000.))?;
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
fn live_trade_income(m: &Memory, ctx: &World, c: Country) -> GResult<i32> {
    let nodes = m.ptr(ctx.world.addr() + trade_nodes::NODES)?;
    let count = eu4_harmony_core_native::containers::bounded(m.i32(ctx.world.addr() + trade_nodes::NODE_COUNT)?.max(0), 1024)?;
    let tag = c.tag(m)?.0 as usize;
    let mut sum = 0i32;
    for idx in 1..count {
        let node = nodes + idx * trade_nodes::NODE_SIZE;
        if COLLECTS_IN_NODE.target().call(m, [node, tag])? & 255 != 0 {
            let mut money = 0i32;
            NODE_COUNTRY_MONEY.target().call(m, [node, std::ptr::from_mut(&mut money) as usize, tag])?;
            sum = sum.wrapping_add(money);
        }
    }
    Ok(sum)
}
fn monthly_from_annual(annual: i32) -> i32 {
    ((i64::from(annual) * 1000) / 12_000) as i32
}
fn live_province_incomes(m: &Memory, ctx: &World, c: Country) -> GResult<(i32, i32, i32)> {
    let map = crate::province_array(m, ctx.world)?;
    let tag = c.tag(m)?;
    let mut tax = monthly_from_annual(country_modifier_raw(m, c, TAX_INCOME_MODIFIER)?);
    let owned = c.owned(m)?;
    let owned_count = eu4_harmony_core_native::containers::bounded(c.owned_count(m)?, crate::MAX_PROVINCES)?;
    let zero = 0i32;
    let zero_ptr = std::ptr::from_ref(&zero) as usize;
    for i in 0..owned_count {
        if let Some(p) = map.get(m.u32(owned + 4 * i)? as usize) {
            if p.controller(m)? == tag {
                let mut annual = 0i32;
                PROVINCE_TAX_INCOME.target().call(m, [p.addr(), std::ptr::from_mut(&mut annual) as usize, 0, 0, zero_ptr, zero_ptr])?;
                tax = tax.wrapping_add(monthly_from_annual(annual));
            }
        }
    }
    let mut prod = 0i32;
    let mut gold = 0i32;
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
                let monthly = monthly_from_annual(annual);
                if is_gold {
                    gold = gold.wrapping_add(monthly);
                } else {
                    prod = prod.wrapping_add(monthly);
                }
            }
        }
        node = m.ptr(node + list::NEXT)?;
    }
    Ok((tax, prod, gold))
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
    let (tax, prod, gold) = live_province_incomes(m, ctx, c)?;
    income[0] = tax;
    income[2] = prod;
    income[4] = live_trade_income(m, ctx, c)?;
    income[6] = gold;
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
    Ok(Components { income, expenses, vassal_rate, condottieri, knowledge_sharing })
}
struct Components {
    income: [i32; 17],
    expenses: [i32; 21],
    vassal_rate: i32,
    condottieri: bool,
    knowledge_sharing: bool,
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

#[repr(C)]
struct NativeTooltip {
    main: [usize; game_string::OBJECT / size_of::<usize>()],
    delayed: [usize; game_string::OBJECT / size_of::<usize>()],
    flags: u32,
    position: [i32; 2],
}

fn inflation_breakdown(m: &Memory, c: Country) -> GResult<(i32, GameText, GameText)> {
    let mut rate = 0i32;
    let mut tooltip = NativeTooltip { main: game_string::empty(), delayed: game_string::empty(), flags: 0x0100_0001, position: [0, 0] };
    let at = std::ptr::from_mut(&mut tooltip) as usize;
    let main_at = std::ptr::from_mut(&mut tooltip.main) as usize;
    let delayed_at = std::ptr::from_mut(&mut tooltip.delayed) as usize;
    let result = MONTHLY_INFLATION
        .target()
        .call(m, [c.addr(), std::ptr::from_mut(&mut rate) as usize, at])
        .and_then(|_| Ok((game_string::read(m, main_at)?, game_string::read(m, delayed_at)?)));
    let destroy_main = game_string::destroy_checked(m, main_at);
    let destroy_delayed = game_string::destroy_checked(m, delayed_at);
    let (main, delayed) = result?;
    destroy_main?;
    destroy_delayed?;
    Ok((rate, text(main)?, text(delayed)?))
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
    let rows = |items: &[(&str, i32)], positive_is_good: bool| {
        items.iter().map(|&(key, n)| amount(m, key, n, positive_is_good, &parts.income, parts.vassal_rate)).collect::<GResult<Vec<_>>>()
    };
    let autonomy = text(format!("{:.1}%", f64::from(m.i32(c.addr() + AUTONOMY)?) / 1000.))?;
    let source = c.addr() + HISTORY;
    let start = m.ptr(source)?;
    let count = eu4_harmony_core_native::containers::span(start, m.ptr(source + 8)?, 4, 65536)?;
    let inflation_history =
        if count == 0 { Vec::new() } else { m.bytes(start, count * 4)?.chunks_exact(4).map(|s| i32::from_le_bytes(s.try_into().unwrap())).collect() };
    let (rate, breakdown_main, breakdown_delayed) = inflation_breakdown(m, c)?;
    let inflation = text(format!("{:.2}%", f64::from(c.inflation(m)?) / 1000.))?;
    let max_we = m.i32(m.at(MAX_WAR_EXHAUSTION))?;
    Ok(Budget {
        debase: debase(m, c, 1)?,
        debase_all: debase(m, c, (MAX_DEBASE.call(m, [c.addr()])? as i32).max(1))?,
        development_info: development_info(m, ctx, c, &autonomy)?,
        autonomy,
        confirm: loc(m, "CONFIRM")?,
        income: rows(&income, true)?,
        expenses: rows(&expenses, false)?,
        income_total: total_text(Total::Income, inc as i32)?,
        expense_total: total_text(Total::Expenses, exp as i32)?,
        balance: total_text(Total::Balance, (inc - exp) as i32)?,
        war_exhaustion: war_exhaustion_text(m.i32(c.addr() + WAR_EXHAUSTION)?, max_we)?,
        treasury: money(cash)?,
        loan_size: format_text(m, c"TAKE_LOAN_SUM", &[(c"SUM", size.as_bytes())])?,
        inflation_history,
        inflation_trend: trend(rate),
        inflation_tooltip: lines(&[&inflation, &breakdown_main])?,
        inflation_delayed: breakdown_delayed,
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
    fn trend_compares_annual_change_to_one_percentage_point() {
        assert_eq!([-84, -83, 0, 83, 84].map(trend), [1, 2, 3, 4, 5]);
    }

    #[test]
    fn each_economy_page_component_contributes_once_excluding_rates_and_siphon() {
        let mut parts = Components { income: [0; 17], expenses: [0; 21], vassal_rate: 0, condottieri: true, knowledge_sharing: true };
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
        let parts = Components { income: [0; 17], expenses: std::array::from_fn(|i| i as i32), vassal_rate: 0, condottieri: true, knowledge_sharing: true };
        assert_eq!(&parts.expense_rows().map(|row| row.1)[5..], &[1, 2, 16, 4, 5]);
    }
}
