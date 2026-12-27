use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Government {
    Unity,
    Native,
    Devotion,
    Meritocracy,
    Legitimacy,
    Republic,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Details {
    pub heading: Metric,
    pub development: Metric,
    pub manpower: Metric,
    pub sailors: Metric,
    pub treasury: Metric,
    pub income: Metric,
    pub expenses: Metric,
    pub balance: Metric,
    pub government: Box<[(Government, Metric)]>,
}

impl Details {
    pub fn bytes(&self) -> usize {
        [&self.heading, &self.development, &self.manpower, &self.sailors, &self.treasury, &self.income, &self.expenses, &self.balance]
            .into_iter()
            .map(Metric::bytes)
            .sum::<usize>()
            + rows(&self.government, |(_, metric)| metric.bytes())
    }
}
