use super::*;
use crate::economy::{localized, Value};
use crate::{
    domain::{internal::missionaries, CheckedCall},
    power::Spending,
};
use eu4_harmony_core_native::objects::Construction;
use std::ffi::CStr;
use Action::*;

static CORE_COST: CheckedCall<4> = CheckedCall::direct(0x137b93b, "e8 40 5a fe ff", "Core price breakdown");
pub(super) static CORE_MONTHS: CheckedCall<2> = CheckedCall::direct(0x137baf8, "e8 b3 5c 00 ff", "Months to make a core");
static TRIBAL: CheckedCall<3> = CheckedCall::direct(0x137b847, "e8 a4 ab 59 ff", "Tribal land requirements");
static DEPLETION: CheckedCall<4> = CheckedCall::direct(0xa2964b, "e8 10 8e fe ff", "Gold depletion chance after development");
const GOLD_THRESHOLD: usize = 0x233da84;
static CULTURE_MONTHS: CheckedCall<3> = CheckedCall::direct(0x137b724, "e8 07 fe 00 ff", "Months to change culture");
static RETURN_TEXT: CheckedCall<2> = CheckedCall::direct(0x137bead, "e8 3e 32 68 ff", "Return province description");

pub(in crate::domain) static DEVELOP: CheckedCall<5> = CheckedCall::direct(0xa28f6a, "e8 51 df 9b ff", "development requirements");
static EXPLOIT: CheckedCall<4> = CheckedCall::direct(0x137b2e4, "e8 67 c0 08 ff", "exploit development requirements");
static CORE: CheckedCall<6> = CheckedCall::direct(0x137b9eb, "e8 40 6f 00 ff", "core requirements");
static RAISE: CheckedCall<3> = CheckedCall::direct(0x137bdea, "e8 d1 03 06 ff", "raise autonomy");
static LOWER: CheckedCall<3> = CheckedCall::direct(0x137bdb6, "e8 45 0c 06 ff", "lower autonomy");
static STATE: CheckedCall<3> = CheckedCall::direct(0x134c601, "e8 ea 6e 0a ff", "make a state");
static TERRITORY: CheckedCall<3> = CheckedCall::direct(0x134c6ad, "e8 1e 75 0a ff", "abandon a state");

const IN_TRANSIT: usize = 0xc0;
const SETTLER_CHANCE: usize = 0xc8;
pub(super) const RECALL_TIP: usize = 0xe0;
const SIBERIAN_FRONTIER: usize = 0xec;
static COLONIST: CheckedCall<1> = CheckedCall::direct(0xe321c6, "e8 65 98 be ff", "colonist in province");
static SEND: CheckedCall<2> = CheckedCall::direct(0xe35616, "e8 d5 91 51 ff", "send a colonist");
static REASONS: CheckedCall<4> = CheckedCall::direct(0xe35630, "e8 5b 92 51 ff", "colonial range and requirements");
static THIRD_ROME: CheckedCall<0> = CheckedCall::direct(0xe331ac, "e8 af 23 b4 ff", "Third Rome enabled for Siberian frontier");
static MAY_FRONTIER: CheckedCall<4> = CheckedCall::direct(0xe331f9, "e8 72 17 5d ff", "Siberian frontier eligibility and tooltip");
static BARRAGE: CheckedCall<3> = CheckedCall::direct(0x13b17f1, "e8 fa 1a 05 ff", "artillery barrage");
static NAVAL: CheckedCall<3> = CheckedCall::direct(0x13b1865, "e8 56 20 05 ff", "naval barrage");
static ASSAULT: CheckedCall<3> = CheckedCall::direct(0x13b177d, "e8 ee f8 fc fe", "fort assault");
static SORTIE: CheckedCall<3> = CheckedCall::direct(0x13b1ba1, "e8 0a a8 fd fe", "fort sortie");

