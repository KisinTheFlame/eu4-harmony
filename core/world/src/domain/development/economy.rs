use crate::modifiers;
use crate::Country;
use crate::GResult;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
/// Whether the country may take a bank loan now: `(country, text)`, the
/// text, when not null, given why not.
pub const MAY_TAKE_LOAN: GameFunction<2> = GameFunction::at(0x33e060);
/// Whether the host's rule against ruining a nation keeps the country from
/// loans now: `(country)`; until the date at [`RUIN_BLOCKED_UNTIL`].
pub const RUIN_BLOCKED: GameFunction<1> = GameFunction::at(0x3ed490);
pub const RUIN_BLOCKED_UNTIL: usize = 0x2738;
/// A bank loan's size: how many months' income (a byte) times the income,
/// in thousandths of ducats; at least 1000.
pub const LOAN_SIZE: usize = 0x1105;
pub const ESTIMATED_LOAN: usize = 0xe3c;
/// Whether the country may reduce inflation now: `(country)`.
pub const MAY_REDUCE_INFLATION: GameFunction<2> = GameFunction::at(0x38d5a0);
/// The modifier `may_not_reduce_inflation`.
pub const MAY_NOT_REDUCE_INFLATION: usize = 0xf0;
/// Whether the country may raise mercantilism now, and why not:
/// `(country, text, cost text)`.
pub const MAY_PROMOTE_MERCANTILISM: GameFunction<3> = GameFunction::at(0x3f47a0);
/// `(country, text) -> bool`: whether the country may declare bankruptcy
/// now, the economy view's button's check, writing its tooltip: why not,
/// but nothing when `can_declare_bankruptcy` does not allow it.
pub const MAY_GO_BANKRUPT: GameFunction<2> = GameFunction::at(0x33b600);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(MAY_TAKE_LOAN, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55 41 56 41 57 48 8d ac 24", "may take a loan"),
        Point::keep(RUIN_BLOCKED, "48 89 5c 24 08 57 48 83 ec 20 48 8b 1d d7 29 f5 01 48 8b f9 48 85 db 74", "nation ruining blocked"),
        // The economy view asks the rule, then reads its date.
        Point::keep(
            0xec2aa1usize,
            "e8 ea a9 52 ff 84 c0 0f 84 9d 00 00 00 45 33 c9 45 33 c0 48 8d 15 35 ae d9 00 48 8d 4d a8 e8 dc 09 5f 00 90 41 8b 85 38 27 00 00",
            "economy view's ruin rule",
        )
        .uses(&[RUIN_BLOCKED_UNTIL]),
        // The number of loans allowed starts from the loan's size.
        Point::keep(0x33eb7dusize, "0f b6 99 05 11 00 00 0f af 99 3c 0e 00 00", "bank loan size").uses(&[LOAN_SIZE, ESTIMATED_LOAN]),
        Point::keep(MAY_REDUCE_INFLATION, "48 89 5c 24 08 48 89 6c 24 18 48 89 74 24 20 48 89 54 24 10 57 48 83 ec", "may reduce inflation"),
        // It asks the modifier first, then reads inflation.
        Point::keep(0x38d5beusize, "48 81 c1 c0 28 00 00 e8 86 01 5b 00 48 8d 48 08 ba f0 00 00 00 e8 88 a5 55 00", "may_not_reduce_inflation").uses(&[
            Country::MODIFIERS,
            modifiers::VALUES,
            MAY_NOT_REDUCE_INFLATION,
        ]),
        Point::keep(0x38d625usize, "39 9e d4 0b 00 00", "inflation").uses(&[Country::INFLATION]),
        Point::keep(MAY_PROMOTE_MERCANTILISM, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55 41 54 41 55 41 56 41 57", "may promote mercantilism"),
        Point::keep(MAY_GO_BANKRUPT, "48 89 5c 24 08 57 48 83 ec 40 48 8b da 48 8b f9", "may go bankrupt"),
        // The go_bankrupt command's writer writes the country alone.
        Point::keep(0x2a4d95usize, "ba 9d 28 00 00", "go_bankrupt command's country"),
    ]
}

/// The ducats a bank loan of the country at `country` brings, as the view
/// offers it and the loan command reckons them when it runs: the treasury
/// gets them and the loan is of them. The estimated income behind it changes
/// at once with what changes the income (developing a province, granting a
/// privilege).
pub fn loan_amount(m: &Memory, country: Country) -> GResult<i32> {
    let size = (m.u8(country.addr() + LOAN_SIZE)? as i32).saturating_mul(m.i32(country.addr() + ESTIMATED_LOAN)?);
    Ok(size.max(1000) / 1000)
}
