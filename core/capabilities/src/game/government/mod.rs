//! Government: the player's government reforms and rank, adopting reforms
//! and raising the rank, through the game's own commands
//! (docs/game/countries/government.md, "Reforms" and "Rank"), and strengthening
//! the government with military points (docs/game/countries/power-spending.md,
//! "The country's other spendings").
mod factions;
mod mechanics;

use super::content::checks;
use super::{action, conditions, content, power, thousandths, Country, GResult, Session, Tag};
use factions::{boost_faction, factions};
use mechanics::{interact, mechanics};

use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::Point;
use eu4_harmony_remote::government::args;
use eu4_harmony_remote::{
    choices::{Amount, Choice, PowerKind, Resource},
    government::{Government, Reform, ReformTier},
};

use eu4_harmony_core_world::domain::governance::reforms::*;
pub fn points() -> Vec<Point> {
    let mut points = eu4_harmony_core_world::domain::governance::reforms_points();
    points.extend(mechanics::points());
    points.extend(factions::points());
    points
}

/// Whether the player can strengthen the government now, with the
/// button's reasons, and its cost.
fn strengthen_choice(m: &Memory, country: Country, player: Tag) -> GResult<Choice> {
    let cost = power::cost(m, player, STRENGTHEN, PowerKind::Mil, 0)?;
    let price = vec![Amount::new(Resource::Mil, cost as f64)];
    let (may, why) = game_string::written(m, |out| CAN_STRENGTHEN.call(m, [country.addr(), out]))?;
    Ok(if may & 0xff != 0 { Choice::can(price) } else { Choice::cannot(super::reasons(&why), price) })
}

/// The player's government object.
fn government(m: &Memory, country: Country) -> GResult<usize> {
    match country.government(m)? {
        0 => Err("the player has no government".to_string().into()),
        government => Ok(government),
    }
}

/// Whether the player can adopt `reform` in tier `tier`, which they have
/// `reached` or not, why not, and its cost.
fn choice(m: &Memory, country: Country, player: Tag, government: usize, tier: usize, reached: bool, reform: usize) -> GResult<Choice> {
    let key = reform + REFORM_KEY;
    let (can, cost) = if reached {
        (CAN_CHANGE.call(m, [country.addr(), key, 0])? & 0xff != 0, m.i32(m.at(CHANGE_COST))?)
    } else {
        let mut cost = 0i32;
        SELECT_COST.call(m, [government, &mut cost as *mut i32 as usize, tier])?;
        (CAN_SELECT.call(m, [country.addr(), key])? & 0xff != 0, cost)
    };
    let cost = vec![Amount::new(Resource::ReformProgress, thousandths(cost))];
    if can {
        return Ok(Choice::can(cost));
    }
    let mut reasons = conditions::failing(m, reform + POTENTIAL, player, 0)?;
    // A line the potential and the trigger share is written once.
    for line in conditions::failing(m, reform + TRIGGER, player, 0)? {
        if !reasons.contains(&line) {
            reasons.push(line);
        }
    }
    let progress = country.read_at::<i32>(m, REFORM_PROGRESS)?;
    if progress < cost_thousandths(&cost) {
        reasons.push(format!("the reform progress is {}, and this costs {}", thousandths(progress), cost[0].amount));
    }
    Ok(Choice::cannot(reasons, cost))
}

fn cost_thousandths(cost: &[Amount]) -> i32 {
    cost.first().map_or(0, |c| (c.amount * 1000.0).round() as i32)
}

/// The player's government: its type, rank, reform progress, and whether
/// they can raise the rank.
pub fn options(Session { m, ctx, .. }: Session) -> GResult<Government> {
    let government = government(m, ctx.country)?;
    let (can, reasons) = content::checked(m, |reasons| Ok(CAN_RAISE.call(m, [ctx.country.addr(), reasons])?))?;
    Ok(Government {
        government: game_string::key(m, m.ptr(government + TYPE)? + TYPE_KEY)?,
        rank: ctx.country.read_at::<i32>(m, RANK)?.max(0) as u32,
        reform_progress: thousandths(ctx.country.read_at::<i32>(m, REFORM_PROGRESS)?),
        reforms_adopted: adopted(m, government)?.into_iter().map(|r| Ok(game_string::key(m, r + REFORM_KEY)?)).collect::<GResult<_>>()?,
        raise_rank: if can { Choice::can(Vec::new()) } else { Choice::cannot(reasons, Vec::new()) },
        strengthen: strengthen_choice(m, ctx.country, ctx.player)?,
    })
}