pub(super) fn points() -> Vec<Point> {
    vec![
        CORE_COST.point(),
        CORE_MONTHS.point(),
        TRIBAL.point(),
        DEPLETION.point(),
        CULTURE_MONTHS.point(),
        RETURN_TEXT.point(),
        Point::keep(0xa2962a, "3b 05 54 44 91 01", "Production needed for gold depletion").uses(&[GOLD_THRESHOLD]),
        DEVELOP.point(),
        EXPLOIT.point(),
        CORE.point(),
        RAISE.point(),
        LOWER.point(),
        STATE.point(),
        TERRITORY.point(),
        Point::keep(0xe321dd, "ff 92 c0 00 00 00", "colonist travel status").uses(&[IN_TRANSIT]),
        Point::keep(0xe32237, "4c 8b 89 c8 00 00 00", "colony settler chance").uses(&[SETTLER_CHANCE]),
        Point::keep(0xe35832, "4c 8b 81 e0 00 00 00", "Colonist recall tooltip").uses(&[RECALL_TIP]),
        COLONIST.point(),
        SEND.point(),
        REASONS.point(),
        THIRD_ROME.point(),
        MAY_FRONTIER.point(),
        Point::keep(0xe331c5, "ba ec 00 00 00", "Siberian frontier country modifier").uses(&[SIBERIAN_FRONTIER]),
        BARRAGE.point(),
        NAVAL.point(),
        ASSAULT.point(),
        SORTIE.point(),
    ]
}
pub(super) fn spend(actor: Tag, id: ProvinceId, category: usize, skill: usize) -> String {
    let power = Block::new().word("data", id.get()).word("category", category).word("skill", skill);
    write("spend_power_command", Block::new().tag("country", actor.letters()).block("power", power))
}

fn heading(m: &Memory, key: &CStr) -> GResult<Vec<u8>> {
    let title = game_string::localized(m, key.as_ptr() as usize)?;
    Ok([b"\xa7Y".as_slice(), &title, b"\xa7!\n"].concat())
}

// The province wrappers obtain the viewer from the interface. Use the
// same two country calls with the viewer of this publication instead.
fn improve(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page, kind: usize) -> GResult<()> {
    let c = ctx.country.addr();
    let mut may = false;
    let tip = tooltip(m, |out| {
        may = DEVELOP.target().call(m, [c, p.addr(), kind, out, 0])? as u8 != 0;
        if may {
            let mut cost = 0i32;
            let mut base = 0i32;
            reads::IMPROVE.target().call(m, [c, &raw mut cost as usize, p.addr(), kind, out + game_string::OBJECT, &raw mut base as usize])?;
        }
        Ok(0)
    })?;
    let mut main = Vec::new();
    if kind == 1 {
        if let Some(good) = p.trade_good(m)? {
            if crate::domain::development::TRADE_GOOD_IS_GOLD.target().call(m, [good.addr()])? as u8 != 0 {
                let production = crate::domain::development(m, p)?.production;
                if production >= m.i32(m.at(GOLD_THRESHOLD))? {
                    let mut chance = 0i32;
                    let extra = 1000i32;
                    DEPLETION.target().call(m, [p.addr(), &raw mut chance as usize, 0, &raw const extra as usize])?;
                    if chance > 0 {
                        main = game_string::localized_with(
                            m,
                            c"GOLD_DEPLETE_WARNING".as_ptr() as usize,
                            &[(c"PROD", ((production + extra) / 1000).to_string().as_bytes()), (c"CHANCE", reads::decimal(chance, 2).as_bytes())],
                        )?;
                    }
                }
            }
        }
    }
    main.extend(tip.main.as_bytes());
    let allowed = may && Spending::about_province(m, 7, p.addr(), kind)?.allowed(m, page.actor)?;
    page.choice_pair(Improve(kind as u8), main, tip.delayed.as_bytes(), allowed.then(|| spend(page.actor, page.province, 7, kind)))
}

pub(super) fn culture_tip(m: &Memory, ctx: &Ctx, p: Province, reasons: Vec<u8>) -> GResult<Tip> {
    use crate::domain::{governance::cultures::culture, internal::scales::ESTATES};
    let mut main = heading(m, c"CHANGE_CULTURE")?;
    let mut delayed = Vec::new();
    if reasons.len() > 1 {
        main.extend(reasons);
    } else if !overview::dlc(m, ESTATES)? {
        let cost = Spending::about_province(m, 20, p.addr(), 1)?.cost_breakdown(m, ctx.player)?;
        delayed = cost.modifiers;
        let available = ctx.country.power_dip(m)?;
        let points = cost.points.to_string();
        if available < cost.points {
            main.extend(game_string::localized_with(
                m,
                c"NOCHA_NO_POINTS".as_ptr() as usize,
                &[(c"COST", points.as_bytes()), (c"VAL", available.to_string().as_bytes())],
            )?);
        } else if let Some(primary) = ctx.country.primary_culture(m)? {
            let name = game_string::read(m, primary.addr() + culture::NAME)?;
            main.extend(game_string::localized_with(
                m,
                c"CHANGE_CULTURE_EXPLAIN_BUY".as_ptr() as usize,
                &[(c"POINTS", points.as_bytes()), (c"CULTURE", &name)],
            )?);
            let (months, why) = game_string::written(m, |out| CULTURE_MONTHS.target().call(m, [ctx.country.addr(), p.addr(), out]))?;
            main.push(b' ');
            main.extend(localized(m, c"CUL_TIME_MONTHS", [(c"MONTHS", Value::Integer(months as i32)), (c"REASON", Value::Text(&why))])?.as_bytes());
        }
    }
    Ok(Tip::new(text(main)?, text(delayed)?))
}

