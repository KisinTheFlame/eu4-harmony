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
mod presentation;
pub(super) mod suggestion;
use super::formatting::{native, signed, tip_bytes, yellow, Tip, Values};
use eu4_harmony_core_native::{
    objects::{war_peace as layout, Province},
    points::GameFunction,
};
use std::ffi::CStr;
const MIN_DIP: usize = 0x233df10;
const LAND_BASE: usize = 0x9990;
pub(super) const EMPEROR: usize = 0x15e0;
const ROW: GameFunction<3> = GameFunction::at(0x1312710);
const AFFECTED: GameFunction<3> = GameFunction::at(0x1314d10);
static FAVOR_RULE: CheckedCall<0> = CheckedCall::direct(0x13147fb, "e8 10 09 66 ff", "affected allies use favors");
static EXEMPT: CheckedCall<2> = CheckedCall::direct(0x13148f7, "e8 44 fe a7 ff", "war excludes trust changes");
static DEMANDING: CheckedCall<1> = CheckedCall::direct(0x1314ab7, "e8 b4 73 66 ff", "negotiation concerns the entire alliance");
static COMBINED: CheckedCall<1> = CheckedCall::direct(0x1314ac8, "e8 73 73 66 ff", "negotiation shares demands");
static ALLY_OPINION: CheckedCall<6> = CheckedCall::direct(0x1314b0a, "e8 f1 ed 09 ff", "opinion from peace terms");
static DEBT: CheckedCall<1> = CheckedCall::direct(0x130e431, "e8 ca 86 00 00", "diplomatic power limit explanation");
static BETTER_REASON: CheckedCall<4> = CheckedCall::direct(0x130e221, "e8 8a ab 1d ff", "acceptance of a better treaty");
static PEACE_SCORE: CheckedCall<3> = CheckedCall::direct(0x130e813, "e8 c8 b9 1d ff", "acceptance reasons for peace");
static WILLING: CheckedCall<3> = CheckedCall::direct(0x130f46a, "e8 01 22 00 00", "peace gold accepted");
static SEPARATE: CheckedCall<3> = CheckedCall::direct(0x148c91a, "e8 31 eb 10 ff", "separate peace eligibility");
static BETTER: CheckedCall<1> = CheckedCall::direct(0x130a956, "e8 c5 96 67 ff", "more favorable treaty");
const RULE_ENTRIES: usize = 0x198;
const RULE_COUNT: usize = 0x1a4;
const SCORE_FACTOR: usize = 0x184;
static COST_RULES: CheckedCall<1> = CheckedCall::direct(0x130ab01, "e8 9a 12 67 ff", "treaty cost rules");
static FORBID_GOLD: CheckedCall<1> = CheckedCall::direct(0x130aadb, "e8 90 71 67 ff", "treaty excludes gold");
static RECEIVER: CheckedCall<3> = CheckedCall::direct(0x1312812, "e8 89 aa 67 ff", "province recipient");
static DESIRE: CheckedCall<4> = CheckedCall::direct(0x1313023, "e8 18 6a 66 ff", "peace term desire");
static THRESHOLD: CheckedCall<2> = CheckedCall::direct(0x131306a, "e8 e1 15 06 ff", "minimum peace desire");
static OPINION: CheckedCall<2> = CheckedCall::direct(0x131491e, "e8 1d 13 00 00", "ally opinion of settlement");
static SHARE: CheckedCall<2> = CheckedCall::direct(0x131492c, "e8 ef 0a 00 00", "ally share");
static TRUST: CheckedCall<2> = CheckedCall::direct(0x1314938, "e8 53 18 00 00", "ally trust");
static ACCEPTANCE: CheckedCall<4> = CheckedCall::direct(0x130e828, "e8 63 a5 1d ff", "treaty acceptance explanation");
static TREATY_TEXT: CheckedCall<6> = CheckedCall::direct(0x130b883, "e8 68 99 67 ff", "describe treaty");
static WHITE: CheckedCall<2> = CheckedCall::direct(0x130adf7, "e8 34 6d 67 ff", "treaty has no demands");
static NO_TRUCE: CheckedCall<1> = CheckedCall::direct(0x130b99a, "e8 71 6e 67 ff", "omit truce");
static TRUCE: CheckedCall<3> = CheckedCall::direct(0x130ba0c, "e8 3f 43 76 ff", "truce date");
static LAND: CheckedCall<6> = CheckedCall::direct(0x130bb7e, "e8 4d d2 02 ff", "land held before settlement");
static LAND_DELTA: CheckedCall<5> = CheckedCall::direct(0x130bbaa, "e8 a1 28 10 ff", "change to estate land");
static ESTATE: CheckedCall<3> = CheckedCall::direct(0x130bbe1, "e8 ea 8b 41 ff", "estate name");
static UNSIGNED: CheckedCall<4> = CheckedCall::direct(0x1494c19, "e8 e2 85 02 00", "format treaty number");
static PERCENT: CheckedCall<4> = CheckedCall::direct(0x14938f5, "e8 26 8d 02 00", "format treaty percentage");