/// The government view's reforms, tier by tier.
pub fn reforms(Session { m, ctx, .. }: Session) -> GResult<Vec<ReformTier>> {
    let government = government(m, ctx.country)?;
    let adopted = adopted(m, government)?;
    let mut listed = Vec::new();
    for (tier, (key, reforms)) in tiers(m, government)?.into_iter().enumerate() {
        let reached = reforms.iter().any(|r| adopted.contains(r));
        let mut offered = Vec::new();
        for reform in reforms {
            let has = adopted.contains(&reform);
            if !has && !conditions::holds(m, reform + POTENTIAL, ctx.player, 0)? {
                continue;
            }
            let name = game_string::key(m, reform + REFORM_KEY)?;
            offered.push(Reform {
                name: content::name(m, &name)?,
                reform: name,
                adopted: has,
                choice: if has { Choice::cannot(Vec::new(), Vec::new()) } else { choice(m, ctx.country, ctx.player, government, tier, reached, reform)? },
            });
        }
        listed.push(ReformTier { tier: key, reached, reforms: offered });
    }
    Ok(listed)
}

/// Adopts a reform for the player, as its button does.
pub fn adopt_reform(Session { m, ctx, commands, .. }: Session, args::AdoptReform { reform: key }: args::AdoptReform) -> GResult<()> {
    let government = government(m, ctx.country)?;
    let adopted = adopted(m, government)?;
    for (tier, (_, reforms)) in tiers(m, government)?.into_iter().enumerate() {
        let Some(&reform) = reforms.iter().find(|&&r| game_string::key(m, r + REFORM_KEY).is_ok_and(|k| k == key)) else { continue };
        if adopted.contains(&reform) {
            return Err(checks::not_now(format!("the player has adopted the reform {key} already")));
        }
        let reached = reforms.iter().any(|r| adopted.contains(r));
        let choice = choice(m, ctx.country, ctx.player, government, tier, reached, reform)?;
        if !choice.can {
            return Err(action::not_allowed("adopt this reform", &choice.reasons));
        }
        let text = if reached { written_change(ctx.player, &key, tier) } else { written_select(ctx.player, &key) };
        return action::post(commands, &text, "adopt this reform");
    }
    Err(checks::not_found("government reform", &key))
}

/// Raises the player's government rank by one.
pub fn raise_rank(Session { m, ctx, commands, .. }: Session) -> GResult<()> {
    let (can, reasons) = content::checked(m, |reasons| Ok(CAN_RAISE.call(m, [ctx.country.addr(), reasons])?))?;
    if !can {
        return Err(action::not_allowed("raise the government rank", &reasons));
    }
    action::post(commands, &written_rank(ctx.player, ctx.country.read_at::<i32>(m, RANK)? + 1), "raise the government rank")
}

/// Strengthens the player's government, as the button does.
pub fn strengthen(Session { m, ctx, commands, .. }: Session) -> GResult<()> {
    action::allowed(&strengthen_choice(m, ctx.country, ctx.player)?, "strengthen the government")?;
    power::spend(commands, ctx.player, STRENGTHEN, PowerKind::Mil, 0, "strengthen the government")
}

