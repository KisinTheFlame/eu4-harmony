//! Cultures: the player's primary culture and the cultures it accepts, as
//! the government view's cultures window lists them, and its select,
//! promote and demote buttons, each a use of diplomatic power the spend_power
//! command carries (docs/game/countries/power-spending.md, "Cultures").
use super::{action, commands, content::checks, geography, power, thousandths, Ctx, GResult, Session, Tag};

use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{Culture, PtrVec};

use eu4_harmony_remote::cultures::args;
use eu4_harmony_remote::{
    choices::{Amount, Choice, PowerKind, Resource},
    cultures::{CultureAction, CultureActionKind, CultureEntry, Cultures, Slots},
};

use eu4_harmony_core_world::domain::governance::cultures::*;
pub use eu4_harmony_core_world::domain::governance::cultures_points as points;

/// The cultures of the game, by their index.
fn all(m: &Memory) -> GResult<Vec<Culture>> {
    let database = DATABASE.call(m, [])?;
    let Some(list) = database.checked_add(ALL).and_then(PtrVec::<Culture>::from_addr) else {
        return Err("cultures database address overflow".to_string().into());
    };
    Ok(list.read(m, 10_000)?)
}

/// A culture's content key.
fn key(m: &Memory, culture: Culture) -> GResult<String> {
    let token = culture.token(m)?;
    commands::type_name(m, token).ok_or_else(|| format!("culture token {token:#x} has no name").into())
}

/// The culture whose content key is `name`.
fn named(m: &Memory, name: &str) -> GResult<Culture> {
    for culture in all(m)? {
        if key(m, culture).is_ok_and(|k| k == name) {
            return Ok(culture);
        }
    }
    Err(checks::not_found("culture", name))
}

/// What a button's spending for `culture` costs the player, in diplomatic
/// points.
fn cost(m: &Memory, player: Tag, kind: i32, culture: Culture) -> GResult<Vec<Amount>> {
    let points = power::Spending::new(m, kind, PowerKind::Dip, m.i32(culture.addr() + culture::INDEX)?)?.cost(m, player)?;
    Ok(vec![Amount::new(Resource::Dip, f64::from(points))])
}

/// Whether the player can press the button `action` for `culture` now, with
/// the game's reasons and its cost.
fn choice(m: &Memory, ctx: &Ctx, culture: Culture, action: CultureActionKind) -> GResult<Choice> {
    let (kind, country) = (spending(action), ctx.country.addr());
    let cost = cost(m, ctx.player, kind, culture)?;
    let (yes, text) = game_string::written(m, |t| match action {
        CultureActionKind::SetPrimary => MAY_SET_PRIMARY.call(m, [country, culture.addr(), t]),
        CultureActionKind::Promote => MAY_PROMOTE.call(m, [country, culture.addr(), t, 0]),
        CultureActionKind::Demote => MAY_DEMOTE.call(m, [country, culture.addr(), t]),
    })?;
    if yes & 0xff != 0 {
        return Ok(Choice::can(cost));
    }
    let mut reasons = super::reasons(&text);
    // The primary culture's check ends with the line telling the price
    // (`SET_PRIMARY_CULTURE_COST`) whether it allows or not: not a reason.
    if action == CultureActionKind::SetPrimary {
        reasons.pop();
    }
    Ok(Choice::cannot(reasons, cost))
}

/// The buttons the window shows for a culture: select for every one but the
/// primary culture, promote for one not accepted, demote for an accepted one.
fn buttons(primary: bool, accepted: bool) -> Vec<CultureActionKind> {
    let mut out = Vec::new();
    if !primary {
        out.push(CultureActionKind::SetPrimary);
        out.push(if accepted { CultureActionKind::Demote } else { CultureActionKind::Promote });
    }
    out
}

/// The development of each culture among the player's provinces, in
/// thousandths, by culture.
fn development(m: &Memory, ctx: &Ctx) -> GResult<Vec<(Culture, i64)>> {
    let mut out: Vec<(Culture, i64)> = Vec::new();
    for prov in geography::provinces_owned_by(m, ctx.world, ctx.player)? {
        let Some(culture) = prov.culture(m)? else {
            continue;
        };
        let dev = i64::from(prov.base_tax(m)?) + i64::from(prov.base_production(m)?) + i64::from(prov.base_manpower(m)?);
        match out.iter_mut().find(|(c, _)| *c == culture) {
            Some((_, total)) => *total += dev,
            None => out.push((culture, dev)),
        }
    }
    Ok(out)
}

