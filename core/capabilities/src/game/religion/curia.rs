//! The papacy view: the papal actions, calling the ecumenical council,
//! buying indulgence, investing papal influence in the curia, and the curia
//! controller's golden bulls, through the game's own commands, with the
//! game's own checks (docs/game/provinces/religion.md, "The papacy and the
//! curia").

use super::super::{action, conditions, content, Country, Ctx, GResult, Session};
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;

use eu4_harmony_core_native::points::{GameFunction, Point};
use eu4_harmony_remote::choices::{Amount, Choice, Resource};
use eu4_harmony_remote::religion::{args, ReligionOption};

use eu4_harmony_core_world::domain::mechanics::curia::*;

// Shared dependency points are registered by the world domain.
pub fn points() -> Vec<Point> {
    Vec::new()
}

fn own_papacy(m: &Memory, country: Country) -> GResult<PapacyContext> {
    papacy(m, country)?.ok_or_else(|| super::checks::not_of_religion("papacy"))
}

/// Thousandths as the number they stand for.
fn whole(thousandths: i32) -> f64 {
    f64::from(thousandths) / 1000.0
}

/// What `function` writes into its out argument, given `(subject, out,
/// more...)`.
fn out(function: impl FnOnce(usize) -> GResult<usize>) -> GResult<i32> {
    let mut value = 0i32;
    function(&mut value as *mut i32 as usize)?;
    Ok(value)
}

/// A line of the view's own, its `$COST$` the amount.
fn line(m: &Memory, key: &str, cost: f64) -> GResult<String> {
    let key = std::ffi::CString::new(key).map_err(|e| e.to_string())?;
    let amount = format!("{}", cost.round() as i64);
    let text = game_string::localized_with(m, key.as_ptr() as usize, &[(c"COST", amount.as_bytes())])?;
    Ok(eu4_harmony_core_native::game_text::plain(&text))
}

/// The papal actions the view offers the player: those whose potential
/// holds.
fn actions(m: &Memory, ctx: &Ctx, papacy: usize) -> GResult<Vec<usize>> {
    let mut out = Vec::new();
    for action in containers::array(m, papacy + PAPACY_ACTIONS, containers::MOST)? {
        if conditions::holds(m, action + ACTION_POTENTIAL, ctx.player, 0)? {
            out.push(action);
        }
    }
    Ok(out)
}

/// Whether the player may take `action` now, as the view's tooltip says:
/// its allow's conditions that do not hold, too little papal influence or
/// curia treasury; and its costs.
fn action_choice(m: &Memory, ctx: &Ctx, curia: usize, action: usize) -> GResult<Choice> {
    let tag = ctx.player.0 as usize;
    let influence = out(|o| Ok(ACTION_COST.call(m, [action, o, tag])?))?;
    let treasury = out(|o| Ok(ACTION_TREASURY_COST.call(m, [action, o, tag])?))?;
    let mut cost = Vec::new();
    if influence > 0 {
        cost.push(Amount::new(Resource::PapalInfluence, whole(influence)));
    }
    if treasury > 0 {
        cost.push(Amount::new(Resource::CuriaTreasury, whole(treasury)));
    }
    let mut reasons = Vec::new();
    if !conditions::holds(m, action + ACTION_ALLOW, ctx.player, 0)? {
        reasons.extend(conditions::failing(m, action + ACTION_ALLOW, ctx.player, 0)?);
        if reasons.is_empty() {
            reasons.push(line(m, "PAPAL_NOT_ALLOW", 0.0)?);
        }
    }
    if ctx.country.papal_influence(m)? < influence {
        reasons.push(line(m, "PAPAL_NOT_ENOUGH", whole(influence))?);
    }
    if treasury > 0 && m.i32(curia + CURIA_TREASURY)? < treasury {
        reasons.push(line(m, "PAPAL_CURIA_TREASURY_NOT_ENOUGH", whole(treasury))?);
    }
    Ok(if reasons.is_empty() { Choice::can(cost) } else { Choice::cannot(reasons, cost) })
}

