use super::{localized, text, trim, Choice, GameText};
use crate::domain::internal::ChoiceExt;
use crate::{
    commands::{write, Block},
    domain::development::{has_effects, modifier_lines, modifier_name},
    power::{self, Spending},
    Country, Ctx, GResult, Tag,
};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{campaign::functions::STATIC_MODIFIERS, ModifierSet, World},
    points::{GameFunction, Point},
};
use eu4_harmony_remote::choices::PowerKind;

const COEXIST: usize = 0xc80;
const TRADE: usize = 0xc90;
const HOSTILE: usize = 0xca0;
const REDUCTION: usize = 0x233db38;
const BASE_COST: usize = 0x233f5b0;
const REDUCE_TOKEN: usize = 0x2719;
const BOOST_TOKEN: usize = 0x2886;
const MAY_BOOST: GameFunction<2> = GameFunction::at(0x382970);
const BOOST_TEXT: GameFunction<6> = GameFunction::at(0xf90130);
pub(in crate::domain) const ABSOLUTISM: GameFunction<7> = GameFunction::at(0x8cd10);

/// The most a country's stability, in thousandths, can be.
pub const MOST: i32 = 3000;
/// The spending that reduces war exhaustion, paid in diplomatic points.
pub const REDUCE_WAR_EXHAUSTION: i32 = 22;
/// `(country, text)`: whether the country may reduce war exhaustion now,
/// the spend_power check's own for the kind, writing the button's reasons
/// when not; `can_reduce_war_exhaustion` failing writes none.
pub const MAY_REDUCE_WAR_EXHAUSTION: GameFunction<2> = GameFunction::at(0x38d270);
/// `(country, text)`: whether the country may change its native policy at
/// all now, writing the view's reasons when not (no colonists, stability
/// at −3); the command's check also refuses the policy it has.
pub const MAY_SET_NATIVE_POLICY: GameFunction<2> = GameFunction::at(0x3ed100);
/// The country's native policy, an i32: the place in [`NATIVE_POLICIES`].
pub const NATIVE_POLICY: usize = 0x286c;
/// The native policies by number, as the game's tokens name them; the
/// command refuses 4 and above. 0, none, is not one of the view's buttons.
pub const NATIVE_POLICIES: [&str; 4] = ["native_policy_none", "native_policy_coexist", "native_policy_trade", "native_policy_hostile"];

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf8d0f7, "48 8b b8 a0 0c 00 00 eb 19 48 8b b8 90 0c 00 00 eb 10 48 8b b8 80 0c 00 00", "Native policy modifiers")
            .uses(&[HOSTILE, TRADE, COEXIST]),
        Point::keep(0xf8d23a, "48 8d 97 58 01 00 00", "Native policy description key").uses(&[ModifierSet::NAME]),
        Point::keep(0xf8ae8d, "8b 15 a5 2c 3b 01", "War exhaustion removed per spending").uses(&[REDUCTION]),
        Point::keep(0xf8af49, "8b 15 61 46 3b 01", "Base cost of reducing war exhaustion").uses(&[BASE_COST]),
        Point::keep(0xf8ac72, "41 b8 86 28 00 00 48 8d 95 c8 02 00 00 48 8b 88 20 24 00 00 e8 85 20 10 ff", "Age effect of raising stability")
            .uses(&[BOOST_TOKEN, World::AGE]),
        Point::keep(0xf8af30, "41 b8 19 27 00 00 48 8d 95 c8 02 00 00 48 8b 88 20 24 00 00 e8 c7 1d 10 ff", "Age effect of reducing war exhaustion")
            .uses(&[REDUCE_TOKEN, World::AGE]),
        Point::keep(MAY_BOOST, "48 89 5c 24 08 57 48 83 ec 20 48 8b da 48 8b f9", "Conditions for raising stability"),
        Point::keep(BOOST_TEXT, "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20", "Stability cost and available points"),
        Point::keep(ABSOLUTISM, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55", "Append the change in absolutism"),
        // The spend_power command's check refuses stability at its most.
        Point::keep(
            0x94f6b1usize,
            "48 8b 05 18 e2 9e 01 48 8b 88 18 01 00 00 4a 8b 04 31 81 b8 d8 0b 00 00 b8 0b 00 00 0f 8c 30 03 00 00 32 c0",
            "stability at its most",
        )
        .uses(&[Country::STABILITY, MOST as usize]),
        Point::keep(
            MAY_REDUCE_WAR_EXHAUSTION,
            "48 89 5c 24 10 48 89 74 24 18 55 57 41 56 48 8d ac 24 40 ff ff ff 48 81 ec c0 01 00 00",
            "may reduce war exhaustion",
        ),
        // The spend_power check's case for the kind asks it, and the view's
        // button builds its spending from this constant: the kind,
        // diplomatic points, no values.
        Point::keep(0x94f6dausize, "33 d2 48 8b cf e8 8c db a3 ff", "war exhaustion's spend check"),
        Point::keep(0x1dc27b0usize, "16 00 00 00 01 00 00 00 00 00 00 00 ff ff ff ff", "war exhaustion's spending"),
        Point::keep(MAY_SET_NATIVE_POLICY, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 60 48 8b da 48 8b f1", "may set the native policy"),
        // The native policy command's check: the policy below 4 and not the
        // country's own; the view's button posts it with the policy's number.
        Point::keep(0x447201usize, "8b 4f 58 83 f9 04 7d 5e 39 8b 6c 28 00 00 74 56", "native policy command check").uses(&[NATIVE_POLICY]),
        Point::keep(0xf841bcusize, "c7 43 44 ed 32 00 00", "native policy button's command"),
        Point::keep(0x446f9eusize, "ba 00 29 00 00", "native policy command's policy"),
    ]
}

