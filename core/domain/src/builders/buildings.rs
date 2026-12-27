use super::*;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BuildingMenu {
    pub native: bool,
    pub default_sort_column: u8,
    pub title: GameText,
    pub tooltip: GameText,
    pub slots: Box<[BuildingSlot]>,
    pub rows: Box<[Row]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildingSlot {
    pub query: Query,
    pub key: GameText,
    pub sprites: Box<[GameText]>,
    pub price: GameText,
    pub tooltip: GameText,
    pub delayed: GameText,
    pub enabled: bool,
    pub cannot_select: bool,
    pub cannot_afford: bool,
    pub obsolete: bool,
    pub all_built: bool,
    pub built: bool,
}

impl BuildingMenu {
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.title.byte_len()
            + self.tooltip.byte_len()
            + rows_bytes(&self.rows)
            + size_of_val(&*self.slots)
            + self
                .slots
                .iter()
                .map(|s| {
                    s.key.byte_len()
                        + s.price.byte_len()
                        + s.tooltip.byte_len()
                        + s.delayed.byte_len()
                        + size_of_val(&*s.sprites)
                        + s.sprites.iter().map(GameText::byte_len).sum::<usize>()
                })
                .sum::<usize>()
    }
}
