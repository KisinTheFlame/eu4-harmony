use super::{economy, format_text, lines, loc, text, Command, ConfirmPrompt, GameText, Offer};
use crate::domain::CheckedCall;
use crate::economy::{
    localized,
    Value::{Fixed, Integer, Text},
};
use crate::Country;
use crate::GResult;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{list, Loan};
use eu4_harmony_core_native::points::{GameFunction, Point};
use eu4_harmony_core_native::{
    game_string,
    objects::campaign::{functions::COUNTRY_NAME, LOAN_INFLATION},
};
/// A loan's ID (its type, an i32, then the number, an i32, as every ID of
/// the game's is kept) and whether an estate lent it; the rest of its
/// fields are on [`Loan`].
pub const ID_TYPE: usize = 0x10;
pub const ID: usize = 0x14;
pub const ESTATE: usize = 0x36;
/// The interest left to pay on a loan repaid now: `(loan, &out)`, in
/// thousandths of ducats, answering where it wrote it.
pub const FEE: GameFunction<2> = GameFunction::at(0x86b4b0);
/// The most loans believed.
pub const MOST: usize = 10_000;

const INTEREST_TEXT: GameFunction<2> = GameFunction::at(0x33e440);
const INTEREST_RATE: GameFunction<2> = GameFunction::at(0x33e390);
const LOAN_TERM: usize = 0x233f254;
static INTEREST_DUE: CheckedCall<4> = CheckedCall::direct(0xec4dc4, "e8 c7 68 9a ff", "Interest due on a new bank loan");
const LOAN_LIMIT: GameFunction<1> = GameFunction::at(0x33eb70);
const AFFORDABLE: GameFunction<4> = GameFunction::at(0x33f090);
const PARTIAL_REPAYMENT: GameFunction<6> = GameFunction::at(0xec7060);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xec4d6ausize, "8b 1d e4 a4 47 01", "Bank loan term").uses(&[LOAN_TERM]),
        Point::keep(0xec1355usize, "8b 89 f8 0d 00 00", "Outstanding loan count for the repayment title").uses(&[Country::LOANS + list::COUNT]),
        INTEREST_DUE.point(),
        Point::keep(INTEREST_TEXT, "48 89 5c 24 10 48 89 74 24 18 55 57 41 54 41 56", "Sources of bank interest"),
        Point::keep(INTEREST_RATE, "40 53 48 83 ec 20 48 8b da 8b 05 a9 fd ff 01 89", "Bank interest rate"),
        Point::keep(LOAN_LIMIT, "48 89 5c 24 10 57 48 83 ec 20 48 8b f9 0f b6 99", "Maximum supported bank loans"),
        Point::keep(AFFORDABLE, "48 89 5c 24 18 48 89 6c 24 20 57 41 56 41 57 48", "Affordable loan count, cost and interest"),
        Point::keep(PARTIAL_REPAYMENT, "48 89 5c 24 10 48 89 74 24 18 48 89 4c 24 08 57", "Cost of repaying some loans"),
        Point::keep(0xec2e34usize, "8b 05 3e b3 47 01", "Inflation in the loan description").uses(&[LOAN_INFLATION]),
        // The pay_loan command walks the country's loans for the one it
        // names.
        Point::keep(0x5d77beusize, "48 8b 8b e8 0d 00 00 48 8b c1 48 85 c9 0f 84 0e 0d 00 00 4c 39 20 74 11 48 8b 50 10", "loans")
            .uses(&[Country::LOANS, list::NEXT]),
        // The loan window's price: the fee, then the amount in thousandths.
        Point::keep(0xeb1d21usize, "48 8d 55 77 48 8b 4b 50 e8 82 97 9b ff 48 8b 4b 50 69 59 2c e8 03 00 00 03 18", "loan's price").uses(&[Loan::AMOUNT]),
        Point::keep(FEE, "48 89 5c 24 18 55 56 57 41 56 41 57 48 83 ec 20 48 8b 05 b1 49 ad 01 4c", "loan's fee"),
        // The bank loans are counted by the lender's valid byte.
        Point::keep(0x33e0b0usize, "48 8b 08 8d 53 01 80 79 27 00", "bank loans").uses(&[Loan::LENDER + 7]),
    ]
}

