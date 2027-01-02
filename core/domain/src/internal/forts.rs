use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forts {
    pub label: GameText,
    pub active: Tip,
    pub mothball: Choice,
    pub activate: Choice,
    pub automatic: bool,
    pub toggle: Choice,
}

impl Forts {
    pub fn bytes(&self) -> usize {
        self.label.byte_len() + self.active.bytes() + self.mothball.bytes() + self.activate.bytes() + self.toggle.bytes()
    }
}
