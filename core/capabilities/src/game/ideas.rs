//! Ideas: the idea groups of the ideas view, taking one, buying its ideas
//! and abandoning it, through the game's own commands
//! (docs/game/countries/government.md, "Ideas").
use super::commands::{write, Block};
use super::content::checks;
use super::{action, conditions, content, power, Country, GResult, Session, Tag};
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::Point;
use eu4_harmony_remote::ideas::args;
use eu4_harmony_remote::{
    choices::{Amount, Choice, Resource},
    ideas::IdeaGroupOption,
};

use eu4_harmony_core_world::domain::development::ideas::*;

// Shared dependency points are registered by the development domain.
pub fn points() -> Vec<Point> {
    Vec::new()
}

fn category(category: u32) -> (&'static str, Resource) {
    match category {
        1 => ("dip", Resource::Dip),
        2 => ("mil", Resource::Mil),
        _ => ("adm", Resource::Adm),
    }
}

/// Whether the player can buy `idea` of `group`, why not, and its cost.
fn buy_choice(m: &Memory, country: Country, player: Tag, group: &Group, idea: usize) -> GResult<Choice> {
    let mut spending = power::Spending::new(m, BUY_IDEA, power_of(group.category), idea_index(m, idea)? as i32)?;
    let cost = spending.cost(m, player)?;
    let cost = vec![Amount::new(category(group.category).1, cost as f64)];
    if spending.allowed(m, player)? {
        return Ok(Choice::can(cost));
    }
    let mut reasons = conditions::failing(m, group.handle.addr() + group::CAN_BUY, player, 0)?;
    let (kind, points, needed) = (category(group.category).0, power::points_of(m, country.addr(), power_of(group.category))?, cost[0].amount);
    if (points as f64) < needed {
        reasons.push(format!("buying it takes {needed} {kind} points, and the player has {points}"));
    }
    Ok(Choice::cannot(reasons, cost))
}

/// Whether the player can take `group`, and why not.
fn take_choice(m: &Memory, country: Country, player: Tag, group: &Group) -> GResult<Choice> {
    let allowed = GROUP_ALLOWED.call(m, [group.handle.addr(), player.0 as usize])? & 0xff != 0;
    let mut reasons = if allowed { Vec::new() } else { conditions::failing(m, group.handle.addr() + group::TRIGGER, player, 0)? };
    if SLOT_FREE.call(m, [country.addr()])? & 0xff == 0 {
        reasons.push("the player has no free idea group slot".to_string());
    }
    Ok(match reasons.is_empty() && allowed {
        true => Choice::can(Vec::new()),
        false => Choice::cannot(reasons, Vec::new()),
    })
}

/// The idea groups of the ideas view, those taken first.
pub fn list(Session { m, ctx, .. }: Session) -> GResult<Vec<IdeaGroupOption>> {
    let taken = taken(m, ctx.country)?;
    let mut groups: Vec<Group> = groups(m)?.into_iter().filter(|g| g.handle.free(m).ok() == Some(false)).collect();
    groups.sort_by_key(|g| taken.iter().position(|&(t, _)| t == Some(g.handle)).unwrap_or(usize::MAX));
    groups
        .iter()
        .map(|g| {
            let bought = taken.iter().find(|&&(t, _)| t == Some(g.handle)).map(|&(_, n)| n);
            let next = bought.and_then(|n| g.ideas.get(n as usize).copied());
            let (button, choice) = match (bought, next) {
                (None, _) => (Some("take_group"), take_choice(m, ctx.country, ctx.player, g)?),
                (Some(_), Some(idea)) => (Some("buy"), buy_choice(m, ctx.country, ctx.player, g, idea)?),
                (Some(_), None) => (None, Choice::cannot(Vec::new(), Vec::new())),
            };
            Ok(IdeaGroupOption {
                group: g.key.clone(),
                name: content::name(m, &g.key)?,
                category: category(g.category).0.to_string(),
                taken: bought.is_some(),
                ideas: bought.unwrap_or(0),
                of: g.ideas.len() as u32,
                button: button.map(str::to_string),
                next: next.map(|idea| game_string::key(m, idea + IDEA_KEY)).transpose()?,
                choice,
            })
        })
        .collect()
}

