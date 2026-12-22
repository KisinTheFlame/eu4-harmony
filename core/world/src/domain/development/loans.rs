use crate::Country;
use crate::GResult;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{list, Loan};
use eu4_harmony_core_native::points::{GameFunction, Point};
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

pub(super) fn points() -> Vec<Point> {
    vec![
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

/// What repaying `loan` costs now, in thousandths of ducats: its amount and
/// the interest left.
pub fn price(m: &Memory, loan: Loan) -> GResult<i64> {
    let mut fee = 0i32;
    let at = FEE.call(m, [loan.addr(), &mut fee as *mut i32 as usize])?;
    let fee = if at == 0 { fee } else { m.i32(at)? };
    Ok(loan.amount(m)? as i64 * 1000 + fee as i64)
}