/// The player's cultures and what the cultures window offers.
pub fn options(Session { m, ctx, .. }: Session) -> GResult<Cultures> {
    let primary = ctx.country.primary_culture(m)?;
    let promoted = promoted(m, ctx.country)?;
    let mut developed = development(m, &ctx)?;
    developed.sort_by_key(|&(_, dev)| std::cmp::Reverse(dev));
    // The primary culture, the promoted ones, then the rest by development.
    let mut listed: Vec<Culture> = Vec::new();
    for culture in primary.into_iter().chain(promoted.iter().copied()).chain(developed.iter().map(|(c, _)| *c)) {
        if !listed.contains(&culture) {
            listed.push(culture);
        }
    }
    let cultures = listed
        .into_iter()
        .map(|culture| {
            let is_primary = Some(culture) == primary;
            let accepted = accepts(m, ctx.country, culture)?;
            let actions = buttons(is_primary, accepted)
                .into_iter()
                .map(|action| Ok(CultureAction { action, choice: choice(m, &ctx, culture, action)? }))
                .collect::<GResult<Vec<_>>>()?;
            let dev = developed.iter().find(|(c, _)| *c == culture).map_or(0, |(_, d)| *d);
            Ok(CultureEntry {
                culture: key(m, culture)?,
                name: game_string::shown(m, culture.addr() + culture::NAME)?,
                development: thousandths(dev as i32),
                primary: is_primary,
                accepted,
                actions,
            })
        })
        .collect::<GResult<Vec<_>>>()?;
    Ok(Cultures {
        primary: primary.map(|c| key(m, c)).transpose()?,
        accepted: promoted.iter().map(|&c| key(m, c)).collect::<GResult<_>>()?,
        slots: Slots { used: m.i32(ctx.country.addr() + SLOTS_USED)?, max: SLOTS_MAX.call(m, [ctx.country.addr(), 0])? as i32 },
        cultures,
    })
}

/// Presses the button `action` for the culture named `name`, as the window
/// does once the player confirms.
fn press(Session { m, ctx, commands, .. }: Session, name: &str, action: CultureActionKind) -> GResult<()> {
    let culture = named(m, name)?;
    let primary = Some(culture) == ctx.country.primary_culture(m)?;
    let accepted = accepts(m, ctx.country, culture)?;
    if !buttons(primary, accepted).contains(&action) {
        return Err(checks::not_now(refusal(name, action, primary)));
    }
    let choice = choice(m, &ctx, culture, action)?;
    let index = m.i32(culture.addr() + culture::INDEX)?;
    action::carry_out(commands, &choice, doing(action), || Ok(written(ctx.player, action, index)))
}

fn doing(action: CultureActionKind) -> &'static str {
    match action {
        CultureActionKind::SetPrimary => "make this culture the primary one",
        CultureActionKind::Promote => "promote this culture",
        CultureActionKind::Demote => "demote this culture",
    }
}

/// Why the window shows no such button for the culture: the framework's
/// own words, the game giving none.
fn refusal(name: &str, action: CultureActionKind, primary: bool) -> String {
    match (action, primary) {
        (_, true) => format!("{name} is the player's primary culture"),
        (CultureActionKind::Promote, false) => format!("the player accepts {name} already"),
        _ => format!("the player does not accept {name}"),
    }
}

pub fn set_primary(session: Session, args::SetPrimary { culture }: args::SetPrimary) -> GResult<()> {
    press(session, &culture, CultureActionKind::SetPrimary)
}

pub fn promote(session: Session, args::Promote { culture }: args::Promote) -> GResult<()> {
    press(session, &culture, CultureActionKind::Promote)
}

pub fn demote(session: Session, args::Demote { culture }: args::Demote) -> GResult<()> {
    press(session, &culture, CultureActionKind::Demote)
}

crate::catalogue::bind! {
    eu4_harmony_remote::cultures: CultureRequest => CultureAnswer;
    Options => options;
    SetPrimary => set_primary;
    Promote => promote;
    Demote => demote;
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRA: Tag = Tag(0x0100_0042_0041_5246);

    #[test]
    fn each_button_posts_its_spending_with_the_culture_s_index() {
        assert_eq!(written(FRA, CultureActionKind::SetPrimary, 12), r#"spend_power_command={ country="FRA" power={ data=12 category=32 skill=1 } }"#);
        assert_eq!(written(FRA, CultureActionKind::Promote, 7), r#"spend_power_command={ country="FRA" power={ data=7 category=33 skill=1 } }"#);
        assert_eq!(written(FRA, CultureActionKind::Demote, 0), r#"spend_power_command={ country="FRA" power={ category=34 skill=1 } }"#);
    }

    #[test]
    fn the_window_shows_promote_or_demote_and_select_but_for_the_primary_culture() {
        assert_eq!(buttons(true, true), Vec::<CultureActionKind>::new());
        assert_eq!(buttons(false, true), [CultureActionKind::SetPrimary, CultureActionKind::Demote]);
        assert_eq!(buttons(false, false), [CultureActionKind::SetPrimary, CultureActionKind::Promote]);
    }

    #[test]
    fn a_button_the_window_does_not_show_is_refused_in_the_framework_s_words() {
        assert_eq!(refusal("castilian", CultureActionKind::Demote, true), "castilian is the player's primary culture");
        assert_eq!(refusal("castilian", CultureActionKind::Promote, false), "the player accepts castilian already");
        assert_eq!(refusal("castilian", CultureActionKind::Demote, false), "the player does not accept castilian");
    }
}
