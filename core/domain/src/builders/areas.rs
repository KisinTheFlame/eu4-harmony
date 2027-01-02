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
    pub core_all_confirm: Option<ConfirmPrompt>,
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
            + self.core_all_confirm.as_ref().map_or(0, ConfirmPrompt::bytes)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Make,
    Abandon,
    Centralize(u32),
    Concentrate,
    Edict(Option<u32>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn area_bytes_accounts_for_core_all_confirm_text() {
        let prompt = ConfirmPrompt::new(GameText::from_bytes(b"Core All").unwrap(), GameText::from_bytes(b"Body text").unwrap());
        let area = Area {
            province: ProvinceId::new(1).unwrap(),
            name: GameText::from_bytes(b"Home Counties").unwrap(),
            count: 2,
            provinces_text: GameText::empty(),
            development: 0,
            development_text: GameText::empty(),
            income: 0,
            income_text: GameText::empty(),
            prosperity: None,
            prosperity_text: None,
            status_tooltip: GameText::empty(),
            core_all_tooltip: GameText::empty(),
            company: false,
            leviathan: true,
            edict: GameText::empty(),
            time: GameText::empty(),
            days: 0,
            choices: Box::new([]),
            cores: Box::new([]),
            core_all_confirm: Some(prompt.clone()),
        };
        assert_eq!(area.bytes(), b"Home Counties".len() + prompt.bytes());
    }
}
