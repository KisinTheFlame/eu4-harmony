use super::Choice;
use super::Tip;
use crate::economy::GameText;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Automatic {
    pub title: GameText,
    pub tip: Tip,
    pub count: u32,
    pub assign: Choice,
    pub remove: Choice,
}

impl Automatic {
    pub fn bytes(&self) -> usize {
        self.title.byte_len() + self.tip.bytes() + self.assign.bytes() + self.remove.bytes()
    }
}
