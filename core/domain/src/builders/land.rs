use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LandUnit {
    pub kind: u8,
    pub category: u8,
    pub name: GameText,
    pub cost: GameText,
    pub amount: GameText,
    pub sailors: GameText,
    pub pips: [i32; 6],
    pub tooltip: GameText,
    pub delayed: GameText,
}

impl LandUnit {
    pub fn query(&self) -> Query {
        if self.category == 0 {
            Query::Recruit(self.kind)
        } else {
            Query::SpecialLand { kind: self.kind, category: self.category }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LandMenu {
    pub title: GameText,
    pub limit: GameText,
    pub production: GameText,
    pub template_title: GameText,
    pub create: GameText,
    pub tabs: [GameText; 3],
    pub stats: [GameText; 3],
    pub classes: [GameText; 3],
    pub units: Box<[LandUnit]>,
    pub templates: Box<[Template]>,
    pub template_deletes: Box<[ConfirmPrompt]>,
    pub destinations: Box<[Row]>,
}

impl LandMenu {
    pub fn variable_bytes(&self) -> usize {
        size_of_val(self)
            + size_of_val(&*self.units)
            + size_of_val(&*self.templates)
            + size_of_val(&*self.template_deletes)
            + rows_bytes(&self.destinations)
            + [&self.title, &self.limit, &self.production, &self.template_title, &self.create]
                .into_iter()
                .chain(&self.tabs)
                .chain(&self.stats)
                .chain(&self.classes)
                .map(GameText::byte_len)
                .sum::<usize>()
            + self
                .units
                .iter()
                .map(|u| u.name.byte_len() + u.cost.byte_len() + u.amount.byte_len() + u.sailors.byte_len() + u.tooltip.byte_len() + u.delayed.byte_len())
                .sum::<usize>()
            + self.templates.iter().map(|t| t.name.byte_len()).sum::<usize>()
            + self.template_deletes.iter().map(ConfirmPrompt::bytes).sum::<usize>()
    }
}