/// A check of `(curia, tag, text)` and its cost.
fn checked(m: &Memory, ctx: &Ctx, curia: usize, check: GameFunction<3>, cost: Vec<Amount>) -> GResult<Choice> {
    let tag = ctx.player.0 as usize;
    let (may, reasons) = content::checked(m, |text| Ok(check.call(m, [curia, tag, text])?))?;
    Ok(if may { Choice::can(cost) } else { Choice::cannot(reasons, cost) })
}

fn council_choice(m: &Memory, ctx: &Ctx, curia: usize) -> GResult<Choice> {
    let price = out(|o| Ok(COUNCIL_PRICE.call(m, [curia, o])?))?;
    checked(m, ctx, curia, MAY_CALL_COUNCIL, vec![Amount::new(Resource::Ducats, whole(price))])
}

fn indulgence_choice(m: &Memory, ctx: &Ctx, curia: usize) -> GResult<Choice> {
    let price = out(|o| Ok(INDULGENCE_PRICE.call(m, [curia, o, ctx.player.0 as usize])?))?;
    checked(m, ctx, curia, MAY_BUY_INDULGENCE, vec![Amount::new(Resource::Ducats, whole(price))])
}

fn invest_choice(m: &Memory, ctx: &Ctx, curia: usize) -> GResult<Choice> {
    let cost = out(|o| Ok(INVEST_COST.call(m, [curia, o, ctx.player.0 as usize])?))?;
    checked(m, ctx, curia, MAY_INVEST, vec![Amount::new(Resource::PapalInfluence, whole(cost))])
}

fn bull_choice(m: &Memory, ctx: &Ctx, curia: usize, bull: usize) -> GResult<Choice> {
    let cost = match ctx.world.age(m)? {
        None => Vec::new(),
        Some(base) => {
            let thousandths = i64::from(m.i32(base.addr() + CURIA_BASE_VALUE)?) * i64::from(m.i32(m.at(BULL_COST_FACTOR))?) / 1000;
            vec![Amount::new(Resource::CuriaTreasury, thousandths as f64 / 1000.0)]
        }
    };
    let tag = ctx.player.0 as usize;
    let (may, mut reasons) = content::checked(m, |text| Ok(MAY_PICK_BULL.call(m, [curia, bull, tag, text])?))?;
    // The view heads the bull's conditions with a line of its own, which it
    // writes even when none of them fails.
    let header = content::name(m, "CURIA_GOLDEN_BULL_TRIGGER_DESC")?;
    reasons.retain(|line| *line != header);
    Ok(if may { Choice::can(cost) } else { Choice::cannot(reasons, cost) })
}

fn entry(action: &str, key: String, name: String, current: bool, choice: Choice) -> ReligionOption {
    ReligionOption { action: action.into(), key, name, current, province: None, choice }
}

/// What the papacy view offers the player, while its religion has a
/// papacy: the papal actions, while the curia is active; the council,
/// indulgence and investing; and the golden bulls.
pub fn options(m: &Memory, ctx: &Ctx) -> GResult<Vec<ReligionOption>> {
    let Some(PapacyContext { papacy, curia }) = papacy(m, ctx.country)? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    if m.u8(curia + CURIA_ACTIVE)? != 0 {
        for action in actions(m, ctx, papacy)? {
            let key = game_string::key(m, action + ACTION_KEY)?;
            out.push(entry("take_papal_action", key.clone(), content::name(m, &key)?, false, action_choice(m, ctx, curia, action)?));
        }
    }
    out.push(entry(
        "call_ecumenical_council",
        "call_ecumenical_council".into(),
        content::name(m, "CURIA_CALL_ECUMENICAL_COUNCIL_TITLE")?,
        false,
        council_choice(m, ctx, curia)?,
    ));
    out.push(entry("buy_indulgence", "buy_indulgence".into(), content::name(m, "CURIA_BUY_INDULGENCE_TITLE")?, false, indulgence_choice(m, ctx, curia)?));
    out.push(entry("invest_papal_influence", "invest_papal_influence".into(), content::name(m, "papal_influence")?, false, invest_choice(m, ctx, curia)?));
    let enacted = m.ptr(curia + CURIA_BULL)?;
    for (key, bull) in bulls(m)? {
        let name = content::name(m, &key)?;
        out.push(entry("pick_golden_bull", key, name, bull == enacted, bull_choice(m, ctx, curia, bull)?));
    }
    Ok(out)
}

