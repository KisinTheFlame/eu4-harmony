use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CompanyId(pub u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompanyModifier {
    pub texture: GameText,
    pub value: GameText,
}

impl CompanyModifier {
    pub fn bytes(&self) -> usize {
        self.texture.byte_len() + self.value.byte_len()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Company {
    pub id: CompanyId,
    pub name: GameText,
    pub origin: GameText,
    pub leader: GameText,
    pub leader_skill: GameText,
    pub price: i32,
    pub price_tooltip: GameText,
    pub upkeep: i32,
    pub upkeep_tooltip: GameText,
    pub infantry: i32,
    pub cavalry: i32,
    pub artillery: i32,
    pub manpower: i32,
    pub manpower_text: GameText,
    pub manpower_tooltip: GameText,
    pub cooldown_tooltip: Option<GameText>,
    pub modifiers: [Option<CompanyModifier>; 4],
    pub available: bool,
    pub tooltip: GameText,
    pub delayed_tooltip: GameText,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompanyMenu {
    pub title: GameText,
    pub limit: GameText,
    pub production: GameText,
    pub items: Box<[Company]>,
    pub destinations: Box<[Row]>,
}

impl CompanyMenu {
    pub fn variable_bytes(&self) -> usize {
        size_of_val(self)
            + self.title.byte_len()
            + self.limit.byte_len()
            + self.production.byte_len()
            + size_of_val(&*self.items)
            + self.items.iter().map(Company::bytes).sum::<usize>()
            + rows_bytes(&self.destinations)
    }
}

impl Company {
    pub fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.origin.byte_len()
            + self.leader.byte_len()
            + self.leader_skill.byte_len()
            + self.price_tooltip.byte_len()
            + self.upkeep_tooltip.byte_len()
            + self.manpower_text.byte_len()
            + self.manpower_tooltip.byte_len()
            + self.cooldown_tooltip.as_ref().map_or(0, GameText::byte_len)
            + self.modifiers.iter().flatten().map(CompanyModifier::bytes).sum::<usize>()
            + self.tooltip.byte_len()
            + self.delayed_tooltip.byte_len()
    }
}
