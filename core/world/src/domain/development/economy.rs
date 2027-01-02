use super::{format_text, loc, text, Command, GameText, Offer, PowerKind};
use crate::Country;
use crate::GResult;
use crate::{domain::CheckedCall, flags::WORLD_OPTIONS, modifiers, power, Tag, World};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
use eu4_harmony_core_native::{game_string, objects::campaign::functions::NEXT_MONTH_YEAR};
/// Whether the country may take a bank loan now: `(country, text)`, the
/// text, when not null, given why not.
pub const MAY_TAKE_LOAN: GameFunction<2> = GameFunction::at(0x33e060);
/// Whether the host's rule against ruining a nation keeps the country from
/// loans now: `(country)`; until the date at [`RUIN_BLOCKED_UNTIL`].
pub const RUIN_BLOCKED: GameFunction<1> = GameFunction::at(0x3ed490);
pub const RUIN_BLOCKED_UNTIL: usize = 0x2738;
const BLOCK_NATION_RUINING: usize = 0x54;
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

pub(in crate::domain) static SIGNED_BALANCE: CheckedCall<5> = CheckedCall::direct(0xec4105, "e8 46 89 5f 00", "Signed inflation change");
static DECIMAL: CheckedCall<4> = CheckedCall::direct(0xec256d, "e8 ce 16 84 00", "Economy fixed-point display");
const INFLATION_CHANGE: usize = 0x233daa0;
const INFLATION_COST: usize = 0x233f63c;
const INFLATION_SHORTAGE: GameFunction<6> = GameFunction::at(0xec7150);

pub(super) fn points() -> Vec<Point> {
    vec![
        SIGNED_BALANCE.point(),
        Point::keep(0x3ed4b9usize, "48 8b 83 50 21 00 00 83 78 54 01", "Host setting for preventing nation ruining")
            .uses(&[WORLD_OPTIONS, BLOCK_NATION_RUINING]),
        DECIMAL.point(),
        Point::keep(0xec40d8usize, "8b 05 c2 99 47 01", "Inflation reduction per use").uses(&[INFLATION_CHANGE]),
        Point::keep(0xec416dusize, "8b 15 c9 b4 47 01", "Base administrative cost of reducing inflation").uses(&[INFLATION_COST]),
        Point::keep(INFLATION_SHORTAGE, "48 89 5c 24 10 48 89 6c 24 18 48 89 4c 24 08 57", "Administrative points needed to reduce inflation"),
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

pub(super) fn heading(title: &GameText) -> Vec<u8> {
    [b"\xa7Y".as_slice(), title.as_bytes(), b"\xa7!\n"].concat()
}

pub(super) fn decimal(m: &Memory, value: i32, digits: usize) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| DECIMAL.target().call(m, [out, &raw const value as usize, digits, 0]))?.1)
}

/// The native predicate asks the map manager about multiplayer. Ordered input
/// already requires single player. Check the world flag directly and keep the
/// host rule, human-country filter and date on the world side.
pub(super) fn ruin_blocked(m: &Memory, ctx: &World, c: Country) -> GResult<bool> {
    if ctx.world.multiplayer(m)? == 0 {
        return Ok(false);
    }
    let options = m.ptr(ctx.world.addr() + WORLD_OPTIONS)?;
    if options == 0 || m.i32(options + BLOCK_NATION_RUINING)? != 1 || m.i32(c.addr() + RUIN_BLOCKED_UNTIL)? <= ctx.date {
        return Ok(false);
    }
    let humans = ctx.world.humans();
    if humans.len(m, crate::MAX_COUNTRY_TAG_SLOTS)? == 0 {
        return Ok(true);
    }
    Ok(humans.get(m, c.tag(m)?.index() as usize, crate::MAX_COUNTRY_TAG_SLOTS)?.is_some_and(|human| human != 0))
}