/// Takes a papal action.
pub fn take_papal_action(Session { m, ctx, commands, .. }: Session, args::TakePapalAction { action: key }: args::TakePapalAction) -> GResult<()> {
    let PapacyContext { papacy, curia } = own_papacy(m, ctx.country)?;
    if m.u8(curia + CURIA_ACTIVE)? == 0 {
        return Err(content::checks::not_now("the curia is not active"));
    }
    for action in actions(m, &ctx, papacy)? {
        if game_string::key(m, action + ACTION_KEY)? == key {
            let index = m.i32(action + ACTION_INDEX)?;
            return action::carry_out(commands, &action_choice(m, &ctx, curia, action)?, "take this papal action", || Ok(papal_action_text(ctx.player, index)));
        }
    }
    Err(content::checks::not_found("papal action", &key))
}

/// Calls the ecumenical council.
pub fn call_ecumenical_council(Session { m, ctx, commands, .. }: Session, _: args::CallEcumenicalCouncil) -> GResult<()> {
    let curia = own_papacy(m, ctx.country)?.curia;
    action::carry_out(commands, &council_choice(m, &ctx, curia)?, "call the ecumenical council", || Ok(members_text("call_ecumenical_council", ctx.player)))
}

/// Buys indulgence.
pub fn buy_indulgence(Session { m, ctx, commands, .. }: Session, _: args::BuyIndulgence) -> GResult<()> {
    let curia = own_papacy(m, ctx.country)?.curia;
    action::carry_out(commands, &indulgence_choice(m, &ctx, curia)?, "buy indulgence", || Ok(members_text("buy_indulgence", ctx.player)))
}

/// Invests papal influence in the curia, as much as the view's button does.
pub fn invest_papal_influence(Session { m, ctx, commands, .. }: Session, _: args::InvestPapalInfluence) -> GResult<()> {
    let curia = own_papacy(m, ctx.country)?.curia;
    let amount = m.i32(m.at(INVEST_AMOUNT))?;
    action::carry_out(commands, &invest_choice(m, &ctx, curia)?, "invest papal influence", || Ok(invest_text(ctx.player, amount)))
}

/// Enacts a golden bull.
pub fn pick_golden_bull(Session { m, ctx, commands, .. }: Session, args::PickGoldenBull { bull: key }: args::PickGoldenBull) -> GResult<()> {
    let curia = own_papacy(m, ctx.country)?.curia;
    let Some((_, bull)) = bulls(m)?.into_iter().find(|(k, _)| *k == key) else {
        return Err(content::checks::not_found("golden bull", &key));
    };
    action::carry_out(commands, &bull_choice(m, &ctx, curia, bull)?, "enact this golden bull", || Ok(bull_text(ctx.player, &key)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_world::Tag;

    fn tag(letters: &[u8; 3]) -> Tag {
        let mut bytes = [0u8; 8];
        bytes[..3].copy_from_slice(letters);
        Tag(u64::from_le_bytes(bytes))
    }

    #[test]
    fn the_commands_name_the_country_and_what_they_do() {
        assert_eq!(papal_action_text(tag(b"FRA"), 1), r#"papacy_action_command={ country="FRA" id=1 }"#);
        assert_eq!(members_text("call_ecumenical_council", tag(b"FRA")), r#"call_ecumenical_council={ members={ dummy="FRA" } }"#);
        assert_eq!(members_text("buy_indulgence", tag(b"FRA")), r#"buy_indulgence={ members={ dummy="FRA" } }"#);
        assert_eq!(invest_text(tag(b"FRA"), 10), r#"invest_papal_influence_command={ country="FRA" index=10 }"#);
        assert_eq!(bull_text(tag(b"PAP"), "apostolicae_servitutis"), r#"pick_golden_bull={ members={ dummy="PAP" dummy="apostolicae_servitutis" } }"#);
    }
}
