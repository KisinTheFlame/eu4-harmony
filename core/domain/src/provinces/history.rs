use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryRow {
    pub year: GameText,
    pub date: GameText,
    pub description: GameText,
}

impl HistoryRow {
    pub fn bytes(&self) -> usize {
        self.year.byte_len() + self.date.byte_len() + self.description.byte_len()
    }
}
