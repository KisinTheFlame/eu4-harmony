//! Both lists in native collection order, before the user-selected sort.
use std::collections::HashSet;

/// A dense ordinal in one capture. A new capture with the same equality
/// relationships can reuse the plan even if every native address changed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(in crate::drawing::ui) struct Id(pub(super) u32);

/// A row shows a whole development value and a share in thousandths.
#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Development {
    pub(super) whole: i32,
    pub(super) share: i32,
}

#[derive(Default)]
pub(super) struct StateTotals {
    all: i32,
    by_culture: Vec<i32>,
}

impl StateTotals {
    /// Each call supplies one owned province in a state. Its three base
    /// values already include any tribal development in the capital.
    pub(super) fn add(&mut self, culture: Id, tax: i32, production: i32, manpower: i32) {
        let value = tax.wrapping_add(production).wrapping_add(manpower);
        self.all = self.all.wrapping_add(value);
        let slot = culture.0 as usize;
        if slot == self.by_culture.len() {
            self.by_culture.push(value);
        } else {
            self.by_culture[slot] = self.by_culture[slot].wrapping_add(value);
        }
    }

    pub(super) fn row(&self, culture: Option<Id>) -> Development {
        let value = culture.map_or(0, |id| self.by_culture[id.0 as usize]);
        if self.all == 0 {
            // The game accumulates directly into the share slot. When
            // the denominator vanishes it skips both final divisions.
            return Development { whole: 0, share: value };
        }
        Development { whole: value / 1000, share: (i64::from(value) * 1000 / i64::from(self.all)) as i32 }
    }
}

#[derive(PartialEq, Eq)]
pub(in crate::drawing::ui) struct Core {
    pub(super) owned: bool,
    pub(super) culture: Id,
    pub(super) in_group: bool,
}

#[derive(PartialEq, Eq)]
pub(in crate::drawing::ui) struct Owned {
    pub(super) colonial: bool,
    pub(super) culture: Id,
    pub(super) group: Id,
}

#[derive(PartialEq, Eq)]
pub(in crate::drawing::ui) enum Input {
    Ordinary { primary: Id, members: Option<Vec<Id>>, promoted: Vec<Id>, cores: Vec<Core> },
    Assimilation(Vec<Owned>),
}

#[derive(Debug, PartialEq, Eq)]
pub(in crate::drawing::ui) struct Output {
    pub(super) cultures: Vec<Id>,
    // Accepted cultures in the ordinary view, groups in the assimilation view.
    pub(super) related: Vec<Id>,
}

pub(super) fn compute(input: &Input) -> Output {
    let mut cultures = vec![];
    let mut related = vec![];
    let mut seen = HashSet::new();
    match input {
        Input::Ordinary { primary, members, promoted, cores } => {
            // Native group order is copied verbatim. Only promotions
            // suppress duplicates against that initial list.
            related = members.clone().unwrap_or_else(|| vec![*primary]);
            seen.extend(related.iter().copied());
            related.extend(promoted.iter().copied().filter(|id| seen.insert(*id)));

            // The other list tests the group pointer, even for an invalid
            // group. It never tests membership of the first list itself.
            seen.clear();
            seen.insert(*primary);
            seen.extend(promoted.iter().copied());
            for core in cores {
                if core.owned && !core.in_group && seen.insert(core.culture) {
                    cultures.push(core.culture);
                }
            }
        }
        Input::Assimilation(owned) => {
            let mut groups = HashSet::new();
            for province in owned {
                if !province.colonial && seen.insert(province.culture) {
                    cultures.push(province.culture);
                    if groups.insert(province.group) {
                        related.push(province.group);
                    }
                }
            }
        }
    }
    Output { cultures, related }
}
