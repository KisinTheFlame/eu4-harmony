//! Compute the target cost on a fresh treaty. Only the resulting term
//! identities and cash return to the editor, never its working vectors.
use super::*;
use eu4_harmony_core_domain::dialogs::peace::MAX_SELECTION;

pub(in crate::domain::dialogs) const MAX_SCORE: usize = 0x233dbc0;
const MIN_SCORE: usize = 0x233dbbc;
const CUBIC: usize = 0x233fcac;
const SEPARATE: usize = 0x233fca8;
const LOW_SCORE: usize = 0x233fca4;
static ACCEPTANCE: CheckedCall<10> = CheckedCall::direct(0x130f929, "e8 22 f8 ea fe", "acceptance ceiling for suggested peace");
static CHOICES: CheckedCall<4> = CheckedCall::direct(0x130fb68, "e8 73 c5 67 ff", "select suggested peace terms");

pub(super) fn points() -> Vec<Point> {
    vec![
        ACCEPTANCE.point(),
        CHOICES.point(),
        Point::keep(0x130f94e, "69 05 68 e2 02 01 e8 03 00 00", "maximum peace score").uses(&[MAX_SCORE]),
        Point::keep(0x130fb42, "44 3b 35 73 e0 02 01", "minimum score for suggestions").uses(&[MIN_SCORE]),
        Point::keep(0x130f95f, "48 63 15 46 03 03 01", "peace cost coefficient").uses(&[CUBIC]),
        Point::keep(0x130f966, "8b 35 38 03 03 01", "low peace score threshold").uses(&[LOW_SCORE]),
        Point::keep(0x130f979, "44 8b 05 28 03 03 01", "separate peace penalty").uses(&[SEPARATE]),
    ]
}

struct Rules {
    max: i32,
    min: i32,
    cubic: i32,
    separate: i32,
    low: i32,
}

impl Rules {
    fn offer(&self, score: i32, acceptance: i32) -> i32 {
        let score_limit = 1i32.saturating_sub(acceptance).clamp(0, 100);
        if score < self.min && score_limit < score {
            0
        } else {
            score_limit
        }
    }
    fn score_limit(&self, score: i32, acceptance: i32, separate: bool) -> i32 {
        if score < self.min {
            return 0;
        }
        let limit = acceptance.saturating_sub(1);
        if score >= limit {
            return limit;
        }
        let mut multiplier = 1000i64;
        if separate {
            multiplier += i64::from(self.separate);
        }
        if self.low > 0 && score < self.low {
            multiplier += 1000 - i64::from(score) * 1000 / i64::from(self.low);
        }
        let mut cost = score;
        for extra in 1..=4096 {
            let x = i64::from(extra.min(self.max)) * 1000;
            let mut penalty = i64::from(self.cubic);
            for _ in 0..3 {
                penalty = i64::from((penalty * x / 1000) as i32);
            }
            let points = (x + penalty / 2) / 1000;
            let adjustment = (points * multiplier / 1000).min(i64::from(self.max));
            if i64::from(cost) + 1 >= i64::from(limit) - adjustment || cost + 1 >= limit {
                break;
            }
            cost += 1;
        }
        cost
    }
}

pub(super) fn possible(m: &Memory, ctx: &World, actor: Tag, draft: &Draft, base: usize, war: eu4_harmony_core_native::objects::War) -> GResult<bool> {
    let opponent = crate::country(m, ctx, draft.target())?;
    let evaluate = |at: usize, list: usize| -> GResult<i32> {
        Ok(ACCEPTANCE.target().call(m, [opponent.addr(), list, 0, actor.0 as usize, at, 0x2d2d2d, 0, 0, usize::from(draft.demand), 0])? as i32)
    };
    if draft.demand {
        let mut list = [0usize; 3];
        let addr = list.as_mut_ptr() as usize;
        let score = evaluate(base + 0x48, addr);
        BREAKDOWN_CLEAR.call(m, [addr])?;
        game_heap::free_vector(m, list)?;
        return Ok(score? > 0);
    }
    let mut object = vec![0u64; PeaceTreaty::SIZE / 8].into_boxed_slice();
    let at = object.as_mut_ptr() as usize;
    NEW.target().call(m, [at, draft.target as usize, actor.0 as usize, 0])?;
    let _owned = Treaty { m, object };
    let score = super::super::war::SCORE.target().call(m, [war.addr(), draft.target as usize, actor.0 as usize, 0, 0])? as i32;
    let mut limit = 1i32.saturating_sub(evaluate(at, 0)?).clamp(0, 100);
    if score < m.i32(m.at(MIN_SCORE))? && limit < score {
        limit = 0;
    }
    let mut scratch = [0usize; 3];
    let choices = CHOICES.target().call(m, [at, limit as usize, scratch.as_mut_ptr() as usize, 0]);
    game_heap::free_vector(m, scratch)?;
    choices?;
    Ok(evaluate(at, 0)? > 0)
}

