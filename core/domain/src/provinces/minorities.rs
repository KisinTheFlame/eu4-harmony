use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Minority {
    Culture(u32),
    Religion(u32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MinorityPicker {
    #[default]
    Closed,
    Groups,
    Provinces(Minority),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Expulsions {
    pub send_tip: GameText,
    pub colonize_label: Tip,
    pub expel_label: GameText,
    pub groups: Vec<Group>,
    pub homes: Vec<Home>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub minority: Minority,
    pub enabled: bool,
    pub label: GameText,
    pub tip: Tip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Home {
    pub province: ProvinceId,
    pub label: GameText,
    pub bonus: GameText,
    pub chance: GameText,
    pub faith: i32,
    pub development: i32,
}

impl Expulsions {
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.send_tip.byte_len()
            + self.colonize_label.bytes()
            + self.expel_label.byte_len()
            + self.groups.capacity() * size_of::<Group>()
            + self.groups.iter().map(|g| g.label.byte_len() + g.tip.bytes()).sum::<usize>()
            + self.homes.capacity() * size_of::<Home>()
            + self.homes.iter().map(|h| h.label.byte_len() + h.bonus.byte_len() + h.chance.byte_len()).sum::<usize>()
    }
}
