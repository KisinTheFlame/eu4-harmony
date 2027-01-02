use super::*;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Category {
    pub value: GameText,
    pub count: GameText,
    pub composition: GameText,
    pub tip: Tip,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Display {
    pub multi_bg: GameText,
    pub single_bg: GameText,
    pub leaders_bg: GameText,
    pub card_bg: GameText,
    pub level: GameText,
    pub strength: GameText,
    pub siege: GameText,
    pub loot: GameText,
    pub attrition: GameText,
    pub blockade: GameText,
    pub company: GameText,
    pub location: GameText,
    pub free: GameText,
    pub embarked: GameText,
    pub suppression: GameText,
    pub mission: GameText,
    pub load: GameText,
    pub level_tip: Tip,
    pub strength_tip: Tip,
    pub siege_tip: Tip,
    pub loot_tip: Tip,
    pub attrition_tip: Tip,
    pub blockade_tip: Tip,
    pub company_tip: Tip,
    pub location_tip: Tip,
    pub free_tip: Tip,
    pub embarked_tip: Tip,
    pub suppression_tip: Tip,
    pub mission_tip: Tip,
    pub destination_tip: Tip,
    pub shattered_tip: Tip,
    pub exile_tip: Tip,
    pub morale_tip: Tip,
    pub drill_tip: Tip,
    pub low_tip: Tip,
    pub sailors_tip: Tip,
    pub low: bool,
    pub shattered: bool,
    pub naming: bool,
    pub may_choose: bool,
    pub destination_frame: i32,
    pub mission_frame: i32,
    pub menu_frame: Option<i32>,
    pub cargo: Box<[MapUnitId]>,
    pub categories: Box<[Category]>,
    pub carpet: bool,
}

impl Display {
    pub fn bytes(&self) -> usize {
        self.multi_bg.byte_len()
            + self.single_bg.byte_len()
            + self.leaders_bg.byte_len()
            + self.card_bg.byte_len()
            + self.level.byte_len()
            + self.strength.byte_len()
            + self.siege.byte_len()
            + self.loot.byte_len()
            + self.attrition.byte_len()
            + self.blockade.byte_len()
            + self.company.byte_len()
            + self.location.byte_len()
            + self.free.byte_len()
            + self.embarked.byte_len()
            + self.suppression.byte_len()
            + self.mission.byte_len()
            + self.load.byte_len()
            + self.level_tip.bytes()
            + self.strength_tip.bytes()
            + self.siege_tip.bytes()
            + self.loot_tip.bytes()
            + self.attrition_tip.bytes()
            + self.blockade_tip.bytes()
            + self.company_tip.bytes()
            + self.location_tip.bytes()
            + self.free_tip.bytes()
            + self.embarked_tip.bytes()
            + self.suppression_tip.bytes()
            + self.mission_tip.bytes()
            + self.destination_tip.bytes()
            + self.shattered_tip.bytes()
            + self.exile_tip.bytes()
            + self.morale_tip.bytes()
            + self.drill_tip.bytes()
            + self.low_tip.bytes()
            + self.sailors_tip.bytes()
            + size_of_val(&*self.cargo)
            + size_of_val(&*self.categories)
            + self.categories.iter().map(|c| c.value.byte_len() + c.count.byte_len() + c.composition.byte_len() + c.tip.bytes()).sum::<usize>()
    }
}