crate::catalogue::bind! {
    eu4_harmony_remote::government: GovernmentRequest => GovernmentAnswer;
    Options => options;
    Reforms => reforms;
    AdoptReform => adopt_reform;
    RaiseRank => raise_rank;
    Strengthen => strengthen;
    Mechanics => mechanics;
    Interact => interact;
    Factions => factions;
    BoostFaction => boost_faction;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::As;

    fn fra() -> Tag {
        Tag(u64::from_le_bytes(*b"FRA\0\0\0\0\0"))
    }

    #[test]
    fn the_reform_commands_carry_their_members_in_order() {
        assert_eq!(written_select(fra(), "centralize_reform"), r#"select_government_reform={ members={ dummy="FRA" dummy="centralize_reform" } }"#);
        assert_eq!(
            written_change(fra(), "centralize_reform", 2),
            r#"change_to_government_reform={ members={ dummy="FRA" dummy="centralize_reform" dummy=2 dummy=no } }"#
        );
    }

    #[test]
    fn raising_the_rank_names_the_rank_reached() {
        assert_eq!(written_rank(fra(), 2), r#"government_rank_command={ country="FRA" value=2 prestige=yes }"#);
    }

    use crate::game::{
        buffers::{self, write_reason, Image, Object},
        commands::record,
        Caller, Fail, Status,
    };

    /// Whether the country may enact or change to the reform whose key is at
    /// `key`: those whose key starts with `ok`.
    extern "C" fn may(_: usize, key: usize) -> usize {
        game_string::key(&Memory { base: 0 }, key).unwrap().starts_with("ok").into()
    }

    /// What enacting a reform in the next tier costs: 50 progress.
    extern "C" fn select_cost(_: usize, out: *mut i32) -> usize {
        unsafe { *out = 50_000 };
        0
    }

    /// Whether the country may raise its rank: below rank 3.
    extern "C" fn may_raise(country: usize, reasons: usize) -> usize {
        if unsafe { *((country + RANK) as *const i32) } < 3 {
            return 1;
        }
        unsafe { write_reason(reasons, b"- highest rank") };
        0
    }

    /// A reform with `key`, its `potential` and `trigger` holding or not.
    fn reform(key: &str, potential: bool, trigger: bool) -> Object {
        Object::new(TRIGGER + 8).string(REFORM_KEY, key).u8(POTENTIAL, potential.into()).u8(TRIGGER, trigger.into())
    }

    /// France at `rank` with 30 reform progress, a monarchy of two tiers:
    /// `power`, where it has adopted `noble_rule` and may change to
    /// `ok_crown` but is not offered `secret_one`; and `law`, not reached,
    /// of `ok_courts`, and `merchant_rule`, which it may not enact.
    struct France {
        _image: Image,
        _objects: Vec<Object>,
        session: Session,
    }

    /// What a spending costs: 100 points.
    extern "C" fn hundred() -> usize {
        100
    }

    /// Whether the government may be strengthened: below rank 3, as this
    /// test arranges it.
    extern "C" fn may_strengthen(country: usize, text: usize) -> usize {
        if unsafe { *((country + RANK) as *const i32) } < 3 {
            return 1;
        }
        unsafe { write_reason(text, b"STR_GOV_ALREADY_MAX_LEGITIMACY") };
        0
    }

    fn france(rank: i32) -> France {
        let image = Image::new();
        image.conditions().localisation();
        image
            .function(CAN_SELECT.rva(), may as *const ())
            .function(CAN_CHANGE.rva(), may as *const ())
            .function(SELECT_COST.rva(), select_cost as *const ())
            .function(CAN_RAISE.rva(), may_raise as *const ())
            .function(CAN_STRENGTHEN.rva(), may_strengthen as *const ())
            .function(power::COST.rva(), hundred as *const ())
            .u64(power::NO_ID, 0)
            .i32(CHANGE_COST, 100_000);
        let [adopted, crown, secret, courts, merchants] = [
            reform("noble_rule", true, true),
            reform("ok_crown", true, true),
            reform("secret_one", false, true),
            reform("ok_courts", true, true),
            reform("merchant_rule", true, false),
        ];
        let power =
            Object::new(TIER_REFORMS + 0x18).string(TIER_KEY, "power").game_array(TIER_REFORMS, &[adopted.at() as u64, crown.at() as u64, secret.at() as u64]);
        let law = Object::new(TIER_REFORMS + 0x18).string(TIER_KEY, "law").game_array(TIER_REFORMS, &[courts.at() as u64, merchants.at() as u64]);
        let kind = Object::new(TIERS + 0x18).string(TYPE_KEY, "monarchy").game_array(TIERS, &[power.at() as u64, law.at() as u64]);
        let block = Object::new(16).u64(0, adopted.at() as u64);
        let map = Object::new(8).u64(0, block.at() as u64);
        let stack = STACK;
        let government = Object::new(STACK + STACK_COUNT + 8)
            .u64(TYPE, kind.at() as u64)
            .u64(stack + STACK_MAP, map.at() as u64)
            .u64(stack + STACK_MAP_SIZE, 1)
            .u64(stack + STACK_FIRST, 0)
            .u64(stack + STACK_COUNT, 1);
        let country = Object::country(fra(), REFORM_PROGRESS + 4).u64(Country::GOVERNMENT, government.at() as u64).i32(RANK, rank).i32(REFORM_PROGRESS, 30_000);
        let countries = Object::countries(&[&country]);
        let session = buffers::session(image.memory(), 0, fra(), country.at(), countries.at(), Caller::Remote(As::Player));
        France {
            _image: image,
            _objects: vec![adopted, crown, secret, courts, merchants, power, law, kind, block, map, government, country, countries],
            session,
        }
    }

    fn refused(result: GResult<()>) -> (Status, String) {
        let Err(Fail { status, message }) = result else { panic!("{result:?} was posted") };
        (status, message)
    }

    #[test]
    fn the_government_is_strengthened_with_the_button_s_spending_or_refused_with_its_reasons() {
        let france = france(2);
        assert_eq!(options(france.session).unwrap().strengthen, Choice::can(vec![Amount::new(Resource::Mil, 100.0)]));
        strengthen(france.session).unwrap();
        assert_eq!(record::posted(), [r#"spend_power_command={ country="FRA" power={ category=35 skill=2 } }"#]);
        let most = self::france(3);
        assert_eq!(options(most.session).unwrap().strengthen.reasons, ["STR_GOV_ALREADY_MAX_LEGITIMACY"]);
        assert_eq!(refused(strengthen(most.session)), (Status::Rejected, "STR_GOV_ALREADY_MAX_LEGITIMACY".into()));
        assert!(record::posted().is_empty());
    }

    #[test]
    fn the_government_says_its_type_rank_progress_reforms_and_rank_choice() {
        let government = options(france(2).session).unwrap();
        assert_eq!((government.government.as_str(), government.rank, government.reform_progress), ("monarchy", 2, 30.0));
        assert_eq!(government.reforms_adopted, ["noble_rule"]);
        assert!(government.raise_rank.can);
        let highest = options(france(3).session).unwrap();
        assert_eq!(highest.raise_rank.reasons, ["highest rank"]);
    }

    #[test]
    fn the_view_offers_each_tier_s_potential_reforms_with_their_costs_and_reasons() {
        let tiers = reforms(france(2).session).unwrap();
        let summary: Vec<_> = tiers
            .iter()
            .map(|t| (t.tier.as_str(), t.reached, t.reforms.iter().map(|r| (r.reform.as_str(), r.adopted, r.choice.can)).collect::<Vec<_>>()))
            .collect();
        assert_eq!(
            summary,
            [
                ("power", true, vec![("noble_rule", true, false), ("ok_crown", false, true)]),
                ("law", false, vec![("ok_courts", false, true), ("merchant_rule", false, false)]),
            ]
        );
        assert_eq!(tiers[0].reforms[1].choice.cost, [Amount::new(Resource::ReformProgress, 100.0)]);
        assert_eq!(tiers[1].reforms[0].choice.cost, [Amount::new(Resource::ReformProgress, 50.0)]);
        assert_eq!(tiers[1].reforms[1].choice.reasons, ["unmet", "the reform progress is 30, and this costs 50"]);
        assert_eq!(tiers[0].reforms[1].name, "ok_crown");
    }

    #[test]
    fn a_reform_is_enacted_in_the_next_tier_or_changed_to_in_a_reached_one() {
        let france = france(2);
        adopt_reform(france.session, args::AdoptReform { reform: "ok_crown".into() }).unwrap();
        adopt_reform(france.session, args::AdoptReform { reform: "ok_courts".into() }).unwrap();
        raise_rank(france.session).unwrap();
        assert_eq!(
            record::posted(),
            [
                r#"change_to_government_reform={ members={ dummy="FRA" dummy="ok_crown" dummy=0 dummy=no } }"#,
                r#"select_government_reform={ members={ dummy="FRA" dummy="ok_courts" } }"#,
                r#"government_rank_command={ country="FRA" value=3 prestige=yes }"#,
            ]
        );
    }

    #[test]
    fn a_reform_adopted_unknown_or_not_allowed_and_a_rank_too_high_are_refused() {
        let france = france(3);
        assert_eq!(
            refused(adopt_reform(france.session, args::AdoptReform { reform: "noble_rule".into() })),
            (Status::Rejected, "the player has adopted the reform noble_rule already".into())
        );
        assert_eq!(
            refused(adopt_reform(france.session, args::AdoptReform { reform: "merchant_rule".into() })),
            (Status::Rejected, "unmet\nthe reform progress is 30, and this costs 50".into())
        );
        assert_eq!(refused(adopt_reform(france.session, args::AdoptReform { reform: "no_such".into() })).0, Status::NotFound);
        assert_eq!(refused(raise_rank(france.session)), (Status::Rejected, "highest rank".into()));
        assert!(record::posted().is_empty());
    }
}