fn find(m: &Memory, key: &str) -> GResult<Group> {
    match groups(m)?.into_iter().find(|g| g.key == key && g.handle.free(m).ok() == Some(false)) {
        Some(group) => Ok(group),
        None => Err(checks::not_found("idea group", key)),
    }
}

/// The add and abandon commands: the country and the group by its key.
fn written(command: &str, country: Tag, group: &str) -> String {
    write(command, Block::new().tag("country", country.letters()).quoted("idea_group", group))
}

/// The spend command for buying the idea at `index` of the database, its
/// kind of monarch points `skill`; the game leaves `data` out when it is 0.
fn written_buy(country: Tag, index: u32, skill: u32) -> String {
    let power = if index == 0 { Block::new() } else { Block::new().word("data", index) };
    let power = power.word("category", BUY_IDEA).word("skill", skill);
    write("spend_power_command", Block::new().tag("country", country.letters()).block("power", power))
}

/// Takes an idea group for the player, as its button does.
pub fn take_group(Session { m, ctx, commands, .. }: Session, args::TakeGroup { group: key }: args::TakeGroup) -> GResult<()> {
    let group = find(m, &key)?;
    if taken(m, ctx.country)?.iter().any(|&(t, _)| t == Some(group.handle)) {
        return Err(checks::not_now(format!("the player has taken the idea group {key} already")));
    }
    let choice = take_choice(m, ctx.country, ctx.player, &group)?;
    if !choice.can {
        return Err(action::not_allowed("take this idea group", &choice.reasons));
    }
    action::post(commands, &written("add_idea_group", ctx.player, &key), "take this idea group")
}

/// Buys the next idea of an idea group the player has taken.
pub fn buy(Session { m, ctx, commands, .. }: Session, args::Buy { group: key }: args::Buy) -> GResult<()> {
    let group = find(m, &key)?;
    let Some(&(_, bought)) = taken(m, ctx.country)?.iter().find(|&&(t, _)| t == Some(group.handle)) else {
        return Err(checks::not_now(format!("the player has not taken the idea group {key}")));
    };
    let Some(&idea) = group.ideas.get(bought as usize) else {
        return Err(checks::not_now(format!("every idea of {key} is bought")));
    };
    let choice = buy_choice(m, ctx.country, ctx.player, &group, idea)?;
    if !choice.can {
        return Err(action::not_allowed("buy this idea", &choice.reasons));
    }
    action::post(commands, &written_buy(ctx.player, idea_index(m, idea)?, group.category), "buy this idea")
}

/// Abandons an idea group the player has taken.
pub fn abandon_group(Session { m, ctx, commands, .. }: Session, args::AbandonGroup { group: key }: args::AbandonGroup) -> GResult<()> {
    let group = find(m, &key)?;
    if !taken(m, ctx.country)?.iter().any(|&(t, _)| t == Some(group.handle)) {
        return Err(checks::not_now(format!("the player has not taken the idea group {key}")));
    }
    action::post(commands, &written("abandon_idea_group", ctx.player, &key), "abandon this idea group")
}

crate::catalogue::bind! {
    eu4_harmony_remote::ideas: IdeaRequest => IdeaAnswer;
    List => list;
    TakeGroup => take_group;
    Buy => buy;
    AbandonGroup => abandon_group;
}

#[cfg(test)]
mod tests {
    use crate::game::As;
    use super::{written, written_buy, Tag};

    fn fra() -> Tag {
        Tag(u64::from_le_bytes(*b"FRA\0\0\0\0\0"))
    }