fn tribal(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page, tribe: usize) -> GResult<()> {
    let name = details::province_name(page);
    let main = game_string::localized_with(m, c"ADD_TRIBAL_LAND".as_ptr() as usize, &[(c"PROV", name)])?;
    let (may, mut delayed) = game_string::written(m, |out| TRIBAL.target().call(m, [tribe, p.addr(), out]))?;
    let mut cost = Spending::about_province(m, 41, p.addr(), 0)?;
    let mut cost_points = 0i32;
    if may as u8 != 0 {
        let price = cost.cost_breakdown(m, page.actor)?;
        cost_points = price.points;
        delayed = localized(m, c"ADD_TRIBAL_LAND_DESC", [(c"PROV", Value::Text(name)), (c"COST", Value::Fixed(price.points.wrapping_mul(1000)))])?
            .as_bytes()
            .to_vec();
        if !delayed.is_empty() && !delayed.ends_with(b"\n") {
            delayed.push(b'\n');
        }
        delayed.extend(price.modifiers);
    }
    let allowed = may as u8 != 0 && cost.allowed(m, ctx.player)?;
    let confirm = allowed.then(|| prompts::tribal_land(m, name, tribe, page.province.get(), cost_points)).transpose()?;
    page.offer(Core, Tip::new(text(main)?, text(delayed)?), allowed.then(|| spend(page.actor, page.province, 41, 0)), confirm)
}

