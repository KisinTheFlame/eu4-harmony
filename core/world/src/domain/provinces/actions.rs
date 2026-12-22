use super::*;
use crate::{
    domain::{internal::missionaries, CheckedCall},
    power::Spending,
};
use eu4_harmony_core_native::objects::Construction;
use Action::*;

pub(in crate::domain) static DEVELOP: CheckedCall<5> = CheckedCall::direct(0xa28f6a, "e8 51 df 9b ff", "development requirements");
static EXPLOIT: CheckedCall<4> = CheckedCall::direct(0x137b2e4, "e8 67 c0 08 ff", "exploit development requirements");
static CORE: CheckedCall<6> = CheckedCall::direct(0x137b9eb, "e8 40 6f 00 ff", "core requirements");
static RAISE: CheckedCall<3> = CheckedCall::direct(0x137bdea, "e8 d1 03 06 ff", "raise autonomy");
static LOWER: CheckedCall<3> = CheckedCall::direct(0x137bdb6, "e8 45 0c 06 ff", "lower autonomy");
static STATE: CheckedCall<3> = CheckedCall::direct(0x134c601, "e8 ea 6e 0a ff", "make a state");
static TERRITORY: CheckedCall<3> = CheckedCall::direct(0x134c6ad, "e8 1e 75 0a ff", "abandon a state");
static RAZE: CheckedCall<3> = CheckedCall::direct(0x137639d, "e8 ee 6b 68 ff", "raze province");
const IN_TRANSIT: usize = 0xc0;
const SETTLER_CHANCE: usize = 0xc8;
static COLONIST: CheckedCall<1> = CheckedCall::direct(0xe321c6, "e8 65 98 be ff", "colonist in province");
static SEND: CheckedCall<2> = CheckedCall::direct(0xe35616, "e8 d5 91 51 ff", "send a colonist");
static REASONS: CheckedCall<4> = CheckedCall::direct(0xe35630, "e8 5b 92 51 ff", "colonial range and requirements");
static BARRAGE: CheckedCall<3> = CheckedCall::direct(0x13b17f1, "e8 fa 1a 05 ff", "artillery barrage");
static NAVAL: CheckedCall<3> = CheckedCall::direct(0x13b1865, "e8 56 20 05 ff", "naval barrage");
static ASSAULT: CheckedCall<3> = CheckedCall::direct(0x13b177d, "e8 ee f8 fc fe", "fort assault");
static SORTIE: CheckedCall<3> = CheckedCall::direct(0x13b1ba1, "e8 0a a8 fd fe", "fort sortie");

