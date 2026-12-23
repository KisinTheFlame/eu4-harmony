//! A draft contains the identities and order of choices, never pointers
//! into the view's two embedded treaties.
use super::*;
use crate::domain::{
    foreign::diplomacy::{BREAKDOWN_CLEAR, BREAKDOWN_KEY, THREAD_BREAKDOWN},
    CheckedCall,
};
use eu4_harmony_core_native::{
    game_heap,
    layout::NativeObject,
    objects::{AcceptanceFactor, DiplomaticAction, PeaceAction, PeaceTerm, PeaceTreaty, StructVec},
};

static NEW: CheckedCall<4> = CheckedCall::direct(0x1306871, "e8 ca f4 66 ff", "construct peace treaty");
static END: CheckedCall<1> = CheckedCall::direct(0x13068a3, "e8 18 f9 66 ff", "destroy peace treaty");
static ALLOWED: CheckedCall<5> = CheckedCall::direct(0x1312dbe, "e8 fd 73 66 ff", "peace option availability");
static CHOOSE: CheckedCall<4> = CheckedCall::direct(0x1313eeb, "e8 a0 68 66 ff", "select peace option");
static COST: CheckedCall<2> = CheckedCall::direct(0x130be13, "e8 48 d2 66 ff", "peace offer cost");
static CASH: CheckedCall<3> = CheckedCall::direct(0x130ad68, "e8 c3 07 67 ff", "gold for war score");
static ACTION: CheckedCall<6> = CheckedCall::direct(0x130f22f, "e8 bc 98 28 ff", "construct peace offer");
static PRESTIGE: CheckedCall<4> = CheckedCall::direct(0x130ab99, "e8 42 e6 66 ff", "prestige from chosen terms");
static EXTRA: CheckedCall<2> = CheckedCall::direct(0x130aba6, "e8 e5 2d 68 ff", "additional peace prestige applies");
static EXPANSION: CheckedCall<4> = CheckedCall::direct(0x130ac47, "e8 14 ea 66 ff", "aggressive expansion summary and coalition warning");
static DIPLOMATIC: CheckedCall<2> = CheckedCall::direct(0x130adae, "e8 1d dc 66 ff", "diplomatic power for peace demands");
static GAINS: CheckedCall<3> = CheckedCall::direct(0x130b373, "e8 e8 6b 67 ff", "territory received under the treaty");
static COUNTS: CheckedCall<2> = CheckedCall::direct(0x130b3bf, "e8 5c a9 71 ff", "province counts toward overextension");
static PROVINCE_COST: CheckedCall<5> = CheckedCall::direct(0x130b3de, "e8 9d 1d 70 ff", "province contribution to overextension");
static COUNTRY_FACTOR: CheckedCall<2> = CheckedCall::direct(0x130b3ed, "e8 6e 3e 0c ff", "country overextension multiplier");
const BONUS_PRESTIGE: usize = 0x233ddb0;
const SCRIPT_CATEGORY: usize = 0x230;
const TERM_GIVER: usize = 0x22;
const MAX_TERMS: usize = 4096;
const MAX_SELECTION: usize = 256;
mod suggestion;
pub(super) use suggestion::suggest;
pub(super) fn points() -> Vec<Point> {
    let mut points = suggestion::points();
    points.extend([
        NEW.point(),
        END.point(),
        ALLOWED.point(),
        CHOOSE.point(),
        COST.point(),
        CASH.point(),
        ACTION.point(),
        PRESTIGE.point(),
        EXTRA.point(),
        EXPANSION.point(),
        DIPLOMATIC.point(),
        GAINS.point(),
        COUNTS.point(),
        PROVINCE_COST.point(),
        COUNTRY_FACTOR.point(),
        Point::keep(0x130abb5, "03 1d f5 31 03 01", "additional prestige in peace view").uses(&[BONUS_PRESTIGE]),
        Point::keep(0x99b5c8, "48 8d 5f 22", "peace term giver").uses(&[TERM_GIVER]),
        Point::keep(0x1306c1f, "8b 80 30 02 00 00", "scripted peace category").uses(&[SCRIPT_CATEGORY]),
    ]);
    points
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Term {
    pub kind: i32,
    giver: u64,
    taker: u64,
    province: i32,
    key: GameText,
}
impl Term {
    pub fn province_id(&self) -> Option<crate::domain::ProvinceId> {
        crate::domain::ProvinceId::new(self.province.try_into().ok()?)
    }

    fn read(m: &Memory, t: PeaceTerm) -> GResult<Self> {
        let mut out = [0u64; 2];
        let kind = m.i32(m.call(t.vslot(m, PeaceTerm::KIND)?, &[t.addr(), out.as_mut_ptr() as usize])?)?;
        let taker = if PeaceTerm::WITH_TAKER.contains(&kind) { t.taker(m)?.0 } else { 0 };
        let province = if PeaceTerm::WITH_PROVINCE.contains(&kind) { t.province(m)?.map(|p| p.id(m)).transpose()?.unwrap_or_default() } else { 0 };
        let key = match kind {
            PeaceTerm::KIND_SCRIPTED => t.scripted(m)?.ok_or_else(|| "missing scripted treaty".to_owned())?.key().read(m)?,
            PeaceTerm::KIND_REGION => {
                t.region(m)?.ok_or_else(|| "missing region".to_owned())?.object(m)?.ok_or_else(|| "missing region object".to_owned())?.key().read(m)?
            }
            0..=39 => Vec::new(),
            _ => return Err("unknown peace option".to_owned().into()),
        };
        if key.len() > 256 {
            return Err("peace key too long".to_owned().into());
        }
        Ok(Self { kind, giver: m.u64(t.addr() + TERM_GIVER)?, taker, province, key: text(key)? })
    }
    fn category(&self, m: &Memory, t: PeaceTerm) -> GResult<i32> {
        Ok(match self.kind {
            3 => 0,
            4 => 1,
            5 => 2,
            19 => 3,
            14 | 28 => 4,
            15 => 5,
            PeaceTerm::KIND_SCRIPTED => m.i32(t.scripted(m)?.ok_or_else(|| "missing treaty".to_owned())?.addr() + SCRIPT_CATEGORY)?,
            _ => 6,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Draft {
    target: u64,
    pub demand: bool,
    selected: Box<[Term]>,
    pub cash: i32,
}
impl Draft {
    pub fn new(target: Tag, demand: bool) -> Self {
        Self { target: target.0, demand, selected: Box::default(), cash: 0 }
    }
    pub fn target(&self) -> Tag {
        Tag(self.target)
    }
    pub fn toggle(&mut self, term: Term) {
        let mut items = std::mem::take(&mut self.selected).into_vec();
        if let Some(i) = items.iter().position(|t| t == &term) {
            items.remove(i);
        } else if items.len() < MAX_SELECTION && term.kind != 0 {
            items.push(term);
        }
        self.selected = items.into_boxed_slice();
    }
    pub fn selected(&self, term: &Term) -> bool {
        self.selected.contains(term)
    }
    pub fn adjust(&mut self, delta: i32, max: i32) {
        let amount = self.cash.saturating_add(delta).clamp(0, max.max(0));
        self.cash = amount.saturating_add(50) / 100 * 100;
    }
    pub fn variable_bytes(&self) -> usize {
        size_of_val(self.selected.as_ref()) + self.selected.iter().map(|t| len(&t.key)).sum::<usize>()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionRow {
    pub term: Term,
    pub category: i32,
    pub name: GameText,
    pub score: i32,
    pub enabled: bool,
    pub reason: GameText,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Evaluation {
    pub war_name: GameText,
    pub war_score: i32,
    pub overextension: i32,
    pub opponents: Box<[Tag]>,
    pub prestige: i32,
    pub dip: i32,
    pub expansion: i32,
    pub coalition: bool,
    pub consequences: GameText,
    pub terms: Box<[OptionRow]>,
    pub cost: i32,
    pub max_cash: i32,
    pub step: i32,
    pub large_step: i32,
    pub score: i32,
    pub reasons: GameText,
    pub send: bool,
    pub refusal: GameText,
}
impl Evaluation {
    pub fn accepts(&self) -> bool {
        self.score >= 1
    }
    pub fn variable_bytes(&self) -> usize {
        len(&self.reasons)
            + len(&self.war_name)
            + len(&self.consequences)
            + size_of_val(self.opponents.as_ref())
            + len(&self.refusal)
            + size_of_val(self.terms.as_ref())
            + self.terms.iter().map(|row| len(&row.term.key) + len(&row.name) + len(&row.reason)).sum::<usize>()
    }

    fn effects(&mut self, m: &Memory, ctx: &World, at: usize, actor: Tag, demand: bool) -> GResult<()> {
        self.overextension = overextension(m, ctx, at, actor)?;
        let country = actor.0 as usize;
        PRESTIGE.target().call(m, [at, std::ptr::from_mut(&mut self.prestige) as usize, country, usize::from(demand)])?;
        if EXTRA.target().call(m, [at, country])? as u8 != 0 {
            self.prestige = self.prestige.wrapping_add(m.i32(m.at(BONUS_PRESTIGE))?);
        }
        if demand {
            self.dip = DIPLOMATIC.target().call(m, [at, country])? as i32;
        }
        let mut warning = 0u8;
        let expansion = std::ptr::from_mut(&mut self.expansion) as usize;
        let (_, description) = game_string::written(m, |s| EXPANSION.target().call(m, [at, s, expansion, std::ptr::from_mut(&mut warning) as usize]))?;
        self.consequences = text(description)?;
        self.coalition = warning != 0;
        Ok(())
    }
}

fn overextension(m: &Memory, ctx: &World, treaty: usize, actor: Tag) -> GResult<i32> {
    let mut provinces = [0usize; 3];
    let result = (|| -> GResult<i32> {
        GAINS.target().call(m, [treaty, actor.0 as usize, provinces.as_mut_ptr() as usize])?;
        let [start, end, _] = provinces;
        if start > end || !(end - start).is_multiple_of(8) || (end - start) / 8 > crate::MAX_PROVINCES {
            return Err("invalid territory list".to_owned().into());
        }
        let country = crate::country(m, ctx, actor)?;
        let mut total = 0i32;
        for address in (start..end).step_by(8) {
            let p = m.ptr(address)?;
            if p == 0 || COUNTS.target().call(m, [p, actor.0 as usize])? as u8 == 0 {
                continue;
            }
            let mut base = 0i32;
            let mut modifier = 0i32;
            PROVINCE_COST.target().call(m, [p, std::ptr::from_mut(&mut base) as usize, 0, 0, 0])?;
            COUNTRY_FACTOR.target().call(m, [country.addr(), std::ptr::from_mut(&mut modifier) as usize])?;
            total = total.wrapping_add((i64::from(base) * i64::from(modifier) / 1000) as i32);
        }
        Ok(total)
    })();
    game_heap::free_vector(m, provinces)?;
    result
}

struct Treaty<'a> {
    m: &'a Memory,
    object: Box<[u64]>,
}
impl Drop for Treaty<'_> {
    fn drop(&mut self) {
        let _ = END.target().call(self.m, [self.object.as_ptr() as usize]);
    }
}

fn allowed(m: &Memory, treaty: PeaceTreaty, term: PeaceTerm) -> GResult<(bool, GameText)> {
    let mut list = [0usize; 3];
    let check = game_string::written(m, |out| ALLOWED.target().call(m, [treaty.addr(), term.addr(), list.as_mut_ptr() as usize, 0, out]));
    game_heap::free_vector(m, list)?;
    let (ok, reason) = check?;
    Ok((ok as u8 != 0, text(reason)?))
}

fn cash(m: &Memory, treaty: PeaceTreaty, score: i32) -> GResult<i32> {
    let mut value = 0i32;
    CASH.target().call(m, [treaty.addr(), std::ptr::from_mut(&mut value) as usize, std::ptr::from_ref(&score) as usize])?;
    Ok(value)
}

pub(super) fn factors(m: &Memory, action: DiplomaticAction) -> GResult<(i32, GameText)> {
    let mut scratch = [0u64; 4];
    let list = StructVec::<AcceptanceFactor>::from_addr(THREAD_BREAKDOWN.call(m, [m.at(BREAKDOWN_KEY), scratch.as_mut_ptr() as usize])?)
        .ok_or_else(|| "missing AI factors".to_owned())?;
    BREAKDOWN_CLEAR.call(m, [list.addr()])?;
    let result = (|| {
        let score = m.call(action.vslot(m, DiplomaticAction::ACCEPTANCE)?, &[action.addr(), list.addr(), 1])? as i32;
        let mut reason = format!("{score:+}").into_bytes();
        for factor in list.read(m, 1024)? {
            reason.push(b'\n');
            reason.extend(factor.text().read(m)?);
            reason.extend(format!(" {:+}", factor.value(m)?).as_bytes());
        }
        Ok((score, text(reason)?))
    })();
    BREAKDOWN_CLEAR.call(m, [list.addr()])?;
    result
}

fn compose(m: &Memory, ctx: &World, draft: &Draft, post: bool) -> GResult<(Evaluation, Option<String>)> {
    let actor = ctx.player.acting().ok_or_else(|| "peace requires a country".to_owned())?;
    let target = draft.target();
    if actor == target {
        return Err("peace target left the war".to_owned().into());
    }
    let war = super::war::negotiation(m, ctx, actor, target)?;
    let (taker, giver) = if draft.demand { (actor, target) } else { (target, actor) };
    let mut object = vec![0u64; PeaceTreaty::SIZE / 8].into_boxed_slice();
    let at = object.as_mut_ptr() as usize;
    NEW.target().call(m, [at, taker.0 as usize, giver.0 as usize, usize::from(draft.demand)])?;
    let _owned = Treaty { m, object };
    let treaty = PeaceTreaty::from_addr(at).unwrap();
    let mut terms = Vec::new();
    for t in treaty.terms().read(m, MAX_TERMS)? {
        terms.push((Term::read(m, t)?, t));
    }
    let mut result = Evaluation { opponents: war.opponents, war_name: war.name, war_score: war.score, ..Default::default() };
    for selected in &draft.selected {
        let mut matches = terms.iter().filter(|(key, _)| key == selected);
        let Some(&(_, t)) = matches.next() else { return Err("peace option expired".to_owned().into()) };
        let (can, reason) = allowed(m, treaty, t)?;
        if matches.next().is_some() || !can {
            result.refusal = reason;
            return Ok((result, None));
        }
        CHOOSE.target().call(m, [at, t.addr(), 0, 0])?;
    }
    if let Some(&(_, gold)) = terms.iter().find(|(key, _)| key.kind == PeaceTerm::KIND_GOLD) {
        result.max_cash = cash(m, treaty, 100_000)?;
        result.step = cash(m, treaty, 1000)?;
        result.large_step = cash(m, treaty, 5000)?;
        if draft.cash > 0 {
            if draft.cash > result.max_cash || !allowed(m, treaty, gold)?.0 {
                return Ok((result, None));
            }
            CHOOSE.target().call(m, [at, gold.addr(), 0, 0])?;
            let method = gold.vslot(m, PeaceTerm::APPLY)?;
            let apply = |remove| m.call(method, &[gold.addr(), treaty.effects_addr(), usize::from(draft.demand), remove]);
            apply(1)?;
            gold.set_gold(m, draft.cash)?;
            apply(0)?;
        }
    } else if draft.cash != 0 {
        return Ok((result, None));
    }
    if !post {
        let mut options = Vec::new();
        for (term, t) in terms {
            if term.kind == PeaceTerm::KIND_GOLD {
                continue;
            }
            let category = term.category(m, t)?;
            let (enabled, reason) = if t.chosen(m)? { (true, GameText::empty()) } else { allowed(m, treaty, t)? };
            let name = t.vslot(m, PeaceTerm::NAME)?;
            let name = text(game_string::written(m, |s| m.call(name, &[t.addr(), s, at]))?.1)?;
            options.push(OptionRow { term, category, name, score: t.war_score_cost(m, treaty)?, enabled, reason });
        }
        result.terms = options.into_boxed_slice();
        result.cost = COST.target().call(m, [at, 1])? as i32;
        result.effects(m, ctx, at, actor, draft.demand)?;
    }
    let mut buffer = Box::new([0u64; PeaceAction::SIZE / 8]);
    let addr = buffer.as_mut_ptr() as usize;
    ACTION.target().call(m, [addr, actor.0 as usize, target.0 as usize, usize::from(draft.demand), at, ctx.date as u32 as usize])?;
    let action = DiplomaticAction::from_addr(addr).unwrap();
    let outcome = (|| -> GResult<Option<String>> {
        result.send = true;
        for method_offset in [DiplomaticAction::ALLOWED, DiplomaticAction::OFFERED] {
            let method = action.vslot(m, method_offset)?;
            let ok = m.call(method, &[addr, 0, 0])?;
            if ok as u8 == 0 {
                result.send = false;
                result.refusal = text(game_string::written(m, |s| m.call(method, &[addr, s, 0]))?.1)?;
                break;
            }
        }
        if post && result.send {
            return offers::written(m, action, None).map(Some);
        }
        if !post {
            (result.score, result.reasons) = factors(m, action)?;
        }
        Ok(None)
    })();
    action.destroy(m, 0)?;
    Ok((result, outcome?))
}

pub(super) fn evaluate(m: &Memory, ctx: &World, draft: &Draft) -> GResult<Snapshot> {
    compose(m, ctx, draft, false).map(|(result, _)| Snapshot::Peace(Box::new(result)))
}

pub(super) fn send<'m>(m: &'m Memory, ctx: &World, draft: &Draft) -> Option<NativeCommand<'m>> {
    NativeCommand::from_written(m, &compose(m, ctx, draft, true).ok()?.1?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn province_terms_reject_missing_and_invalid_ids() {
        let mut term = Term { kind: 3, giver: 7, taker: 0, province: 183, key: GameText::from_bytes("").unwrap() };
        assert_eq!(term.province_id().unwrap().get(), 183);
        for missing in [-1, 0, i32::MAX] {
            term.province = missing;
            assert!(term.province_id().is_none());
        }
    }

    #[test]
    fn choices_preserve_order_and_own_the_script_key() {
        let mut draft = Draft::new(Tag(7), true);
        let term = Term { kind: 39, giver: 7, taker: 0, province: 0, key: GameText::from_bytes("scripted").unwrap() };
        draft.toggle(term.clone());
        assert!(draft.selected(&term));
        assert_eq!(draft.variable_bytes(), size_of::<Term>() + 8);
        draft.toggle(term);
        assert_eq!(draft.variable_bytes(), 0);
        draft.adjust(155, 1000);
        assert_eq!(draft.cash, 200);
        draft.adjust(i32::MAX, 1000);
        assert_eq!(draft.cash, 1000);
        draft.adjust(i32::MIN, 1000);
        assert_eq!(draft.cash, 0);
    }
    #[test]
    fn ai_threshold_is_distinct_from_send_eligibility() {
        let mut result = Evaluation { score: 0, send: true, reasons: GameText::from_bytes("test").unwrap(), ..Default::default() };
        assert!(!result.accepts());
        result.score = 1;
        result.send = false;
        assert!(result.accepts());
        assert_eq!(result.variable_bytes(), 4);
    }
}