pub(super) use suggestion::suggest;
pub(super) fn points() -> Vec<Point> {
    let mut points = suggestion::points();
    points.extend([
        FAVOR_RULE.point(),
        EXEMPT.point(),
        DEMANDING.point(),
        COMBINED.point(),
        ALLY_OPINION.point(),
        DEBT.point(),
        BETTER_REASON.point(),
        Point::keep(0xedf427, "ff 90 b8 00 00 00", "diplomatic confirmation acceptance verdict").uses(&[DiplomaticAction::ACCEPTS]),
        PEACE_SCORE.point(),
        Point::keep(0x13148bc, "48 8b 80 50 0f 00 00 8b 70 50", "ally opinion of separate peace").uses(&[0xf50, 0x50]),
        WILLING.point(),
        SEPARATE.point(),
        BETTER.point(),
        FORBID_GOLD.point(),
        COST_RULES.point(),
        Point::keep(0x130ab0b, "48 63 88 a4 01 00 00 85 c9 7e 29 4c 8b c9 48 8b 88 98 01 00 00", "terms with special costs").uses(&[RULE_COUNT, RULE_ENTRIES]),
        Point::keep(0x130ad2f, "83 b8 84 01 00 00 00", "war score factor for matched terms").uses(&[SCORE_FACTOR]),
        RECEIVER.point(),
        DESIRE.point(),
        THRESHOLD.point(),
        OPINION.point(),
        SHARE.point(),
        TRUST.point(),
        ACCEPTANCE.point(),
        TREATY_TEXT.point(),
        WHITE.point(),
        NO_TRUCE.point(),
        TRUCE.point(),
        LAND.point(),
        LAND_DELTA.point(),
        ESTATE.point(),
        UNSIGNED.point(),
        PERCENT.point(),
        Point::keep(ROW, "48 89 54 24 10 55 53 56 57 41 54 41 56", "peace term tooltip"),
        Point::keep(AFFECTED, "48 89 54 24 10 55 53 56 57 41 54 41 56", "affected country tooltip"),
        Point::keep(0x130bb28, "41 8b 9e 90 99 00 00", "land before treaty").uses(&[LAND_BASE]),
        Point::keep(0x130c08e, "3b 0d 7c 1e 03 01", "minimum diplomatic power").uses(&[MIN_DIP]),
        Point::keep(0x13132cb, "ff 90 e8 00 00 00", "term overextension"),
        Point::keep(0x1313313, "4c 8b 90 c8 00 00 00", "term prestige"),
        Point::keep(0x1313346, "ff 90 b0 00 00 00", "term diplomatic cost"),
        Point::keep(0x1313d71, "48 8b 89 e0 15 00 00", "emperor in a settlement").uses(&[EMPEROR]),
        Point::keep(0x1313d8d, "f6 86 58 09 00 00 20", "province in empire").uses(&[Province::HIDDEN]),
        Point::keep(0x1313dc6, "f6 86 59 09 00 00 08", "imperial exception").uses(&[Province::FOGGED]),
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

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gold {
    pub step: i32,
    pub large_step: i32,
    pub max: i32,
    pub willing_inc: i32,
    pub willing_dec: i32,
    pub remaining: i32,
    pub can_add: bool,
}
impl Gold {
    pub fn apply(self, draft: &mut Draft, increase: bool, right: bool, shift: bool) {
        let delta = match (increase, right, shift) {
            (true, false, false) => self.step,
            (true, true, false) => self.large_step,
            (false, false, false) => -self.step,
            (false, true, false) => -self.large_step,
            (true, false, true) => self.willing_inc - draft.cash,
            (true, true, true) => self.remaining,
            (false, false, true) => self.willing_dec - draft.cash,
            (false, true, true) => -draft.cash,
        };
        draft.adjust(delta, self.max);
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Affected {
    pub tag: Tag,
    pub enemy: bool,
    pub separate: bool,
    pub enabled: bool,
    pub opinion: Option<i32>,
    pub shield: Tip,
    pub icon: Tip,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OptionRow {
    pub term: Term,
    pub category: i32,
    pub name: GameText,
    pub score: i32,
    pub enabled: bool,
    pub receiver: GameText,
    pub giver: GameText,
    pub prestige: i32,
    pub dip: i32,
    pub overex: i32,
    pub first: Option<Tag>,
    pub second: Option<Tag>,
    pub mark: Option<&'static CStr>,
    pub unlawful: bool,
    pub desire: i32,
    pub tip: Tip,
    pub second_tip: Tip,
    pub mark_tip: Tip,
    pub unlawful_tip: Tip,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Evaluation {
    pub war_name: GameText,
    pub war_score: i32,
    pub overextension: i32,
    pub valid: bool,
    pub suggest: bool,
    pub send_label: GameText,
    pub actor_leader: bool,
    pub target_leader: bool,
    pub has_goal: bool,
    pub cb: GameText,
    pub affected: Vec<Affected>,
    pub tips: Vec<(&'static CStr, Tip)>,
    pub labels: Vec<(&'static CStr, GameText)>,
    pub adm: i32,
    pub better: bool,
    pub gold: Gold,
    pub prestige: i32,
    pub dip: i32,
    pub expansion: i32,
    pub coalition: bool,
    pub consequences: GameText,
    pub terms: Box<[OptionRow]>,
    pub cost: i32,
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
            + len(&self.send_label)
            + len(&self.consequences)
            + size_of_val(self.affected.as_slice())
            + self.affected.iter().map(|v| v.shield.bytes() + v.icon.bytes()).sum::<usize>()
            + len(&self.cb)
            + tip_bytes(&self.tips)
            + size_of_val(self.labels.as_slice())
            + self.labels.iter().map(|(_, s)| len(s)).sum::<usize>()
            + len(&self.refusal)
            + size_of_val(self.terms.as_ref())
            + self
                .terms
                .iter()
                .map(|row| {
                    len(&row.term.key)
                        + len(&row.name)
                        + len(&row.receiver)
                        + len(&row.giver)
                        + row.tip.bytes()
                        + row.second_tip.bytes()
                        + row.mark_tip.bytes()
                        + row.unlawful_tip.bytes()
                })
                .sum::<usize>()
    }

    fn effects(&mut self, m: &Memory, ctx: &World, at: usize, actor: Tag, demand: bool) -> GResult<i32> {
        let gains = overextension(m, ctx, at, actor)?;
        self.overextension = gains.overex;
        self.adm = gains.adm;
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
        Ok(gains.land)
    }
}

#[derive(Default)]
struct Gains {
    overex: i32,
    adm: i32,
    land: i32,
}
fn overextension(m: &Memory, ctx: &World, treaty: usize, actor: Tag) -> GResult<Gains> {
    let mut provinces = [0usize; 3];
    let result = (|| -> GResult<Gains> {
        GAINS.target().call(m, [treaty, actor.0 as usize, provinces.as_mut_ptr() as usize])?;
        let [start, end, _] = provinces;
        if start > end || !(end - start).is_multiple_of(8) || (end - start) / 8 > crate::MAX_PROVINCES {
            return Err("invalid territory list".to_owned().into());
        }
        let country = crate::country(m, ctx, actor)?;
        let mut total = Gains::default();
        for address in (start..end).step_by(8) {
            let p = m.ptr(address)?;
            if p == 0 {
                continue;
            }
            let mut base = 0i32;
            let mut modifier = 0i32;
            PROVINCE_COST.target().call(m, [p, std::ptr::from_mut(&mut base) as usize, 0, 0, 0])?;
            total.land += base;
            if !Province::from_addr(p).unwrap().cores().read(m, 32768)?.contains(&actor) {
                total.adm += crate::power::Spending::about_province(m, 0x11, p, 0)?.cost(m, actor)?;
            }
            if COUNTS.target().call(m, [p, actor.0 as usize])? as u8 == 0 {
                continue;
            }
            COUNTRY_FACTOR.target().call(m, [country.addr(), std::ptr::from_mut(&mut modifier) as usize])?;
            total.overex = total.overex.wrapping_add((i64::from(base) * i64::from(modifier) / 1000) as i32);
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

fn can_allow(m: &Memory, treaty: PeaceTreaty, term: PeaceTerm) -> GResult<bool> {
    let mut list = [0usize; 3];
    let check = ALLOWED.target().call(m, [treaty.addr(), term.addr(), list.as_mut_ptr() as usize, 0, 0]);
    game_heap::free_vector(m, list)?;
    Ok(check? as u8 != 0)
}

fn allowed(m: &Memory, treaty: PeaceTreaty, term: PeaceTerm) -> GResult<(bool, GameText)> {
    let mut list = [0usize; 3];
    let mut ok = false;
    let check = hover::topbar::with_tooltip_aggregate(m, |out| {
        ok = ALLOWED.target().call(m, [treaty.addr(), term.addr(), list.as_mut_ptr() as usize, 0, out])? as u8 != 0;
        Ok(())
    });
    game_heap::free_vector(m, list)?;
    let (reason, _) = check?;
    Ok((ok, text(reason)?))
}

// At the score limit the game still allows gold covered by a zero cost rule.
fn free_gold(m: &Memory, treaty: PeaceTreaty) -> GResult<bool> {
    let rules = COST_RULES.target().call(m, [treaty.addr()])?;
    if rules == 0 || m.i32(rules + SCORE_FACTOR)? != 0 {
        return Ok(false);
    }
    let count = m.i32(rules + RULE_COUNT)?;
    if count <= 0 || count as usize > MAX_TERMS {
        return Ok(false);
    }
    let start = m.ptr(rules + RULE_ENTRIES)?;
    for i in 0..count as usize {
        let entry = start + i * 16;
        if m.i32(entry)? == PeaceTerm::KIND_GOLD && m.u64(entry + 8)? == 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

fn cash(m: &Memory, treaty: PeaceTreaty, score: i32) -> GResult<i32> {
    let mut value = 0i32;
    CASH.target().call(m, [treaty.addr(), std::ptr::from_mut(&mut value) as usize, std::ptr::from_ref(&score) as usize])?;
    Ok(value)
}

pub(super) struct Acceptance {
    pub label: GameText,
    pub reasons: GameText,
    pub bar_frame: i32,
    pub show_threshold: bool,
}

pub(super) fn factors(m: &Memory, action: DiplomaticAction) -> GResult<Acceptance> {
    let mut scratch = [0u64; 4];
    let list = StructVec::<AcceptanceFactor>::from_addr(THREAD_BREAKDOWN.call(m, [m.at(BREAKDOWN_KEY), scratch.as_mut_ptr() as usize])?)
        .ok_or_else(|| "missing AI factors".to_owned())?;
    BREAKDOWN_CLEAR.call(m, [list.addr()])?;
    let result = (|| {
        let accepts = m.call(action.vslot(m, DiplomaticAction::ACCEPTS)?, &[action.addr(), list.addr()])? as u8 != 0;
        let label = text(game_string::unformatted(m, if accepts { "YES" } else { "NO" })?)?;
        let reasons = text(game_string::written(m, |out| BETTER_REASON.target().call(m, [out, action.to(m)?.0 as usize, list.addr(), 0]))?.1)?;
        let entries = list.read(m, 1024)?;
        let (bar_frame, show_threshold) = if entries.is_empty() {
            let raw = m.call(action.vslot(m, DiplomaticAction::ACCEPTS + 8)?, &[action.addr()])? as i32;
            (raw.clamp(0, 100), false)
        } else {
            let mut pos_sum = 0i32;
            let mut total_abs = 0i32;
            for factor in entries {
                let v = factor.value(m)?;
                total_abs = total_abs.saturating_add(v.saturating_abs());
                if v > 0 {
                    pos_sum = pos_sum.saturating_add(v);
                }
            }
            let frame = if total_abs > 0 {
                let f = (pos_sum.saturating_mul(100)) as f32 / total_abs as f32;
                let mut x = f * 1000.0 + 0.5;
                if f < 0.0 {
                    x = x.floor();
                }
                let scaled = x as i32;
                (if scaled < 0 { scaled - 500 } else { scaled + 500 }) / 1000 + 1
            } else {
                1
            };
            (frame, true)
        };
        Ok(Acceptance { label, reasons, bar_frame, show_threshold })
    })();
    BREAKDOWN_CLEAR.call(m, [list.addr()])?;
    result
}

pub(super) fn offer_check<T>(m: &Memory, ctx: &World, target: Tag, check: impl FnOnce(usize) -> GResult<T>) -> GResult<T> {
    let actor = ctx.player.acting().ok_or("peace requires a country".to_owned())?;
    let mut object = vec![0u64; PeaceTreaty::SIZE / 8].into_boxed_slice();
    let at = object.as_mut_ptr() as usize;
    NEW.target().call(m, [at, actor.0 as usize, target.0 as usize, 1])?;
    let _treaty = Treaty { m, object };
    let mut offer = Box::new([0u64; PeaceAction::SIZE / 8]);
    let addr = offer.as_mut_ptr() as usize;
    ACTION.target().call(m, [addr, actor.0 as usize, target.0 as usize, 1, at, ctx.date as u32 as usize])?;
    let outcome = check(addr);
    DiplomaticAction::from_addr(addr).unwrap().destroy(m, 0)?;
    outcome
}
pub(super) fn separate(m: &Memory, ctx: &World, target: Tag) -> GResult<bool> {
    if ctx.player.acting().is_none() {
        return Ok(false);
    }
    offer_check(m, ctx, target, |addr| Ok(SEPARATE.target().call(m, [addr, 0, 0])? as u8 != 0))
}

// Both treaty values must outlive every formatter, including those which
// consult the demand terms while describing an offer.
struct Negotiating<'a> {
    m: &'a Memory,
    values: Values<'a, { 0x668 / 8 }>,
    initialized: usize,
}
impl Drop for Negotiating<'_> {
    fn drop(&mut self) {
        for i in (0..self.initialized).rev() {
            let _ = END.target().call(self.m, [self.values.addr() + 0x48 + i * PeaceTreaty::SIZE]);
        }
    }
}
impl<'a> Negotiating<'a> {
    fn new(m: &'a Memory, actor: Tag, draft: &Draft) -> GResult<Self> {
        let mut n = Self { m, values: Values::new(m), initialized: 0 };
        n.values.put(layout::TARGET, &draft.target.to_le_bytes())?;
        n.values.put(layout::DEMAND_TAB, &[u8::from(draft.demand)])?;
        for (i, (from, to)) in [(actor, draft.target()), (draft.target(), actor)].into_iter().enumerate() {
            NEW.target().call(m, [n.values.addr() + 0x48 + i * PeaceTreaty::SIZE, from.0 as usize, to.0 as usize, usize::from(i == 0)])?;
            n.initialized += 1;
        }
        Ok(n)
    }
}
fn willing(m: &Memory, base: usize) -> GResult<i32> {
    let mut value = 0i32;
    WILLING.target().call(m, [base, std::ptr::from_mut(&mut value) as usize, 0])?;
    Ok(value.max(0))
}

fn compose(m: &Memory, ctx: &World, draft: &Draft, post: bool) -> GResult<(Evaluation, Option<String>)> {
    let actor = ctx.player.acting().ok_or_else(|| "peace requires a country".to_owned())?;
    let target = draft.target();
    if actor == target {
        return Err("peace target left the war".to_owned().into());
    }
    let war = super::war::negotiation(m, ctx, actor, target)?;
    let mut negotiating = Negotiating::new(m, actor, draft)?;
    let base = negotiating.values.addr();
    let at = base + 0x48 + usize::from(!draft.demand) * PeaceTreaty::SIZE;
    let treaty = PeaceTreaty::from_addr(at).unwrap();
    let suggest = !post && suggestion::possible(m, ctx, actor, draft, base, war.war)?;
    let mut terms = Vec::new();
    for t in treaty.terms().read(m, MAX_TERMS)? {
        terms.push((Term::read(m, t)?, t));
    }
    let goal = super::war::goal_info(m, war.war)?;
    let mut result = Evaluation {
        suggest,
        actor_leader: war.allies.first() == Some(&actor),
        target_leader: war.opponents.first() == Some(&target),
        has_goal: goal.active.is_some(),
        cb: goal.cb,
        war_name: war.name,
        war_score: war.score,
        ..Default::default()
    };
    let max = m.i32(m.at(suggestion::MAX_SCORE))?;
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
        result.gold.max = cash(m, treaty, 100_000)?;
        if !post {
            let g = &mut result.gold;
            g.step = cash(m, treaty, 1000)?;
            g.large_step = cash(m, treaty, 5000)?;
            let initial = COST.target().call(m, [at, 1])? as i32;
            g.willing_inc = willing(m, base)?.min(cash(m, treaty, (100 - initial).max(0) * 1000)?).max(0);
        }
        if draft.cash > 0 {
            if draft.cash > result.gold.max || !can_allow(m, treaty, gold)? {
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
    result.valid = true;
    result.cost = COST.target().call(m, [at, 1])? as i32;
    let dip = if draft.demand { DIPLOMATIC.target().call(m, [at, actor.0 as usize])? as i32 } else { 0 };
    let affordable = dip <= 0 || crate::country(m, ctx, actor)?.power_dip(m)?.saturating_sub(dip) >= m.i32(m.at(MIN_DIP))?;
    if !post {
        let g = &mut result.gold;
        if g.max > 0 {
            g.willing_dec = willing(m, base)?.min(g.max);
            g.remaining = cash(m, treaty, (max - result.cost).max(0) * 1000)?;
            g.can_add = draft.cash < g.max && FORBID_GOLD.target().call(m, [at])? as u8 == 0 && (result.cost < max || free_gold(m, treaty)?);
        }
        let input = presentation::Settlement { m, ctx, actor, draft, base, treaty, war: war.war };
        let mut options = Vec::new();
        for (term, t) in terms {
            if term.kind == PeaceTerm::KIND_GOLD {
                continue;
            }
            options.push(input.row(term, t, goal.province)?);
        }
        result.terms = options.into_boxed_slice();
        let land = result.effects(m, ctx, at, actor, draft.demand)?;
        input.describe(&mut result, land, affordable)?;
        for (enemy, side) in [(false, war.allies), (true, war.opponents)] {
            for &tag in &side {
                result.affected.push(input.affected(tag, enemy)?);
            }
        }
    }
    let mut buffer = Box::new([0u64; PeaceAction::SIZE / 8]);
    let addr = buffer.as_mut_ptr() as usize;
    ACTION.target().call(m, [addr, actor.0 as usize, target.0 as usize, usize::from(draft.demand), at, ctx.date as u32 as usize])?;
    let action = DiplomaticAction::from_addr(addr).unwrap();
    let outcome = (|| -> GResult<Option<String>> {
        result.send = result.cost <= max && affordable;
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
            if !result.send {
                let mut message = Vec::new();
                if draft.demand && result.cost > max {
                    message.extend(game_string::unformatted(m, "PV_SEND_NO_WARSCORE")?);
                    message.push(b'\n');
                }
                if !affordable {
                    message.extend(game_string::written(m, |out| DEBT.target().call(m, [out]))?.1);
                    message.push(b'\n');
                }
                message.extend(result.refusal.as_bytes());
                result.refusal = text(message)?;
            }
            let mut scratch = [0u64; 4];
            let list = THREAD_BREAKDOWN.call(m, [m.at(BREAKDOWN_KEY), scratch.as_mut_ptr() as usize])?;
            BREAKDOWN_CLEAR.call(m, [list])?;
            let reason = (|| -> GResult<GameText> {
                let method = action.vslot(m, DiplomaticAction::ACCEPTANCE)?;
                result.score = m.call(method, &[addr, list, 0])? as i32;
                result.better &= result.accepts() && draft.demand;
                BREAKDOWN_CLEAR.call(m, [list])?;
                if result.better {
                    m.call(method, &[addr, list, 1])?;
                    let mut reason = game_string::written(m, |out| BETTER_REASON.target().call(m, [out, target.0 as usize, list, 0]))?.1;
                    reason.extend(game_string::unformatted(m, "PEACEBETTER_US")?);
                    text(reason)
                } else {
                    PEACE_SCORE.target().call(m, [addr, list, 0])?;
                    text(game_string::written(m, |out| ACCEPTANCE.target().call(m, [addr, out, list, 0]))?.1)
                }
            })();
            BREAKDOWN_CLEAR.call(m, [list])?;
            result.reasons = reason?;
        }
        Ok(None)
    })();
    action.destroy(m, 0)?;
    Ok((result, outcome?))
}

pub(super) fn evaluate(m: &Memory, ctx: &World, draft: &Draft) -> GResult<Snapshot> {
    if ctx.player.acting().is_none_or(|actor| actor == draft.target() || super::war::negotiation(m, ctx, actor, draft.target()).is_err()) {
        return Ok(Snapshot::Peace(Box::default()));
    }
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

    #[test]
    fn gold_buttons_distinguish_steps_and_absolute_amounts() {
        let gold = Gold { step: 100, large_step: 500, max: 2000, willing_inc: 1300, willing_dec: 800, remaining: 1200, can_add: true };
        for (inc, right, shift, expected) in [
            (true, false, false, 1100),
            (true, false, true, 1300),
            (true, true, false, 1500),
            (true, true, true, 2000),
            (false, false, false, 900),
            (false, false, true, 800),
            (false, true, false, 500),
            (false, true, true, 0),
        ] {
            let mut draft = Draft::new(Tag(5), true);
            draft.cash = 1000;
            gold.apply(&mut draft, inc, right, shift);
            assert_eq!(draft.cash, expected);
        }
    }
}
