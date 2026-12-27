use super::*;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Info {
    pub colony_income_raw: i32,
    pub vassal_income_raw: i32,
    pub colony: Metric,
    pub vassal: Metric,
    pub total: Metric,
    pub colony_efficiency_raw: i32,
    pub vassal_efficiency_raw: i32,
    pub colony_efficiency: Metric,
    pub vassal_efficiency: Metric,
    pub release: Tip,
    pub focus: GameText,
    pub show_overlord: GameText,
    pub show_subjects: GameText,
}

impl Info {
    pub fn bytes(&self) -> usize {
        self.colony.bytes()
            + self.vassal.bytes()
            + self.total.bytes()
            + self.colony_efficiency.bytes()
            + self.vassal_efficiency.bytes()
            + self.release.bytes()
            + len(&self.focus)
            + len(&self.show_overlord)
            + len(&self.show_subjects)
    }
}
