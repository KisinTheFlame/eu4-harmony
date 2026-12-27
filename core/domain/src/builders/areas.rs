use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Area {
    pub province: ProvinceId,
    pub name: GameText,
    pub count: u32,
    pub provinces_text: GameText,
    pub development: i32,
    pub development_text: GameText,
    pub income: i32,
    pub income_text: GameText,
    pub prosperity: Option<i32>,
    pub prosperity_text: Option<GameText>,
    pub status_tooltip: GameText,
    pub core_all_tooltip: GameText,
    pub company: bool,
    pub leviathan: bool,
    pub edict: GameText,
    pub time: GameText,
    pub days: i32,
    pub choices: Box<[Choice]>,
    pub cores: Box<[Command]>,
}

impl Area {
    pub fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.provinces_text.byte_len()
            + self.development_text.byte_len()
            + self.income_text.byte_len()
            + self.prosperity_text.as_ref().map_or(0, GameText::byte_len)
            + self.status_tooltip.byte_len()
            + self.core_all_tooltip.byte_len()
            + self.edict.byte_len()
            + self.time.byte_len()
            + size_of_val(&*self.choices)
            + self.choices.iter().map(Choice::bytes).sum::<usize>()
            + size_of_val(&*self.cores)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Make,
    Abandon,
    Centralize(u32),
    Concentrate,
    Edict(u32),
}