pub(super) fn core_buttons(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let actor = ctx.player.0 as usize;
    if page.overview.returnable {
        if let Some(c) = page.choices.iter_mut().find(|c| matches!(c.action, Return(_))) {
            let main = heading(m, c"RETURN_PROVINCE_TITLE")?;
            if c.command.is_some() {
                c.delayed = tooltip(m, |out| RETURN_TEXT.target().call(m, [p.addr(), out]))?.delayed;
            } else {
                c.delayed = c.tip.clone();
            }
            c.tip = text(main)?;
        }
    }
    if page.overview.abandon {
        if let Some(c) = page.choices.iter_mut().find(|c| c.action == Abandon) {
            let mut main = heading(m, c"ABANDON_CORE_TITLE")?;
            main.extend(game_string::written(m, |out| overview::ABANDON.target().call(m, [p.addr(), actor, out]))?.1);
            c.tip = text(main)?;
        }
        return Ok(());
    }
    let tribe = ctx.country.native(m)?;
    if tribe != 0 {
        return tribal(m, ctx, p, page, tribe);
    }
    let mut cost = 0i32;
    let (_, breakdown) = game_string::written(m, |out| CORE_COST.target().call(m, [out, p.addr(), actor, &raw mut cost as usize]))?;
    let price = || -> GResult<Vec<u8>> {
        let number = game_string::written(m, |out| military::NUMBER.target().call(m, [out, &raw const cost as usize]))?.1;
        Ok(game_string::localized_with(m, c"CORE_EXPLAIN_BUY".as_ptr() as usize, &[(c"POINTS", &number)])?)
    };
    if !page.overview.core {
        if let Some(c) = page.choices.iter_mut().find(|c| c.action == Claim) {
            let mut main = game_string::localized(m, c"FABRICATE_CLAIM".as_ptr() as usize)?;
            main.push(b'\n');
            let mut delayed = c.delayed.as_bytes().to_vec();
            delayed.extend(game_string::localized(m, c"WHEN_CONQUERED".as_ptr() as usize)?);
            if !delayed.is_empty() && !breakdown.is_empty() {
                delayed.extend(b"\n\n");
                delayed.extend(price()?);
                delayed.push(b'\n');
            }
            delayed.extend(breakdown);
            c.tip = text(main)?;
            c.delayed = text(delayed)?;
        }
        return Ok(());
    }
    let (may, why) = game_string::written(m, |out| CORE.target().call(m, [ctx.country.addr(), p.addr(), out, 0, 0, 1]))?;
    let mut main = heading(m, c"CV_BUILD_CORE")?;
    if why.len() > 1 {
        main.extend(why);
    }
    if may as u8 != 0 && page.construction.is_none() {
        main.push(b'\n');
        main.extend(price()?);
        main.push(b'\n');
        let months = CORE_MONTHS.target().call(m, [ctx.country.addr(), p.addr()])? as i32;
        if months == 0 {
            main.extend(game_string::localized(m, c"CORING_IS_INSTANT".as_ptr() as usize)?);
        } else {
            main.extend(localized(m, c"TIME_MONTHS", [(c"MONTHS", Value::Integer(months))])?.as_bytes());
        }
    }
    let allowed = may as u8 != 0 && Spending::about_province(m, 17, p.addr(), 0)?.allowed(m, page.actor)?;
    let confirm = allowed.then(|| prompts::core(m, ctx, p, page)).transpose()?;
    page.offer(Core, Tip::new(text(main)?, text(breakdown)?), allowed.then(|| spend(page.actor, page.province, 17, 0)), confirm)
}
pub(in crate::domain) trait SpendPower: Sized {
    fn power(&mut self, m: &Memory, p: Province, action: Action, kind: usize, skill: usize, cost: (usize, Vec<u8>)) -> GResult<()>;
}
impl SpendPower for Page {
    fn power(&mut self, m: &Memory, p: Province, action: Action, kind: usize, skill: usize, (may, tip): (usize, Vec<u8>)) -> GResult<()> {
        let allowed = may as u8 != 0 && Spending::about_province(m, kind, p.addr(), skill)?.allowed(m, self.actor)?;
        self.choice(action, tip, allowed.then(|| spend(self.actor, self.province, kind, skill)))
    }
}
pub(super) fn province(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let c = ctx.country.addr();
    let actor = ctx.player;
    let id = page.province.get();
    let a = p.addr();
    for kind in 0..3 {
        improve(m, ctx, p, page, kind)?;
        let (may, tip) = game_string::written(m, |out| EXPLOIT.target().call(m, [c, kind, a, out]))?;
        let enabled = may as u8 != 0;
        let confirm = enabled.then(|| prompts::exploit(m, &tip)).transpose()?;
        page.offer(
            Exploit(kind as u8),
            Tip::from(text(tip)?),
            enabled.then(|| {
                let members = Block::new().tag("dummy", actor.letters()).word("dummy", kind).word("dummy", id);
                write("exploit_development", Block::new().block("members", members))
            }),
            confirm,
        )?;
    }

    let (area, area_name) = prompts::area_and_name(m, p)?;
    for (action, check, key) in [
        (Raise, &RAISE, "increase_autonomy_command"),
        (Lower, &LOWER, "decrease_autonomy_command"),
        (State, &STATE, "make_state_command"),
        (Territory, &TERRITORY, "abandon_state_command"),
    ] {
        let (may, tip) = game_string::written(m, |out| check.target().call(m, [c, a, out]))?;
        let enabled = page.owner == actor && may as u8 != 0;
        let confirm = match action {
            State if enabled => Some(prompts::make_state(m, ctx.world, ctx.country, actor, p, area, &area_name)?),
            Territory if enabled => Some(prompts::abandon_state(m, ctx.world, ctx.country, page.owner, p, area, &area_name)?),
            _ => None,
        };
        page.offer(
            action,
            Tip::from(text(tip)?),
            enabled.then(|| {
                let fields = if matches!(action, State | Territory) {
                    Block::new().word("province", id)
                } else {
                    Block::new().tag("country", actor.letters()).word("location", id)
                };
                write(key, fields)
            }),
            confirm,
        )?;
    }

    if page.owner.valid() {
        let mission = missionaries::CONSTRUCTION.call(m, [a])?;
        let recall = mission != 0 && m.u64(mission + missionaries::SENDER)? == actor.0;
        let (_, tip) = game_string::written(m, |out| missionaries::WHY_NOT.call(m, [c, out, a]))?;
        let send = mission == 0 && missionaries::MAY_SEND.call(m, [c, a])? as u8 != 0 && tip.is_empty();
        let confirm = (send || recall).then(|| prompts::missionary(m, ctx.country, p, details::province_name(page), recall)).transpose()?;
        page.offer(Missionary, society::missionary(m, ctx, p, page)?, (send || recall).then(|| missionaries::written(page.owner, actor, id, recall)), confirm)?;
    }
    use eu4_harmony_core_native::objects::campaign::functions::{MAY_MOVE_CAPITAL, MAY_MOVE_TRADE_PORT};
    for (button, kind, skill, check) in [(MoveCapital, 16, 0, MAY_MOVE_CAPITAL), (MovePort, 28, 1, MAY_MOVE_TRADE_PORT)] {
        let may = check.call(m, [c, a, 0, 0])? as u8 != 0 && Spending::about_province(m, kind, a, skill)?.allowed(m, actor)?;
        let confirm = may.then(|| prompts::move_capital_or_port(m, p, page, button == MovePort)).transpose()?;
        page.offer(button, Tip::default(), may.then(|| spend(actor, page.province, kind, skill)), confirm)?;
    }
    Ok(())
}
pub(super) fn colony(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let c = ctx.country.addr();
    let at = p.addr();
    let colonist = COLONIST.target().call(m, [at])?;
    let arrived = colonist != 0 && m.call(m.vslot(colonist, IN_TRANSIT)?, &[colonist])? as u8 == 0;
    if arrived {
        let mut chance = 0i32;
        m.call(m.vslot(colonist, SETTLER_CHANCE)?, &[colonist, &raw mut chance as usize, 0])?;
        hover::colony_chance(m, page, Field::Chance, chance, vec![])?;
    }
    let working = Construction::from_addr(colonist).map(|construction| construction.country(m)).transpose()? == Some(ctx.player);
    super::tribal::capture(m, ctx, p, page, Construction::from_addr(colonist), arrived)?;
    if !working {
        hover::journey(m, c, p, page)?;
    }
    let may = SEND.target().call(m, [c, at])? as u8 != 0;
    let send_tip = if may {
        game_string::localized(m, c"SENDCOLONIST".as_ptr() as usize)?
    } else {
        game_string::written(m, |out| REASONS.target().call(m, [c, out, at, 0]))?.1
    };
    minorities::send(m, ctx, p, page, !working && may, send_tip)?;
    let recall = working.then(|| write("cancel_colonist", Block::new().tag("country", ctx.player.letters()).word("location", page.province.get())));
    let recall_tip = if colonist != 0 {
        game_string::written(m, |out| m.call(m.vslot(colonist, RECALL_TIP)?, &[colonist, out]))?.1
    } else {
        game_string::localized(m, c"RECALL".as_ptr() as usize)?
    };
    page.choice(RecallColonist, trim_tooltip_bytes(&recall_tip), recall)?;
    if THIRD_ROME.target().call(m, [])? as u8 != 0 && crate::modifiers::has(m, c, SIBERIAN_FRONTIER)? {
        let (may, tip) = game_string::written(m, |out| MAY_FRONTIER.target().call(m, [c, at, 0, out]))?;
        let allowed = may as u8 != 0 && Spending::about_province(m, 38, at, 1)?.allowed(m, page.actor)?;
        let confirm = allowed.then(|| prompts::frontier(m, &tip)).transpose()?;
        page.offer(Frontier, Tip::from(text(tip)?), allowed.then(|| spend(page.actor, page.province, 38, 1)), confirm)?;
    }
    Ok(())
}
pub(super) fn siege(m: &Memory, ctx: &Ctx, p: Province, siege: usize, page: &mut Page) -> GResult<()> {
    for (action, check, kind) in [(Assault, &ASSAULT, 9), (Barrage, &BARRAGE, 37), (NavalBarrage, &NAVAL, 40), (Sortie, &SORTIE, 30)] {
        let target = if action == Sortie { p.addr() } else { siege };
        let (may, mut tip) = game_string::written(m, |out| check.target().call(m, [ctx.country.addr(), target, out]))?;
        if action == Sortie {
            let mut full = game_string::localized(m, c"SORTIES_TITLE".as_ptr() as usize)?;
            full.push(b'\n');
            if tip.len() < 2 {
                let cost = Spending::about_province(m, kind, p.addr(), 2)?.cost(m, page.actor)?;
                full.extend(localized(m, c"SORTIES_DESC", [(c"COST", Value::Integer(cost))])?.as_bytes());
            } else {
                full.extend(tip);
            }
            tip = trim_tooltip_bytes(&full).to_vec();
            let allowed = may as u8 != 0 && Spending::about_province(m, kind, p.addr(), 2)?.allowed(m, page.actor)?;
            let confirm = allowed.then(|| prompts::sortie(m, p, page)).transpose()?;
            page.offer(action, Tip::from(text(tip)?), allowed.then(|| spend(page.actor, page.province, kind, 2)), confirm)?;
        } else {
            page.power(m, p, action, kind, 2, (may, tip))?;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spending_preserves_skill_and_location() {
        let actor = Tag(u32::from_le_bytes(*b"CAS\0") as u64);
        assert_eq!(spend(actor, ProvinceId::new(217).unwrap(), 7, 2), r#"spend_power_command={ country="CAS" power={ data=217 category=7 skill=2 } }"#);
    }
}