/// The native policy command: the country and the policy's number.
pub fn native_policy_written(tag: Tag, policy: usize) -> String {
    write("set_native_policy", Block::new().tag("country", tag.letters()).word("policy", policy))
}

pub(super) fn policies(m: &Memory, ctx: &Ctx, current: i32) -> GResult<[Choice; 3]> {
    let (may, why) = game_string::written(m, |out| MAY_SET_NATIVE_POLICY.call(m, [ctx.country.addr(), out]))?;
    let allowed = may as u8 != 0;
    let db = STATIC_MODIFIERS.call(m, [])?;
    let policy = |index: usize, offset: usize| -> GResult<Choice> {
        let set = m.ptr(db + offset)?;
        if !has_effects(m, set)? {
            return Ok(Choice::default());
        }
        let selected = current == index as i32;
        let key = if selected { c"CURRENT_NATIVE_POLICY" } else { c"CHANGE_NATIVE_POLICY" };
        let name = modifier_name(m, set)?;
        let action = game_string::localized_with(m, key.as_ptr() as usize, &[(c"NAME", name.as_bytes())])?;
        let main = if allowed { action } else { [why.as_slice(), b"\n\n", &action].concat() };
        let key = game_string::key(m, set + ModifierSet::NAME)?;
        let description = localized(m, &format!("{key}_desc"))?;
        let lines = modifier_lines(m, set, false)?;
        let delayed = text([description.as_bytes(), b"\n\n", lines.as_bytes()].concat())?;
        let can_change = allowed && !selected;
        let mut choice = Choice::new(trim(m, &main)?, delayed, can_change.then(|| native_policy_written(ctx.player, index)))?;
        if can_change {
            let desc_key = if current == 0 { c"CONFIRM_NATIVE_POLICY_FIRST_TIME_DESC" } else { c"CONFIRM_NATIVE_POLICY_DESC" };
            let mut body = game_string::localized_with(m, desc_key.as_ptr() as usize, &[(c"NAME", name.as_bytes())])?;
            body.extend_from_slice(lines.as_bytes());
            choice = choice.confirmed(localized(m, "CONFIRM_NATIVE_POLICY")?, text(body)?);
        }
        Ok(choice)
    };
    Ok([policy(1, COEXIST)?, policy(2, TRADE)?, policy(3, HOSTILE)?])
}

