use super::*;
pub use actions::Action;
pub use actions::Kind;
pub use orders::Order;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Details {
    pub demand_lines: Box<[GameText]>,
    pub enforce_tip: Tip,
    pub siege: GameText,
    pub siege_frame: i32,
    pub siege_tip: Tip,
    pub army_description: GameText,
    pub owner: Tag,
    pub name: Tip,
    pub shield: Tip,
    pub target: Option<Tag>,
    pub image: i32,
    pub goal: GameText,
    pub demands: Tip,
    pub uprising: Tip,
    pub army: GameText,
    pub size: Tip,
    pub count: GameText,
    pub provinces: Tip,
    pub handle: Tip,
    pub subject: Tip,
}

impl Details {
    pub fn bytes(&self) -> usize {
        self.goal.byte_len()
            + std::mem::size_of_val(&*self.demand_lines)
            + self.demand_lines.iter().map(GameText::byte_len).sum::<usize>()
            + self.enforce_tip.bytes()
            + self.siege.byte_len()
            + self.siege_tip.bytes()
            + self.army_description.byte_len()
            + self.army.byte_len()
            + self.count.byte_len()
            + [&self.name, &self.shield, &self.demands, &self.uprising, &self.size, &self.provinces, &self.handle, &self.subject]
                .into_iter()
                .map(Tip::bytes)
                .sum::<usize>()
    }
}

pub mod actions;
pub mod orders;
