use crate::{GameText, Tip};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeaderPool {
    pub title: GameText,
    pub tip: Tip,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MilitaryTips {
    pub land_morale: Tip,
    pub naval_morale: Tip,
    pub army_limit: Tip,
    pub navy_limit: Tip,
    pub army_tradition: Tip,
    pub navy_tradition: Tip,
    pub width: Tip,
    pub tactics: Tip,
    pub discipline: Tip,
    pub siege: Tip,
    pub defense: Tip,
    pub professionalism: Tip,
    pub progress: Tip,
    pub cavalry: Tip,
    pub engagement: Tip,
    pub durability: Tip,
    pub cavalry_value: GameText,
    pub engagement_value: GameText,
    pub durability_value: GameText,
}

impl MilitaryTips {
    pub fn bytes(&self) -> usize {
        [
            &self.land_morale,
            &self.naval_morale,
            &self.army_limit,
            &self.navy_limit,
            &self.army_tradition,
            &self.navy_tradition,
            &self.width,
            &self.tactics,
            &self.discipline,
            &self.siege,
            &self.defense,
            &self.professionalism,
            &self.progress,
            &self.cavalry,
            &self.engagement,
            &self.durability,
        ]
        .into_iter()
        .map(Tip::bytes)
        .sum::<usize>()
            + self.cavalry_value.byte_len()
            + self.engagement_value.byte_len()
            + self.durability_value.byte_len()
    }
}