// The first argument is the current age. The formatter reads its token table
// and returns the change in thousandths alongside the appended lines.
pub(super) fn with_absolutism(m: &Memory, ctx: &Ctx, token: usize, main: &[u8]) -> GResult<GameText> {
    let Some(age) = ctx.world.age(m)? else { return text(main.to_vec()) };
    let mut change = 0i32;
    let scale = 1000i32;
    text(game_string::with_string(m, main, |out| {
        ABSOLUTISM.call(m, [age.addr(), std::ptr::from_mut(&mut change) as usize, token, ctx.country.addr(), 0, std::ptr::from_ref(&scale) as usize, out])?;
        game_string::read(m, out)
    })?)
}

pub(super) fn boost(m: &Memory, ctx: &Ctx) -> GResult<Choice> {
    if ctx.country.stability(m)? >= MOST {
        return Choice::new(localized(m, "STABILITY_BOOST_MAXED")?, GameText::empty(), None);
    }
    let (may, why) = game_string::written(m, |out| MAY_BOOST.call(m, [ctx.country.addr(), out]))?;
    if may as u8 == 0 {
        return Choice::new(text(why)?, GameText::empty(), None);
    }
    let mut spending = Spending::new(m, power::BOOST_STABILITY, PowerKind::Adm, 0)?;
    let cost = spending.cost_breakdown(m, ctx.player)?;
    let available = ctx.country.power(m)?;
    let key = if available < cost.points { c"STABILITY_BOOST_NOPOWER" } else { c"STABILITY_BOOST_SPEND" };
    // The native formatter consumes the two strings in arguments four and six.
    let (_, main) = game_string::with_string(m, cost.points.to_string().as_bytes(), |price| {
        game_string::with_string(m, available.to_string().as_bytes(), |pool| {
            game_string::written(m, |out| BOOST_TEXT.call(m, [out, key.as_ptr() as usize, 0, price, 0, pool]))
        })
    })?;
    let order = spending.allowed(m, ctx.player)?.then(|| power::written(ctx.player.letters(), power::BOOST_STABILITY, PowerKind::Adm, 0));
    Choice::new(with_absolutism(m, ctx, BOOST_TOKEN, &main)?, trim(m, &cost.modifiers)?, order)
}

pub(super) fn reduce(m: &Memory, ctx: &Ctx) -> GResult<Choice> {
    let mut spending = Spending::new(m, REDUCE_WAR_EXHAUSTION, PowerKind::Dip, 0)?;
    let cost = spending.cost_breakdown(m, ctx.player)?;
    let (_, why) = game_string::written(m, |out| MAY_REDUCE_WAR_EXHAUSTION.call(m, [ctx.country.addr(), out]))?;
    let main = if why.is_empty() {
        let effect = m.i32(m.at(REDUCTION))?;
        let line = game_string::localized_with(
            m,
            c"WAR_EXAHUST_REDUCE".as_ptr() as usize,
            &[(c"COST", cost.points.to_string().as_bytes()), (c"EFFECT", effect.to_string().as_bytes())],
        )?;
        with_absolutism(m, ctx, REDUCE_TOKEN, &line)?
    } else {
        text(why)?
    };
    let delayed = reduction_cost(&localized(m, "BASE_COST")?, m.i32(m.at(BASE_COST))?, &trim(m, &cost.modifiers)?)?;
    let order = spending.allowed(m, ctx.player)?.then(|| power::written(ctx.player.letters(), REDUCE_WAR_EXHAUSTION, PowerKind::Dip, 0));
    Choice::new(main, delayed, order)
}

fn reduction_cost(label: &GameText, base: i32, modifiers: &GameText) -> GResult<GameText> {
    let mut delayed = [label.as_bytes(), b": \xa7Y", base.to_string().as_bytes(), b"\xa7!"].concat();
    if !modifiers.is_empty() {
        delayed.push(b'\n');
        delayed.extend_from_slice(modifiers.as_bytes());
    }
    text(delayed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exhaustion_cost_keeps_color_bytes_and_separates_only_nonempty_lines() {
        let label = text(b"Base Cost".to_vec()).unwrap();
        assert_eq!(reduction_cost(&label, 75, &GameText::empty()).unwrap().as_bytes(), b"Base Cost: \xa7Y75\xa7!");
        let lines = text(b"\xa7G-10%\xa7!".to_vec()).unwrap();
        assert_eq!(reduction_cost(&label, 60, &lines).unwrap().as_bytes(), b"Base Cost: \xa7Y60\xa7!\n\xa7G-10%\xa7!");
    }
}
