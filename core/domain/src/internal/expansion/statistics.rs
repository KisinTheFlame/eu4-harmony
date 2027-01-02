use crate::{GameText, Tip};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statistics {
    pub collapse: Tip,
    pub collapse_frame: i32,
    pub rebel_title: GameText,
    pub stability_icon: Tip,
    pub stability: Tip,
    pub exhaustion: Tip,
    pub war_frame: i32,
    pub monthly: Tip,
    pub monthly_label: GameText,
    pub monthly_frame: i32,
    pub range: Tip,
    pub growth: Tip,
    pub efficiency: Tip,
    pub capacity: Tip,
    pub states: Tip,
    pub states_label: GameText,
    pub territories: Tip,
    pub territories_label: GameText,
    pub overextension: Tip,
    pub unrest: Tip,
    pub disasters: Tip,
    pub core_all: Tip,
}

impl Statistics {
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.rebel_title.byte_len()
            + self.states_label.byte_len()
            + self.territories_label.byte_len()
            + self.monthly_label.byte_len()
            + [
                &self.stability_icon,
                &self.stability,
                &self.exhaustion,
                &self.monthly,
                &self.range,
                &self.growth,
                &self.efficiency,
                &self.capacity,
                &self.states,
                &self.territories,
                &self.overextension,
                &self.unrest,
                &self.disasters,
                &self.collapse,
                &self.core_all,
            ]
            .into_iter()
            .map(Tip::bytes)
            .sum::<usize>()
    }
}