/// The player's loans, in the list's order.
pub fn loans_of(m: &Memory, country: Country) -> GResult<Vec<Loan>> {
    Ok(country.loans().read(m, MOST)?)
}

/// The interest left to pay on `loan` when repaid now, in thousandths.
pub fn fee(m: &Memory, loan: Loan) -> GResult<i32> {
    let mut fee = 0i32;
    let at = FEE.call(m, [loan.addr(), &mut fee as *mut i32 as usize])?;
    Ok(if at == 0 { fee } else { m.i32(at)? })
}

/// What repaying `loan` costs now, in thousandths of ducats: its amount and
/// the interest left.
pub fn price(m: &Memory, loan: Loan) -> GResult<i64> {
    Ok(loan.amount(m)? as i64 * 1000 + fee(m, loan)? as i64)
}

pub(super) fn take(m: &Memory, c: Country, amount: i32, max_corruption: i32, blocked: bool) -> GResult<Offer> {
    let mut main = economy::heading(&loc(m, "DOMESTIC_TAKE_LOAN")?);
    let (can, why) = game_string::written(m, |out| economy::MAY_TAKE_LOAN.call(m, [c.addr(), out]))?;
    let mut confirm = None;

    if can & 255 == 0 {
        main.extend_from_slice(localized(m, c"NO_MORE_BANKLOANS", [(c"MAX_CORRUPTION", Fixed(max_corruption))])?.as_bytes());
        main.push(b'\n');
        main.extend(why);
    } else if blocked {
        main.extend_from_slice(economy::blocked_until(m, c, c"NO_NATION_RUINING_LOANS")?.as_bytes());
    } else {
        let support = LOAN_LIMIT.call(m, [c.addr()])? as i32;
        main.extend_from_slice(localized(m, c"TAKE_BANK_LOAN", [(c"AMOUNT", Integer(amount)), (c"SUPPORT", Integer(support))])?.as_bytes());
        let mut interest = 0i32;
        INTEREST_RATE.call(m, [c.addr(), &raw mut interest as usize])?;
        let principal = amount.wrapping_mul(1000);
        let mut fee = 0i32;
        INTEREST_DUE
            .target()
            .call(m, [&raw mut fee as usize, &raw const principal as usize, &raw const interest as usize, m.u32(m.at(LOAN_TERM))? as usize])?;
        confirm = Some(ConfirmPrompt::new(
            loc(m, "CV_TAKE_LOAN_CONFIRM_TITLE")?,
            localized(m, c"CV_TAKE_LOAN_CONFIRM_TEXT", [(c"VAL", Integer(amount)), (c"FEE", Text(&economy::decimal(m, fee, 2)?))])?,
        ));
        main.push(b'\n');
        main.extend_from_slice(loc(m, "INTEREST")?.as_bytes());
        main.extend_from_slice(b": \xa7Y");
        main.extend(economy::decimal(m, interest, 2)?);
        main.extend_from_slice(b"%\xa7W\n");
        // INFL_FROM_LOAN supplies its own sign and color.
        let inflation = economy::decimal(m, m.i32(m.at(LOAN_INFLATION))?, 2)?;
        main.extend_from_slice(format_text(m, c"INFL_FROM_LOAN", &[(c"VAL", &inflation)])?.as_bytes());
    }
    let (_, delayed) = game_string::written(m, |out| INTEREST_TEXT.call(m, [c.addr(), out]))?;
    Ok(Offer { confirm, enabled: can & 255 != 0 && !blocked, tooltip: text(main)?, delayed: text(delayed)?, command: Command::TakeLoan })
}

