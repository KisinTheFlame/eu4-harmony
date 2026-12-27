use super::*;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hovers {
    pub incomes_total: Tip,
    pub expenses_total: Tip,
    pub balance: Tip,
    pub war_exhaustion: Tip,
    pub development_base: Tip,
    pub inflation_info: Tip,
    pub inflation_dev_icon: Tip,
    pub inflation_linechart: Tip,
}

impl Hovers {
    pub fn bytes(&self) -> usize {
        self.incomes_total.bytes()
            + self.expenses_total.bytes()
            + self.balance.bytes()
            + self.war_exhaustion.bytes()
            + self.development_base.bytes()
            + self.inflation_info.bytes()
            + self.inflation_dev_icon.bytes()
            + self.inflation_linechart.bytes()
    }
}