pub(super) fn blocked_until(m: &Memory, c: Country, key: &std::ffi::CStr) -> GResult<GameText> {
    let until = m.i32(c.addr() + RUIN_BLOCKED_UNTIL)?;
    let (_, date) = game_string::written(m, |out| NEXT_MONTH_YEAR.call(m, [&raw const until as usize, out]))?;
    format_text(m, key, &[(c"DATE", &date), (c"OPTION", loc(m, "FE_BLOCK_NATION_RUINING")?.as_bytes())])
}

pub(super) fn reduce_inflation(m: &Memory, c: Country, actor: Tag) -> GResult<Offer> {
    let mut spending = power::Spending::new(m, power::REDUCE_INFLATION, PowerKind::Adm, 0)?;
    let (cost, modifiers) = game_string::written(m, |out| power::COST.call(m, [&raw mut spending as usize, actor.0 as usize, out, 0]))?;
    let cost = cost as i32;
    let cost_text = cost.to_string();
    let enabled = MAY_REDUCE_INFLATION.call(m, [c.addr(), 0])? & 255 != 0;
    let tooltip = if enabled {
        let change = m.i32(m.at(INFLATION_CHANGE))?.wrapping_mul(-1000);
        let (_, val) = game_string::written(m, |out| SIGNED_BALANCE.target().call(m, [out, &raw const change as usize, 2, 1, 0]))?;
        format_text(m, c"CV_COMBAT_INFLATION_DESC", &[(c"POWER_COST", cost_text.as_bytes()), (c"VAL", &val)])?
    } else {
        let mut main = heading(&loc(m, "CV_COMBAT_INFLATION")?);
        for (applies, key) in
            [(modifiers::has(m, c.addr(), MAY_NOT_REDUCE_INFLATION)?, c"CAN_NOT_REDUCE_INFLATION_TT"), (c.inflation(m)? <= 0, c"NO_INFLATION")]
        {
            if applies {
                main.extend_from_slice(format_text(m, key, &[(c"VAL", b"0")])?.as_bytes());
                main.push(b'\n');
            }
        }
        let available = c.power(m)?;
        if available < cost {
            // The native formatter moves the fourth argument and reads the sixth as an integer.
            let reason = game_string::with_string(m, cost_text.as_bytes(), |price| {
                game_string::written(m, |out| INFLATION_SHORTAGE.call(m, [out, 0, 0, price, 0, &raw const available as usize]))
            })?;
            main.extend_from_slice(&reason.1);
        }
        trim_trailing_newlines(&mut main);
        text(main)?
    };
    // The spending writes only the modifiers. The page adds the unmodified define first.
    let base = m.i32(m.at(INFLATION_COST))?.to_string();
    let mut delayed = [loc(m, "BASE_COST")?.as_bytes(), b": \xa7Y", base.as_bytes(), b"\xa7!\n", &modifiers].concat();
    if delayed.last() == Some(&b'\n') {
        delayed.pop();
    }
    let confirm = enabled
        .then(|| {
            Ok::<_, crate::Fail>(crate::domain::ConfirmPrompt::new(
                loc(m, "CV_COMBAT_INFLATION_DIALOG_TITLE")?,
                format_text(m, c"CV_COMBAT_INFLATION_DIALOG_DESC", &[(c"POWER_COST", cost_text.as_bytes())])?,
            ))
        })
        .transpose()?;
    Ok(Offer { confirm, enabled, tooltip, delayed: text(delayed)?, command: Command::ReduceInflation })
}

fn trim_trailing_newlines(bytes: &mut Vec<u8>) {
    while bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_inflation_tooltip_strips_trailing_newlines() {
        let mut main = b"\xa7YReduce Inflation\xa7!\nYou do not have enough inflation at the moment.\n".to_vec();
        trim_trailing_newlines(&mut main);
        assert_eq!(main, b"\xa7YReduce Inflation\xa7!\nYou do not have enough inflation at the moment.");
    }
}
