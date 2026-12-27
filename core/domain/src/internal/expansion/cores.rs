use crate::ProvinceId;
use crate::{internal::Choice, GameText, Tip};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Core {
    pub id: ProvinceId,
    pub owned_index: usize,
    pub name: Tip,
    pub culture: Tip,
    pub development: GameText,
    pub development_tip: Tip,
    pub impact: GameText,
    pub impact_tip: Tip,
    pub cost: GameText,
    pub cost_tip: Tip,
    pub build: Choice,
    pub cancel: Choice,
    /// The construction comparator uses thousandths, even when two bars show the same percentage.
    pub completion: Option<i32>,
    pub progress_tip: Tip,
    pub included: bool,
    pub points: i32,
    pub development_value: i32,
    pub impact_share: i32,
}

impl Core {
    pub fn bytes(&self) -> usize {
        self.name.bytes()
            + self.culture.bytes()
            + self.development.byte_len()
            + self.development_tip.bytes()
            + self.impact.byte_len()
            + self.impact_tip.bytes()
            + self.cost.byte_len()
            + self.cost_tip.bytes()
            + self.build.bytes()
            + self.cancel.bytes()
            + self.progress_tip.bytes()
    }
}