pub(super) fn points() -> Vec<Point> {
    vec![
        DEVELOP.point(),
        EXPLOIT.point(),
        CORE.point(),
        RAISE.point(),
        LOWER.point(),
        STATE.point(),
        TERRITORY.point(),
        RAZE.point(),
        Point::keep(0xe321dd, "ff 92 c0 00 00 00", "colonist travel status").uses(&[IN_TRANSIT]),
        Point::keep(0xe32237, "4c 8b 89 c8 00 00 00", "colony settler chance").uses(&[SETTLER_CHANCE]),
        COLONIST.point(),
        SEND.point(),
        REASONS.point(),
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

impl Page {
    fn power(&mut self, m: &Memory, p: Province, action: Action, kind: usize, skill: usize, (may, mut tip): (usize, Vec<u8>)) -> GResult<()> {
        let mut cost = Spending::about_province(m, kind, p.addr(), skill)?;
        let price = cost.cost(m, self.actor)?;
        if !tip.is_empty() {
            tip.push(b'\n')
        }
        tip.extend_from_slice(price.to_string().as_bytes());
        let allowed = may as u8 != 0 && cost.allowed(m, self.actor)?;
        self.choice(action, tip, allowed.then(|| spend(self.actor, self.province, kind, skill)))
    }
}
pub(super) fn province(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let c = ctx.country.addr();
    let actor = ctx.player;
    let id = page.province.get();
    let a = p.addr();
    for kind in 0..3 {
        let check = game_string::written(m, |out| DEVELOP.target().call(m, [c, a, kind, out, 1]))?;
        page.power(m, p, Improve(kind as u8), 7, kind, check)?;
        let (may, tip) = game_string::written(m, |out| EXPLOIT.target().call(m, [c, kind, a, out]))?;
        page.choice(
            Exploit(kind as u8),
            tip,
            (may as u8 != 0).then(|| {
                let members = Block::new().tag("dummy", actor.letters()).word("dummy", kind).word("dummy", id);
                write("exploit_development", Block::new().block("members", members))
            }),
        )?;
    }
    page.power(m, p, Core, 17, 0, game_string::written(m, |out| CORE.target().call(m, [c, a, out, 0, 0, 1]))?)?;
    for (action, check, key) in [
        (Raise, &RAISE, "increase_autonomy_command"),
        (Lower, &LOWER, "decrease_autonomy_command"),
        (State, &STATE, "make_state_command"),
        (Territory, &TERRITORY, "abandon_state_command"),
    ] {
        let (may, tip) = game_string::written(m, |out| check.target().call(m, [c, a, out]))?;
        page.choice(
            action,
            tip,
            (page.owner == actor && may as u8 != 0).then(|| {
                let fields = if matches!(action, State | Territory) {
                    Block::new().word("province", id)
                } else {
                    Block::new().tag("country", actor.letters()).word("location", id)
                };
                write(key, fields)
            }),
        )?;
    }
    let (may, tip) = game_string::written(m, |out| RAZE.target().call(m, [a, actor.0 as usize, out]))?;
    page.choice(
        Raze,
        tip,
        (page.owner == actor && may as u8 != 0).then(|| write("raze_province", Block::new().word("country", actor.index()).word("province", id))),
    )?;
    if page.owner.valid() {
        let mission = missionaries::CONSTRUCTION.call(m, [a])?;
        let recall = mission != 0 && m.u64(mission + missionaries::SENDER)? == actor.0;
        let (_, tip) = game_string::written(m, |out| missionaries::WHY_NOT.call(m, [c, out, a]))?;
        let send = mission == 0 && missionaries::MAY_SEND.call(m, [c, a])? as u8 != 0 && tip.is_empty();
        page.choice(Missionary, tip, (send || recall).then(|| missionaries::written(page.owner, actor, id, recall)))?;
    }
    if page.owner == actor {
        for (action, kind, skill) in [(MoveCapital, 16, 0), (MovePort, 28, 1)] {
            page.power(m, p, action, kind, skill, (1, vec![]))?;
        }
    }
    Ok(())
}
pub(super) fn colony(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let c = ctx.country.addr();
    let at = p.addr();
    let colonist = COLONIST.target().call(m, [at])?;
    if colonist != 0 && m.call(m.vslot(colonist, IN_TRANSIT)?, &[colonist])? as u8 == 0 {
        let mut chance = 0i32;
        m.call(m.vslot(colonist, SETTLER_CHANCE)?, &[colonist, &raw mut chance as usize, 0])?;
        hover::colony_chance(m, page, Field::Chance, chance, vec![])?;
    }
    let working = Construction::from_addr(colonist).map(|construction| construction.country(m)).transpose()? == Some(ctx.player);
    if !working {
        hover::journey(m, c, p, page)?;
    }
    let may = SEND.target().call(m, [c, at])? as u8 != 0;
    let (_, why) = game_string::written(m, |out| REASONS.target().call(m, [c, out, at, 0]))?;
    let order = |name| write(name, Block::new().tag("country", ctx.player.letters()).word("location", page.province.get()));
    let send = (!working && may).then(|| order("send_colonist"));
    let recall = working.then(|| order("cancel_colonist"));
    page.choice(Colonist, why, send)?;
    page.choice(RecallColonist, game_string::localized(m, c"RECALL".as_ptr() as usize)?, recall)?;
    page.power(m, p, Frontier, 38, 1, (1, vec![]))
}
pub(super) fn siege(m: &Memory, ctx: &Ctx, p: Province, siege: usize, page: &mut Page) -> GResult<()> {
    for (action, check, kind) in [(Assault, &ASSAULT, 9), (Barrage, &BARRAGE, 37), (NavalBarrage, &NAVAL, 40), (Sortie, &SORTIE, 30)] {
        let target = if action == Sortie { p.addr() } else { siege };
        let allowed = game_string::written(m, |out| check.target().call(m, [ctx.country.addr(), target, out]))?;
        page.power(m, p, action, kind, 2, allowed)?;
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
