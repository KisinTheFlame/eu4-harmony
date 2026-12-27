use crate::{GameText, Tip};
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Column {
    pub value: GameText,
    pub tip: Tip,
}

impl Column {
    pub fn bytes(&self) -> usize {
        self.value.byte_len() + self.tip.bytes()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Row {
    pub kind: Column,
    pub cost: Column,
    pub power: Column,
    pub fire: Column,
    pub shock: Column,
    pub count: Column,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overview {
    pub rows: [Row; 7],
    pub technology: Column,
    pub regiment_cost: Tip,
    pub ship_cost: Tip,
    pub amount: Tip,
    pub power: Tip,
    pub fire: Tip,
    pub shock: Tip,
    pub cannons: Tip,
    pub hull: Tip,
}

impl Overview {
    pub fn bytes(&self) -> usize {
        self.technology.bytes()
            + [&self.regiment_cost, &self.ship_cost, &self.amount, &self.power, &self.fire, &self.shock, &self.cannons, &self.hull]
                .into_iter()
                .map(Tip::bytes)
                .sum::<usize>()
            + self.rows.iter().flat_map(|r| [&r.kind, &r.cost, &r.power, &r.fire, &r.shock, &r.count]).map(Column::bytes).sum::<usize>()
    }
}
