use super::formatting::tip_bytes;
use super::formatting::Tip;
use super::*;
use std::ffi::CStr;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Term {
    pub kind: i32,
    pub giver: u64,
    pub taker: u64,
    pub province: i32,
    pub key: GameText,
}

impl Term {
    pub fn province_id(&self) -> Option<crate::ProvinceId> {
        crate::ProvinceId::new(self.province.try_into().ok()?)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Draft {
    pub target: u64,
    pub demand: bool,
    pub selected: Box<[Term]>,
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
    pub focus_province: Option<crate::ProvinceId>,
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
}

pub const MAX_SELECTION: usize = 256;