    #[test]
    fn the_commands_name_the_country_and_the_group() {
        assert_eq!(written("add_idea_group", fra(), "defensive_ideas"), r#"add_idea_group={ country="FRA" idea_group="defensive_ideas" }"#);
    }

    #[test]
    fn buying_an_idea_spends_power_on_it_by_its_index() {
        assert_eq!(written_buy(fra(), 89, 2), r#"spend_power_command={ country="FRA" power={ data=89 category=0 skill=2 } }"#);
        assert_eq!(written_buy(fra(), 0, 0), r#"spend_power_command={ country="FRA" power={ category=0 skill=0 } }"#);
    }

    use super::*;
    use crate::game::{
        buffers::{self, Image, Object},
        commands::record,
        Caller, Fail, Status,
    };
    use eu4_harmony_core_native::objects::IdeaGroup;

    /// France, of the idea groups `defensive_ideas` and `trade_ideas`, of
    /// two ideas each, the first taken with `bought` of them bought; the
    /// groups' database a global of the game's. Runs `action` over its
    /// session.
    fn france(bought: i32, action: impl FnOnce(Session) -> GResult<()>) -> GResult<()> {
        let image = Image::new();
        let group = |key: &str| Object::new(0x600).string(group::KEY, key).vector(IdeaGroup::IDEAS, &[1, 2]);
        let (defensive, trade) = (group("defensive_ideas"), group("trade_ideas"));
        let database = Object::new(GROUPS + 0x10).vector(GROUPS, &[defensive.at() as u64, trade.at() as u64]);
        image.u64(DATABASE, database.at() as u64);
        let entry = Object::new(Country::IDEA_GROUP_SIZE).u64(0, defensive.at() as u64).i32(Country::IDEA_GROUP_COUNT, bought);
        let end = (entry.at() + Country::IDEA_GROUP_SIZE) as u64;
        let country = Object::country(fra(), Country::IDEA_GROUPS + 0x10).points_to(Country::IDEA_GROUPS, entry).u64(Country::IDEA_GROUPS + 8, end);
        let countries = Object::countries(&[&country]);
        let result = action(buffers::session(image.memory(), 0, fra(), country.at(), countries.at(), Caller::Remote(As::Player)));
        drop((defensive, trade, database, country, countries, image));
        result
    }

    fn refused(result: GResult<()>) -> (Status, String) {
        let Err(Fail { status, message }) = result else { panic!("the action was carried out") };
        (status, message)
    }

    #[test]
    fn an_idea_group_is_abandoned_only_when_taken_and_refusals_say_why() {
        let group = |key: &str| key.to_string();
        france(0, |s| abandon_group(s, args::AbandonGroup { group: group("defensive_ideas") })).unwrap();
        assert_eq!(record::posted(), [r#"abandon_idea_group={ country="FRA" idea_group="defensive_ideas" }"#]);
        let refusals = [
            refused(france(0, |s| abandon_group(s, args::AbandonGroup { group: group("trade_ideas") }))),
            refused(france(0, |s| take_group(s, args::TakeGroup { group: group("defensive_ideas") }))),
            refused(france(0, |s| buy(s, args::Buy { group: group("trade_ideas") }))),
            refused(france(2, |s| buy(s, args::Buy { group: group("defensive_ideas") }))),
            refused(france(0, |s| take_group(s, args::TakeGroup { group: group("flying_ideas") }))),
        ];
        assert_eq!(
            refusals,
            [
                (Status::Rejected, "the player has not taken the idea group trade_ideas".into()),
                (Status::Rejected, "the player has taken the idea group defensive_ideas already".into()),
                (Status::Rejected, "the player has not taken the idea group trade_ideas".into()),
                (Status::Rejected, "every idea of defensive_ideas is bought".into()),
                (Status::NotFound, "no idea group \"flying_ideas\" for the player".into()),
            ]
        );
        assert!(record::posted().is_empty());
    }
}