pub(in crate::domain::dialogs) fn suggest(m: &Memory, ctx: &World, target: Tag, demand: bool) -> GResult<Snapshot> {
    let Some(actor) = ctx.player.acting() else { return Ok(Snapshot::Peace(Box::default())) };
    let (taker, giver) = if demand { (actor, target) } else { (target, actor) };
    let Ok(war) = super::super::war::negotiation(m, ctx, taker, giver) else { return Ok(Snapshot::Peace(Box::default())) };
    let opponent = crate::country(m, ctx, target)?;
    let rules = Rules {
        min: m.i32(m.at(MIN_SCORE))?,
        max: m.i32(m.at(MAX_SCORE))?,
        low: m.i32(m.at(LOW_SCORE))?,
        separate: m.i32(m.at(SEPARATE))?,
        cubic: m.i32(m.at(CUBIC))?,
    };
    let mut object = vec![0u64; PeaceTreaty::SIZE / 8].into_boxed_slice();
    let at = object.as_mut_ptr() as usize;
    NEW.target().call(m, [at, taker.0 as usize, giver.0 as usize, usize::from(demand)])?;
    let _owned = Treaty { m, object };
    let mut factors = [0usize; 3];
    let list = factors.as_mut_ptr() as usize;
    let result = ACCEPTANCE.target().call(m, [opponent.addr(), list, 0, actor.0 as usize, at, 0x2d2d2d, 0, 0, usize::from(demand), 0]);
    BREAKDOWN_CLEAR.call(m, [list])?;
    game_heap::free_vector(m, factors)?;
    let acceptance = result? as i32;
    let score_limit = if demand { rules.score_limit(war.score, acceptance, war.separate) } else { rules.offer(war.score, acceptance) };
    let mut scratch = [0usize; 3];
    let selected = CHOICES.target().call(m, [at, score_limit as usize, scratch.as_mut_ptr() as usize, 0]);
    game_heap::free_vector(m, scratch)?;
    selected?;
    let mut draft = Draft::new(target, demand);
    let mut choices = Vec::new();
    for term in PeaceTreaty::from_addr(at).unwrap().terms().read(m, MAX_TERMS)? {
        if !term.chosen(m)? {
            continue;
        }
        let key = Term::read(m, term)?;
        if key.kind == PeaceTerm::KIND_GOLD {
            draft.cash = term.gold(m)?;
        } else if choices.len() < MAX_SELECTION {
            choices.push(key);
        } else {
            return Err("too many suggested peace terms".to_owned().into());
        }
    }
    draft.selected = choices.into_boxed_slice();
    Ok(Snapshot::Suggested(draft))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suggestion_never_uses_the_last_acceptance_point() {
        let rules = Rules { min: 10, max: 100, cubic: 0, low: 0, separate: 1000 };
        assert_eq!(rules.score_limit(9, 80, false), 0);
        assert_eq!(rules.score_limit(40, 30, false), 29);
        assert_eq!(rules.score_limit(20, 31, false), 24);
        assert!(rules.score_limit(20, 31, true) < rules.score_limit(20, 31, false));
        assert_eq!(rules.offer(9, -1), 0);
        assert_eq!(rules.offer(9, -8), 9);
        assert_eq!(rules.offer(30, -20), 21);
        assert_eq!(rules.offer(30, -140), 100);
    }
}
