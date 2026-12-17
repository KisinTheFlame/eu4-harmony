//! All seven ledger enumerators ask the same question before emitting
//! their own rows. The checked groups form a union, intersected with
//! the text search. The viewer bypasses both tests.

use super::Tag;
use eu4_harmony_core_text::unicode::LedgerSearch;

pub(super) const ALLIES: u8 = 1;
pub(super) const RIVALS: u8 = 2;
pub(super) const ENEMIES: u8 = 4;
pub(super) const WAR_ALLIES: u8 = 8;
const NONNEGATIVE: u8 = 16;
const NEGATIVE: u8 = 32;
pub(super) const HUMAN: u8 = 64;
const BOTH: u8 = NONNEGATIVE | NEGATIVE;

#[derive(Default)]
pub(super) struct Groups {
    pub(super) checked: u8,
    pub(super) members: Vec<bool>,
}

impl Groups {
    pub(super) fn new(checked: u8) -> Self {
        // Every signed opinion, including the default zero, qualifies.
        if checked & BOTH == BOTH {
            return Self::default();
        }
        Self { checked, members: Vec::new() }
    }

    pub(super) fn add(&mut self, tag: Tag) {
        // Like the game, compare the 16 index bits only.
        let index = tag.index() as u16 as usize;
        if index >= self.members.len() {
            self.members.resize(index + 1, false);
        }
        self.members[index] = true;
    }

    pub(super) fn membership(&self, tag: Tag) -> Membership {
        if self.checked == 0 || self.members.get(tag.index() as u16 as usize).copied().unwrap_or(false) {
            Membership::Known(true)
        } else if self.checked & BOTH != 0 {
            Membership::NeedOpinion
        } else {
            Membership::Known(false)
        }
    }

    pub(super) fn by_opinion(&self, value: i16) -> bool {
        let sign = if value < 0 { NEGATIVE } else { NONNEGATIVE };
        self.checked & sign != 0
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Membership {
    Known(bool),
    NeedOpinion,
}

pub(super) enum Decision<'a> {
    Hidden(bool),
    NeedName(&'a mut LedgerSearch),
}

pub(super) struct Filter {
    pub(super) groups: Groups,
    pub(super) search: Option<LedgerSearch>,
}

impl Filter {
    pub(super) fn unrestricted(&self) -> bool {
        self.groups.checked == 0 && self.search.is_none()
    }

    pub(super) fn decision(&mut self, included: bool) -> Decision<'_> {
        match (included, &mut self.search) {
            (true, Some(search)) => Decision::NeedName(search),
            _ => Decision::Hidden(!included),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OTHER: Tag = Tag(2 << 32);

    #[test]
    fn every_checked_combination_unions_the_selected_groups_before_searching() {
        for checked in 0..=127 {
            for member in [0, ALLIES, RIVALS, ENEMIES, WAR_ALLIES, HUMAN, WAR_ALLIES | RIVALS] {
                for value in [-1i16, 0, 1] {
                    let mut groups = Groups::new(checked);
                    if checked & member != 0 {
                        groups.add(Tag(OTHER.0 | 0x1234));
                    }
                    let mut filter = Filter { groups, search: LedgerSearch::new(b"abc".to_vec(), false) };
                    let included = checked == 0 || checked & (member | if value < 0 { NEGATIVE } else { NONNEGATIVE }) != 0;
                    let actual = match filter.groups.membership(OTHER) {
                        Membership::Known(known) => known,
                        Membership::NeedOpinion => {
                            assert!(checked & BOTH != BOTH && checked & member == 0);
                            filter.groups.by_opinion(value)
                        }
                    };
                    assert_eq!(actual, included);
                    match filter.decision(actual) {
                        Decision::Hidden(hidden) => assert!(hidden && !included),
                        Decision::NeedName(search) => {
                            assert!(included && search.matches(b"ABC".to_vec()));
                            assert!(!search.matches(Vec::new()));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn no_search_or_opinion_read_for_an_unrestricted_list_or_a_relation_filter() {
        for checked in [0, BOTH, ALLIES, HUMAN] {
            let mut filter = Filter { groups: Groups::new(checked), search: None };
            let included = filter.unrestricted();
            assert_eq!(filter.groups.membership(OTHER), Membership::Known(included));
            assert!(matches!(filter.decision(included), Decision::Hidden(hidden) if hidden != included));
        }
    }
}