pub(super) fn repay_title(m: &Memory, c: Country) -> GResult<GameText> {
    // The native title passes a signed decimal string as VAL. Accept the same
    // count in definitions using NUM, independently of the next loan's size.
    let count = c.loans().count(m)?.to_string();
    localized(m, c"CV_REPAY_LOAN_TITLE", [(c"VAL", Text(count.as_bytes())), (c"NUM", Text(count.as_bytes()))])
}

pub(super) fn repay(m: &Memory, c: Country, loans: &[Loan]) -> GResult<GameText> {
    if loans.is_empty() {
        return loc(m, "CV_ECONOMY_LOAN_NOREPAY_BUTTON_DESC");
    }
    let mut main = economy::heading(&loc(m, "CV_REPAY_LOAN")?);
    main.extend_from_slice(loc(m, "CV_ECONOMY_LOAN_REPAY_BUTTON_DESC")?.as_bytes());
    let name = game_string::read(m, COUNTRY_NAME.call(m, [c.addr() + Country::TAG, 0, 0, 0])?)?;
    let mut debt = 0i32;
    for loan in loans {
        debt = debt.wrapping_add(loan.amount(m)?);
    }
    let summary = localized(m, c"LAND_LOANS", [(c"NAME", Text(&name)), (c"VAL", Integer(loans.len() as i32)), (c"AMOUNT", Integer(debt))])?;
    main.push(b'\n');
    main.extend_from_slice(summary.as_bytes());
    text(main)
}

pub(super) fn repay_all(m: &Memory, c: Country, total: usize) -> GResult<Offer> {
    let mut cost = 0i32;
    let mut fees = 0i32;
    let mut count = 0i32;
    if total != 0 {
        AFFORDABLE.call(m, [c.addr(), &raw mut cost as usize, &raw mut fees as usize, &raw mut count as usize])?;
    }
    let tooltip = if count == 0 {
        let title = format_text(m, c"CV_REPAY_X_LOANS", &[(c"NUM", loc(m, "MENU_MESSAGES_ALL")?.as_bytes())])?;
        let mut main = economy::heading(&title);
        let key = if total == 0 { "CV_ECONOMY_LOAN_NOREPAY_BUTTON_DESC" } else { "CV_ECONOMY_LOAN_REPAY_NO" };
        main.extend_from_slice(loc(m, key)?.as_bytes());
        text(main)?
    } else if count as usize == total {
        lines(&[&loc(m, "CV_ECONOMY_LOAN_REPAY_ALL_TITLE")?, &localized(m, c"CV_ECONOMY_LOAN_REPAY_ALL", [(c"COST", Fixed(cost))])?])?
    } else {
        let mut main = economy::heading(&localized(m, c"CV_REPAY_X_LOANS", [(c"NUM", Integer(count))])?);
        main.extend_from_slice(localized(m, c"CV_ECONOMY_LOAN_REPAY_X_TITLE", [(c"NUM", Integer(count))])?.as_bytes());
        main.push(b'\n');
        main.extend(game_string::written(m, |out| PARTIAL_REPAYMENT.call(m, [out, 0, 0, &raw const count as usize, 0, &raw const cost as usize]))?.1);
        text(main)?
    };
    let confirm = (count > 0)
        .then(|| {
            Ok::<_, crate::Fail>(ConfirmPrompt::new(
                loc(m, "CV_REPAY_ALL_LOANS_CONFIRM_TITLE")?,
                localized(m, c"CV_REPAY_ALL_LOANS_CONFIRM_TEXT", [(c"NUM", Integer(count)), (c"VAL", Fixed(cost)), (c"FEE", Fixed(fees))])?,
            ))
        })
        .transpose()?;
    Ok(Offer { confirm, enabled: count > 0, tooltip, delayed: GameText::empty(), command: Command::RepayAll })
}
